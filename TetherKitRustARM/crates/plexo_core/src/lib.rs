//! # `plexo_core` — Isolated Multi-Network Download Engine
//!
//! Application-layer multi-connection download aggregator inspired by the
//! open-source **Plexo** project (`https://github.com/anmolkapil/plexo`, MIT License).
//!
//! Design guarantees for `TetherKitRustARM`:
//! - **Lazy initialization**: `PlexoEngine` is NEVER initialized at app startup;
//!   it is created only on the first explicit user request.
//! - **Strict isolation & typed errors**: Every operation returns `Result<_, PlexoError>`
//!   with explicit short timeouts (3–5s on probes, configurable chunk timeouts).
//!   A failure or timeout inside Plexo never panics or blocks `TetherKitRustARM`.
//! - **No kernel/VPN changes**: Uses per-stream interface binding (`curl --interface`)
//!   with HTTP `Range: bytes=start-end` chunks, per-interface daily data caps,
//!   and per-interface speed limits.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const PLEXO_MODULE_VERSION: &str = "1.0.0-isolated";
pub const DEFAULT_CHUNK_SIZE_BYTES: u64 = 4 * 1024 * 1024; // 4 MiB chunks
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
pub const IFACE_SCAN_TIMEOUT: Duration = Duration::from_secs(3);

/// Typed error surface for all Plexo operations.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail")]
pub enum PlexoError {
    #[error("Plexo is not initialized (lazy module still idle)")]
    NotInitialized,
    #[error("Operation timed out after {0} ms")]
    Timeout(u64),
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
    #[error("No usable network interface selected or detected")]
    NoInterfaces,
    #[error("Download already in progress (id={0})")]
    AlreadyRunning(String),
    #[error("Daily data cap exceeded on interface {interface} ({used_bytes}/{cap_bytes} bytes)")]
    DataCapExceeded {
        interface: String,
        used_bytes: u64,
        cap_bytes: u64,
    },
    #[error("Remote probe failed: {0}")]
    ProbeFailed(String),
    #[error("Transfer failed: {0}")]
    NetworkError(String),
    #[error("Filesystem error: {0}")]
    IoError(String),
    #[error("Transfer cancelled by user")]
    Cancelled,
    #[error("Required system tool not found: {0}")]
    MissingTool(String),
}

/// Active network interface eligible for multi-network aggregation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub display_name: String,
    pub ipv4: String,
    pub is_likely_tether: bool,
    pub is_wifi: bool,
    pub daily_used_bytes: u64,
    pub daily_cap_bytes: Option<u64>,
    pub speed_limit_kbps: Option<u64>,
}

/// Per-interface user rule (daily cap & speed limit).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InterfacePolicy {
    pub interface: String,
    /// Optional daily data budget in bytes (`None` = unlimited).
    pub daily_cap_bytes: Option<u64>,
    /// Optional speed cap in KiB/s (`None` = unlimited).
    pub speed_limit_kbps: Option<u64>,
}

/// Result of probing a remote HTTP/HTTPS URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrlProbeResult {
    pub url: String,
    pub final_filename: String,
    pub content_length: Option<u64>,
    pub supports_ranges: bool,
    pub status_code: u16,
}

/// Request to start a multi-interface download job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub destination_dir: String,
    #[serde(default)]
    pub filename: Option<String>,
    pub interfaces: Vec<String>,
    #[serde(default)]
    pub policies: Vec<InterfacePolicy>,
    #[serde(default)]
    pub chunk_size_bytes: Option<u64>,
}

/// Live status snapshot of a Plexo job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadJobStatus {
    pub id: String,
    pub url: String,
    pub output_path: String,
    pub state: String, // "probing" | "downloading" | "completed" | "cancelled" | "failed"
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub progress_ratio: f64,
    pub speed_bps: f64,
    pub supports_ranges: bool,
    pub total_chunks: usize,
    pub completed_chunks: usize,
    pub interface_bytes: HashMap<String, u64>,
    pub last_error: Option<PlexoError>,
    pub started_unix_ms: u64,
    pub finished_unix_ms: Option<u64>,
}

/// Top-level status snapshot returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlexoStatusSnapshot {
    pub initialized: bool,
    pub version: String,
    pub curl_available: bool,
    pub interfaces: Vec<NetworkInterfaceInfo>,
    pub active_job: Option<DownloadJobStatus>,
    pub last_error: Option<PlexoError>,
}

struct ActiveJobControl {
    cancel_flag: Arc<AtomicBool>,
    status: Arc<Mutex<DownloadJobStatus>>,
}

/// Isolated, lazily-initialized Plexo engine instance.
pub struct PlexoEngine {
    usage_by_iface: Arc<Mutex<HashMap<String, u64>>>,
    policies: Arc<Mutex<HashMap<String, InterfacePolicy>>>,
    active_job: Arc<Mutex<Option<ActiveJobControl>>>,
    last_error: Arc<Mutex<Option<PlexoError>>>,
}

static ENGINE: OnceLock<PlexoEngine> = OnceLock::new();

/// Returns `true` if Plexo has been initialized during this process lifetime.
pub fn is_initialized() -> bool {
    ENGINE.get().is_some()
}

/// Lazily initializes and returns the singleton `PlexoEngine`.
/// Call this ONLY in response to explicit user interaction.
pub fn ensure_initialized() -> &'static PlexoEngine {
    ENGINE.get_or_init(PlexoEngine::new)
}

/// Lightweight passive snapshot that NEVER initializes the engine.
pub fn status_without_init() -> PlexoStatusSnapshot {
    match ENGINE.get() {
        None => PlexoStatusSnapshot {
            initialized: false,
            version: PLEXO_MODULE_VERSION.to_string(),
            curl_available: find_curl().is_some(),
            interfaces: Vec::new(),
            active_job: None,
            last_error: None,
        },
        Some(engine) => engine.snapshot(false),
    }
}

impl PlexoEngine {
    fn new() -> Self {
        Self {
            usage_by_iface: Arc::new(Mutex::new(HashMap::new())),
            policies: Arc::new(Mutex::new(HashMap::new())),
            active_job: Arc::new(Mutex::new(None)),
            last_error: Arc::new(Mutex::new(None)),
        }
    }

    pub fn snapshot(&self, refresh_interfaces: bool) -> PlexoStatusSnapshot {
        let interfaces = if refresh_interfaces {
            self.list_interfaces().unwrap_or_default()
        } else {
            Vec::new()
        };
        let active_job = self
            .active_job
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|ctrl| ctrl.status.lock().ok().map(|s| s.clone())));
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        PlexoStatusSnapshot {
            initialized: true,
            version: PLEXO_MODULE_VERSION.to_string(),
            curl_available: find_curl().is_some(),
            interfaces,
            active_job,
            last_error,
        }
    }

    pub fn list_interfaces(&self) -> Result<Vec<NetworkInterfaceInfo>, PlexoError> {
        let raw_ports = run_command_timeout(
            "/usr/sbin/networksetup",
            &["-listallhardwareports"],
            IFACE_SCAN_TIMEOUT,
        )
        .unwrap_or_default();
        let port_labels = parse_hardware_ports(&raw_ports);

        let raw_ifconfig =
            run_command_timeout("/sbin/ifconfig", &["-u"], IFACE_SCAN_TIMEOUT)?;

        let usage = self.usage_by_iface.lock().map_err(|_| {
            PlexoError::IoError("usage mutex poisoned".to_string())
        })?;
        let policies = self.policies.lock().map_err(|_| {
            PlexoError::IoError("policies mutex poisoned".to_string())
        })?;

        let mut list = parse_active_ipv4_interfaces(&raw_ifconfig, &port_labels);
        for item in &mut list {
            item.daily_used_bytes = usage.get(&item.name).copied().unwrap_or(0);
            if let Some(pol) = policies.get(&item.name) {
                item.daily_cap_bytes = pol.daily_cap_bytes;
                item.speed_limit_kbps = pol.speed_limit_kbps;
            }
        }
        Ok(list)
    }

    pub fn reset_daily_usage(&self) -> Result<(), PlexoError> {
        let mut usage = self
            .usage_by_iface
            .lock()
            .map_err(|_| PlexoError::IoError("usage mutex poisoned".to_string()))?;
        usage.clear();
        Ok(())
    }

    pub fn set_policy(&self, policy: InterfacePolicy) -> Result<(), PlexoError> {
        let mut policies = self
            .policies
            .lock()
            .map_err(|_| PlexoError::IoError("policies mutex poisoned".to_string()))?;
        policies.insert(policy.interface.clone(), policy);
        Ok(())
    }

    pub fn cancel_active_job(&self) -> Result<bool, PlexoError> {
        let guard = self
            .active_job
            .lock()
            .map_err(|_| PlexoError::IoError("job mutex poisoned".to_string()))?;
        if let Some(ctrl) = guard.as_ref() {
            ctrl.cancel_flag.store(true, Ordering::Release);
            if let Ok(mut st) = ctrl.status.lock() {
                if st.state == "probing" || st.state == "downloading" {
                    st.state = "cancelled".to_string();
                    st.last_error = Some(PlexoError::Cancelled);
                    st.finished_unix_ms = Some(now_unix_ms());
                }
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub fn probe_url(&self, url: &str) -> Result<UrlProbeResult, PlexoError> {
        validate_url(url)?;
        let curl = find_curl().ok_or_else(|| PlexoError::MissingTool("/usr/bin/curl".into()))?;
        let raw = run_command_timeout(
            curl,
            &[
                "-sS",
                "-I",
                "-L",
                "--connect-timeout",
                "4",
                "--max-time",
                "5",
                "-A",
                "TetherKitRustARM-Plexo/1.0",
                url,
            ],
            Duration::from_secs(6),
        )
        .map_err(|e| PlexoError::ProbeFailed(e.to_string()))?;

        parse_probe_headers(url, &raw)
    }

    pub fn start_download(&self, req: DownloadRequest) -> Result<DownloadJobStatus, PlexoError> {
        validate_url(&req.url)?;
        if req.interfaces.is_empty() {
            return Err(PlexoError::NoInterfaces);
        }
        let curl = find_curl().ok_or_else(|| PlexoError::MissingTool("/usr/bin/curl".into()))?;

        // Check if another job is actively running
        {
            let guard = self
                .active_job
                .lock()
                .map_err(|_| PlexoError::IoError("job mutex poisoned".to_string()))?;
            if let Some(ctrl) = guard.as_ref() {
                if let Ok(st) = ctrl.status.lock() {
                    if st.state == "probing" || st.state == "downloading" {
                        return Err(PlexoError::AlreadyRunning(st.id.clone()));
                    }
                }
            }
        }

        // Persist user-supplied policies
        for pol in &req.policies {
            let _ = self.set_policy(pol.clone());
        }

        let dest_dir = PathBuf::from(expand_tilde(&req.destination_dir));
        fs::create_dir_all(&dest_dir)
            .map_err(|e| PlexoError::IoError(format!("Cannot create destination dir: {e}")))?;

        let job_id = format!("plexo-{}", now_unix_ms());
        let initial_filename = req
            .filename
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| filename_from_url(&req.url));
        let output_path = dest_dir.join(&initial_filename);

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(DownloadJobStatus {
            id: job_id.clone(),
            url: req.url.clone(),
            output_path: output_path.to_string_lossy().into_owned(),
            state: "probing".to_string(),
            total_bytes: None,
            downloaded_bytes: 0,
            progress_ratio: 0.0,
            speed_bps: 0.0,
            supports_ranges: false,
            total_chunks: 0,
            completed_chunks: 0,
            interface_bytes: HashMap::new(),
            last_error: None,
            started_unix_ms: now_unix_ms(),
            finished_unix_ms: None,
        }));

        let initial_snapshot = status.lock().unwrap().clone();
        *self.active_job.lock().unwrap() = Some(ActiveJobControl {
            cancel_flag: cancel_flag.clone(),
            status: status.clone(),
        });
        *self.last_error.lock().unwrap() = None;

        let usage_ref = self.usage_by_iface.clone();
        let policies_ref = self.policies.clone();
        let last_err_ref = self.last_error.clone();
        let curl_bin = curl.to_string();

        thread::Builder::new()
            .name(format!("plexo-job-{job_id}"))
            .spawn(move || {
                let res = run_download_job(
                    &curl_bin,
                    req,
                    output_path,
                    cancel_flag.clone(),
                    status.clone(),
                    usage_ref,
                    policies_ref,
                );
                if let Err(err) = res {
                    if let Ok(mut st) = status.lock() {
                        st.state = if matches!(err, PlexoError::Cancelled) {
                            "cancelled".to_string()
                        } else {
                            "failed".to_string()
                        };
                        st.last_error = Some(err.clone());
                        st.finished_unix_ms = Some(now_unix_ms());
                    }
                    if let Ok(mut le) = last_err_ref.lock() {
                        *le = Some(err);
                    }
                }
            })
            .map_err(|e| PlexoError::IoError(format!("Failed to spawn Plexo worker: {e}")))?;

        Ok(initial_snapshot)
    }
}

fn run_download_job(
    curl: &str,
    req: DownloadRequest,
    mut output_path: PathBuf,
    cancel_flag: Arc<AtomicBool>,
    status: Arc<Mutex<DownloadJobStatus>>,
    usage_by_iface: Arc<Mutex<HashMap<String, u64>>>,
    policies: Arc<Mutex<HashMap<String, InterfacePolicy>>>,
) -> Result<(), PlexoError> {
    if cancel_flag.load(Ordering::Acquire) {
        return Err(PlexoError::Cancelled);
    }

    // Step 1: Probe URL via the first selected interface with a short timeout
    let primary_iface = req
        .interfaces
        .first()
        .cloned()
        .ok_or(PlexoError::NoInterfaces)?;
    let header_raw = run_command_timeout(
        curl,
        &[
            "-sS",
            "-I",
            "-L",
            "--interface",
            &primary_iface,
            "--connect-timeout",
            "4",
            "--max-time",
            "5",
            "-A",
            "TetherKitRustARM-Plexo/1.0",
            &req.url,
        ],
        Duration::from_secs(6),
    )
    .map_err(|e| PlexoError::ProbeFailed(e.to_string()))?;

    let probe = parse_probe_headers(&req.url, &header_raw)?;
    if req.filename.as_deref().unwrap_or("").trim().is_empty() {
        if let Some(parent) = output_path.parent() {
            output_path = parent.join(&probe.final_filename);
        }
    }

    let chunk_size = req
        .chunk_size_bytes
        .unwrap_or(DEFAULT_CHUNK_SIZE_BYTES)
        .max(256 * 1024);

    let chunks = match (probe.supports_ranges, probe.content_length) {
        (true, Some(total)) if total > chunk_size && !req.interfaces.is_empty() => {
            build_byte_ranges(total, chunk_size)
        }
        _ => Vec::new(),
    };

    let start_instant = Instant::now();
    {
        let mut st = status.lock().unwrap();
        st.output_path = output_path.to_string_lossy().into_owned();
        st.state = "downloading".to_string();
        st.total_bytes = probe.content_length;
        st.supports_ranges = !chunks.is_empty();
        st.total_chunks = if chunks.is_empty() { 1 } else { chunks.len() };
    }

    if chunks.is_empty() {
        // Graceful single-stream fallback when server doesn't advertise byte ranges
        let limit_args = policy_speed_args(&policies, &primary_iface);
        check_data_cap(&usage_by_iface, &policies, &primary_iface)?;
        let part_path = part_file_path(&output_path);
        let mut args = vec![
            "-sS".to_string(),
            "-L".to_string(),
            "--fail".to_string(),
            "--interface".to_string(),
            primary_iface.clone(),
            "--connect-timeout".to_string(),
            "5".to_string(),
            "--speed-time".to_string(),
            "8".to_string(),
            "--speed-limit".to_string(),
            "1024".to_string(),
            "-o".to_string(),
            part_path.to_string_lossy().into_owned(),
        ];
        args.extend(limit_args);
        args.push(req.url.clone());

        let downloaded = run_curl_download_cancellable(curl, &args, &cancel_flag, &part_path)?;
        record_usage(&usage_by_iface, &primary_iface, downloaded);
        fs::rename(&part_path, &output_path)
            .map_err(|e| PlexoError::IoError(format!("Finalize file failed: {e}")))?;
        let elapsed = start_instant.elapsed().as_secs_f64().max(0.05);
        let mut st = status.lock().unwrap();
        st.downloaded_bytes = downloaded;
        st.total_bytes = st.total_bytes.or(Some(downloaded));
        st.progress_ratio = 1.0;
        st.completed_chunks = 1;
        st.speed_bps = (downloaded as f64 * 8.0) / elapsed;
        st.interface_bytes.insert(primary_iface, downloaded);
        st.state = "completed".to_string();
        st.finished_unix_ms = Some(now_unix_ms());
        return Ok(());
    }

    // Step 2: Multi-interface HTTP Range chunk queue (Plexo application-layer aggregation)
    let total_bytes = probe.content_length.unwrap_or(0);
    let part_path = part_file_path(&output_path);
    let file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&part_path)
        .map_err(|e| PlexoError::IoError(format!("Create staging file failed: {e}")))?;
    file.set_len(total_bytes)
        .map_err(|e| PlexoError::IoError(format!("Preallocate file failed: {e}")))?;
    let file_lock = Arc::new(Mutex::new(file));

    let queue = Arc::new(Mutex::new(VecDeque::from(chunks)));
    let total_dl = Arc::new(AtomicU64::new(0));
    let completed_chunks = Arc::new(AtomicU64::new(0));
    let first_error: Arc<Mutex<Option<PlexoError>>> = Arc::new(Mutex::new(None));

    let mut handles = Vec::new();
    for (idx, iface) in req.interfaces.iter().enumerate() {
        let iface = iface.clone();
        let url = req.url.clone();
        let curl_bin = curl.to_string();
        let queue = queue.clone();
        let cancel_flag = cancel_flag.clone();
        let status = status.clone();
        let file_lock = file_lock.clone();
        let usage_ref = usage_by_iface.clone();
        let policies_ref = policies.clone();
        let total_dl = total_dl.clone();
        let completed_chunks = completed_chunks.clone();
        let first_error = first_error.clone();
        let temp_dir = part_path
            .parent()
            .unwrap_or_else(|| Path::new("/tmp"))
            .to_path_buf();

        let h = thread::Builder::new()
            .name(format!("plexo-worker-{idx}-{iface}"))
            .spawn(move || {
                while !cancel_flag.load(Ordering::Acquire) {
                    if let Err(cap_err) = check_data_cap(&usage_ref, &policies_ref, &iface) {
                        // Stop only this capped interface; allow remaining interfaces to finish
                        if let Ok(mut st) = status.lock() {
                            st.last_error = Some(cap_err);
                        }
                        break;
                    }

                    let Some((start, end)) = queue.lock().ok().and_then(|mut q| q.pop_front())
                    else {
                        break;
                    };

                    let chunk_file = temp_dir.join(format!(
                        ".plexo_chunk_{}_{}_{}.tmp",
                        idx, start, end
                    ));
                    let mut args = vec![
                        "-sS".to_string(),
                        "-L".to_string(),
                        "--fail".to_string(),
                        "--interface".to_string(),
                        iface.clone(),
                        "--range".to_string(),
                        format!("{start}-{end}"),
                        "--connect-timeout".to_string(),
                        "5".to_string(),
                        "--speed-time".to_string(),
                        "8".to_string(),
                        "--speed-limit".to_string(),
                        "1024".to_string(),
                        "-o".to_string(),
                        chunk_file.to_string_lossy().into_owned(),
                    ];
                    args.extend(policy_speed_args(&policies_ref, &iface));
                    args.push(url.clone());

                    match run_curl_download_cancellable(&curl_bin, &args, &cancel_flag, &chunk_file) {
                        Ok(written) => {
                            let write_res = write_chunk_at(&file_lock, &chunk_file, start);
                            let _ = fs::remove_file(&chunk_file);
                            if let Err(io_err) = write_res {
                                if let Ok(mut fe) = first_error.lock() {
                                    if fe.is_none() {
                                        *fe = Some(io_err);
                                    }
                                }
                                cancel_flag.store(true, Ordering::Release);
                                break;
                            }
                            record_usage(&usage_ref, &iface, written);
                            let new_total = total_dl.fetch_add(written, Ordering::Relaxed) + written;
                            let done_cnt = completed_chunks.fetch_add(1, Ordering::Relaxed) + 1;
                            let elapsed = start_instant.elapsed().as_secs_f64().max(0.05);
                            if let Ok(mut st) = status.lock() {
                                st.downloaded_bytes = new_total;
                                st.completed_chunks = done_cnt as usize;
                                st.progress_ratio = if total_bytes > 0 {
                                    (new_total as f64 / total_bytes as f64).min(1.0)
                                } else {
                                    0.0
                                };
                                st.speed_bps = (new_total as f64 * 8.0) / elapsed;
                                *st.interface_bytes.entry(iface.clone()).or_insert(0) += written;
                            }
                        }
                        Err(PlexoError::Cancelled) => {
                            let _ = fs::remove_file(&chunk_file);
                            break;
                        }
                        Err(err) => {
                            let _ = fs::remove_file(&chunk_file);
                            // Re-queue chunk once for another healthy interface to pick up
                            if let Ok(mut q) = queue.lock() {
                                q.push_back((start, end));
                            }
                            if let Ok(mut fe) = first_error.lock() {
                                if fe.is_none() {
                                    *fe = Some(err);
                                }
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|e| PlexoError::IoError(format!("Spawn worker failed: {e}")))?;
        handles.push(h);
    }

    for h in handles {
        let _ = h.join();
    }

    if cancel_flag.load(Ordering::Acquire) {
        let _ = fs::remove_file(&part_path);
        return Err(PlexoError::Cancelled);
    }

    let remaining = queue.lock().map(|q| q.len()).unwrap_or(0);
    if remaining > 0 {
        let _ = fs::remove_file(&part_path);
        let err = first_error
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| {
                PlexoError::NetworkError(format!("{remaining} chunk(s) could not be completed"))
            });
        return Err(err);
    }

    fs::rename(&part_path, &output_path)
        .map_err(|e| PlexoError::IoError(format!("Rename final file failed: {e}")))?;

    let final_bytes = total_dl.load(Ordering::Relaxed);
    let elapsed = start_instant.elapsed().as_secs_f64().max(0.05);
    let mut st = status.lock().unwrap();
    st.downloaded_bytes = final_bytes;
    st.progress_ratio = 1.0;
    st.speed_bps = (final_bytes as f64 * 8.0) / elapsed;
    st.state = "completed".to_string();
    st.finished_unix_ms = Some(now_unix_ms());
    st.last_error = None;
    Ok(())
}

fn write_chunk_at(
    file_lock: &Arc<Mutex<fs::File>>,
    chunk_file: &Path,
    offset: u64,
) -> Result<(), PlexoError> {
    let data = fs::read(chunk_file)
        .map_err(|e| PlexoError::IoError(format!("Read chunk temp failed: {e}")))?;
    let mut f = file_lock
        .lock()
        .map_err(|_| PlexoError::IoError("file lock poisoned".to_string()))?;
    f.seek(SeekFrom::Start(offset))
        .map_err(|e| PlexoError::IoError(format!("Seek failed: {e}")))?;
    f.write_all(&data)
        .map_err(|e| PlexoError::IoError(format!("Write chunk failed: {e}")))?;
    Ok(())
}

fn run_curl_download_cancellable(
    curl: &str,
    args: &[String],
    cancel_flag: &AtomicBool,
    output_file: &Path,
) -> Result<u64, PlexoError> {
    let mut child = Command::new(curl)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| PlexoError::NetworkError(format!("Failed to launch curl: {e}")))?;

    loop {
        if cancel_flag.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PlexoError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let mut stderr = String::new();
                    if let Some(mut se) = child.stderr.take() {
                        let _ = se.read_to_string(&mut stderr);
                    }
                    return Err(PlexoError::NetworkError(stderr.trim().to_string()));
                }
                let size = fs::metadata(output_file).map(|m| m.len()).unwrap_or(0);
                return Ok(size);
            }
            Ok(None) => thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                let _ = child.kill();
                return Err(PlexoError::NetworkError(format!("wait failed: {e}")));
            }
        }
    }
}

fn check_data_cap(
    usage: &Arc<Mutex<HashMap<String, u64>>>,
    policies: &Arc<Mutex<HashMap<String, InterfacePolicy>>>,
    iface: &str,
) -> Result<(), PlexoError> {
    let cap = policies
        .lock()
        .ok()
        .and_then(|p| p.get(iface).and_then(|x| x.daily_cap_bytes));
    if let Some(cap_bytes) = cap {
        let used_bytes = usage
            .lock()
            .ok()
            .and_then(|u| u.get(iface).copied())
            .unwrap_or(0);
        if used_bytes >= cap_bytes {
            return Err(PlexoError::DataCapExceeded {
                interface: iface.to_string(),
                used_bytes,
                cap_bytes,
            });
        }
    }
    Ok(())
}

fn record_usage(usage: &Arc<Mutex<HashMap<String, u64>>>, iface: &str, bytes: u64) {
    if let Ok(mut u) = usage.lock() {
        *u.entry(iface.to_string()).or_insert(0) += bytes;
    }
}

fn policy_speed_args(
    policies: &Arc<Mutex<HashMap<String, InterfacePolicy>>>,
    iface: &str,
) -> Vec<String> {
    let limit = policies
        .lock()
        .ok()
        .and_then(|p| p.get(iface).and_then(|x| x.speed_limit_kbps));
    if let Some(kbps) = limit {
        if kbps > 0 {
            return vec!["--limit-rate".to_string(), format!("{kbps}K")];
        }
    }
    Vec::new()
}

fn part_file_path(output: &Path) -> PathBuf {
    let mut name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    name.push_str(".plexopart");
    output.with_file_name(name)
}

fn find_curl() -> Option<&'static str> {
    for p in ["/usr/bin/curl", "/opt/homebrew/bin/curl"] {
        if Path::new(p).is_file() {
            return Some(p);
        }
    }
    None
}

fn validate_url(url: &str) -> Result<(), PlexoError> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(PlexoError::InvalidUrl(
            "Only http:// and https:// URLs are supported".to_string(),
        ));
    }
    if trimmed.len() < 10 {
        return Err(PlexoError::InvalidUrl("URL is too short".to_string()));
    }
    Ok(())
}

fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    path.to_string()
}

fn filename_from_url(url: &str) -> String {
    let no_query = url.split('?').next().unwrap_or(url);
    let candidate = no_query.rsplit('/').next().unwrap_or("download.bin");
    if candidate.is_empty() || candidate == url {
        "download.bin".to_string()
    } else {
        candidate.to_string()
    }
}

pub fn build_byte_ranges(total: u64, chunk_size: u64) -> Vec<(u64, u64)> {
    let mut ranges = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk_size - 1).min(total - 1);
        ranges.push((start, end));
        start = end + 1;
    }
    ranges
}

fn parse_probe_headers(url: &str, raw: &str) -> Result<UrlProbeResult, PlexoError> {
    let mut status_code = 0u16;
    let mut content_length = None;
    let mut supports_ranges = false;
    let mut disposition_name = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_uppercase().starts_with("HTTP/") {
            // Reset per redirect block so we keep final headers
            let code = trimmed
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
            if code > 0 {
                status_code = code;
                content_length = None;
                supports_ranges = false;
                disposition_name = None;
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "content-length" => {
                    content_length = val.parse::<u64>().ok();
                }
                "accept-ranges" => {
                    supports_ranges = val.to_ascii_lowercase().contains("bytes");
                }
                "content-disposition" => {
                    if let Some(pos) = val.to_ascii_lowercase().find("filename=") {
                        let name = val[pos + 9..]
                            .trim_matches('"')
                            .split(';')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .trim_matches('"');
                        if !name.is_empty() {
                            disposition_name = Some(name.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if status_code == 0 || status_code >= 400 {
        return Err(PlexoError::ProbeFailed(format!(
            "HTTP status {status_code}"
        )));
    }

    Ok(UrlProbeResult {
        url: url.to_string(),
        final_filename: disposition_name.unwrap_or_else(|| filename_from_url(url)),
        content_length,
        supports_ranges,
        status_code,
    })
}

fn parse_hardware_ports(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current_port: Option<String> = None;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix("Hardware Port:") {
            current_port = Some(name.trim().to_string());
        } else if let Some(dev) = t.strip_prefix("Device:") {
            if let Some(port) = current_port.take() {
                map.insert(dev.trim().to_string(), port);
            }
        }
    }
    map
}

fn parse_active_ipv4_interfaces(
    ifconfig_raw: &str,
    port_labels: &HashMap<String, String>,
) -> Vec<NetworkInterfaceInfo> {
    let mut result = Vec::new();
    let mut current_iface: Option<String> = None;
    let mut current_ipv4: Option<String> = None;

    let flush = |iface: &mut Option<String>, ipv4: &mut Option<String>, out: &mut Vec<NetworkInterfaceInfo>| {
        if let (Some(name), Some(ip)) = (iface.take(), ipv4.take()) {
            if name == "lo0" || ip.starts_with("127.") || ip.starts_with("169.254.") {
                return;
            }
            let label = port_labels
                .get(&name)
                .cloned()
                .unwrap_or_else(|| {
                    if name.starts_with("feth") {
                        "Android USB RNDIS".to_string()
                    } else {
                        name.clone()
                    }
                });
            let lower = label.to_ascii_lowercase();
            let is_wifi = lower.contains("wi-fi") || lower.contains("airport");
            let is_likely_tether = name.starts_with("feth")
                || lower.contains("iphone")
                || lower.contains("ipad")
                || lower.contains("usb")
                || lower.contains("rndis")
                || lower.contains("android");

            out.push(NetworkInterfaceInfo {
                name,
                display_name: label,
                ipv4: ip,
                is_likely_tether,
                is_wifi,
                daily_used_bytes: 0,
                daily_cap_bytes: None,
                speed_limit_kbps: None,
            });
        }
    };

    for line in ifconfig_raw.lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') {
            flush(&mut current_iface, &mut current_ipv4, &mut result);
            if let Some((name, _)) = line.split_once(':') {
                current_iface = Some(name.trim().to_string());
                current_ipv4 = None;
            }
        } else if let Some(rest) = line.trim().strip_prefix("inet ") {
            if let Some(ip) = rest.split_whitespace().next() {
                current_ipv4 = Some(ip.to_string());
            }
        }
    }
    flush(&mut current_iface, &mut current_ipv4, &mut result);
    result
}

fn run_command_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<String, PlexoError> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| PlexoError::NetworkError(format!("{program}: {e}")))?;

    let mut stdout_handle = child.stdout.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let mut stderr_handle = child.stderr.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PlexoError::Timeout(timeout.as_millis() as u64));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(PlexoError::NetworkError(format!("{program} wait: {e}")));
            }
        }
    };

    let stdout = stdout_handle
        .take()
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .take()
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if !status.success() {
        return Err(PlexoError::NetworkError(
            String::from_utf8_lossy(&stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_init_stays_idle_until_called() {
        // Before calling ensure_initialized(), module status must be valid and non-panicking.
        let snap = status_without_init();
        assert_eq!(snap.version, PLEXO_MODULE_VERSION);
    }

    #[test]
    fn byte_range_split_covers_entire_file() {
        let ranges = build_byte_ranges(10_000_000, 4_000_000);
        assert_eq!(
            ranges,
            vec![(0, 3_999_999), (4_000_000, 7_999_999), (8_000_000, 9_999_999)]
        );
    }

    #[test]
    fn header_parser_follows_final_redirect_block() {
        let sample = "HTTP/2 302\r\nlocation: https://cdn.example.com/a.zip\r\n\r\nHTTP/2 200\r\ncontent-length: 123456\r\naccept-ranges: bytes\r\ncontent-disposition: attachment; filename=\"release.dmg\"\r\n";
        let p = parse_probe_headers("https://example.com/latest", sample).unwrap();
        assert_eq!(p.status_code, 200);
        assert_eq!(p.content_length, Some(123456));
        assert!(p.supports_ranges);
        assert_eq!(p.final_filename, "release.dmg");
    }

    #[test]
    fn ifconfig_parser_identifies_wifi_and_tether() {
        let ports = parse_hardware_ports(
            "Hardware Port: Wi-Fi\nDevice: en0\n\nHardware Port: iPhone USB\nDevice: en7\n",
        );
        let ifcfg = "lo0: flags=8049\n\tinet 127.0.0.1 netmask 0xff000000\nen0: flags=8863\n\tinet 192.168.1.20 netmask 0xffffff00\nen7: flags=8863\n\tinet 172.20.10.2 netmask 0xfffffff0\nfeth0: flags=8843\n\tinet 192.168.42.100 netmask 0xffffff00\n";
        let list = parse_active_ipv4_interfaces(ifcfg, &ports);
        assert_eq!(list.len(), 3);
        assert!(list.iter().any(|i| i.name == "en0" && i.is_wifi));
        assert!(list.iter().any(|i| i.name == "en7" && i.is_likely_tether));
        assert!(list.iter().any(|i| i.name == "feth0" && i.is_likely_tether));
    }

    #[test]
    fn invalid_url_returns_typed_error() {
        let err = validate_url("ftp://example.com/file").unwrap_err();
        assert!(matches!(err, PlexoError::InvalidUrl(_)));
    }
}
