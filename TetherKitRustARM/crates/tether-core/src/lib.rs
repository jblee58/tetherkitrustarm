//! TetherKitRustARM Core engine + C ABI exported to Swift (`CTetherCore`).
//!
//! Includes:
//! - Explicit non-blocking boot state (`Booting -> DetectingDevice -> Ready | Degraded | Error`)
//! - Universal multi-device discovery (`AndroidProvider` + `IPhoneProvider`)
//! - Embedded `CHANGELOG.md` for offline Patch Notes fallback
//! - Strictly lazy, isolated `plexo_core` C ABI facade (never initialized on startup)

pub mod session;

use plexo_core::{DownloadRequest, InterfacePolicy, PlexoError};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tether_net::{inspect_environment, DarwinEnvStatus};
use tether_usb::provider::{discover_all_devices, DetectedDevice};
use tether_usb::{enable_adb_tethering, UsbDeviceSummary};

pub const CORE_VERSION: &str = "2.0.0-rust-arm64";
pub const APP_SEMVER: &str = "2.0.0";
pub const EMBEDDED_CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

const DEFAULT_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(3);

/// Explicit top-level state machine for non-blocking startup and runtime status.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", content = "reason", rename_all = "snake_case")]
pub enum BootState {
    Booting,
    DetectingDevice,
    Ready,
    Degraded(String),
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreSnapshot {
    pub version: String,
    pub semver: String,
    pub arch: String,
    pub boot_state: BootState,
    pub environment: DarwinEnvStatus,
    pub devices: Vec<UsbDeviceSummary>,
    pub unified_devices: Vec<DetectedDevice>,
    pub provider_warnings: Vec<String>,
    pub timestamp_unix_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlexoEnvelope<T: Serialize> {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<PlexoError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

/// Builds a bounded, non-blocking snapshot combining Darwin kernel status,
/// Android USB/ADB devices, and native iPhone USB hotspot devices.
pub fn build_snapshot() -> Result<CoreSnapshot, String> {
    let environment = inspect_environment();
    let (unified_devices, provider_warnings) = discover_all_devices(DEFAULT_SNAPSHOT_TIMEOUT);

    // Keep legacy `devices` populated for backwards compatibility with existing IPC/RPC callers.
    let devices: Vec<UsbDeviceSummary> = unified_devices
        .iter()
        .filter_map(|d| d.legacy_usb.clone())
        .collect();

    let boot_state = if !provider_warnings.is_empty() && unified_devices.is_empty() {
        BootState::Degraded(provider_warnings.join(" | "))
    } else if !environment.sysctl_issues.is_empty() && unified_devices.is_empty() {
        BootState::Degraded(environment.sysctl_issues.join(" | "))
    } else {
        BootState::Ready
    };

    Ok(CoreSnapshot {
        version: CORE_VERSION.to_string(),
        semver: APP_SEMVER.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        boot_state,
        environment,
        devices,
        unified_devices,
        provider_warnings,
        timestamp_unix_ms: now_unix_ms(),
    })
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn to_owned_c_json<T: Serialize>(value: &T) -> *mut c_char {
    let json = serde_json::to_string(value)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"serialization failed: {e}\"}}"));
    CString::new(json)
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, PlexoError> {
    if ptr.is_null() {
        return Err(PlexoError::InvalidUrl("NULL C string pointer".to_string()));
    }
    let c = unsafe { CStr::from_ptr(ptr) };
    c.to_str()
        .map_err(|_| PlexoError::InvalidUrl("Invalid UTF-8 input".to_string()))
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_version() -> *const c_char {
    c"2.0.0-rust-arm64".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_semver() -> *const c_char {
    c"2.0.0".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_embedded_changelog() -> *mut c_char {
    CString::new(EMBEDDED_CHANGELOG)
        .unwrap_or_else(|_| CString::new("# Changelog\n").unwrap())
        .into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_check_environment_json() -> *mut c_char {
    to_owned_c_json(&inspect_environment())
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_discover_devices_json() -> *mut c_char {
    let (unified, _) = discover_all_devices(DEFAULT_SNAPSHOT_TIMEOUT);
    let legacy: Vec<UsbDeviceSummary> = unified
        .into_iter()
        .filter_map(|d| d.legacy_usb)
        .collect();
    to_owned_c_json(&legacy)
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_snapshot_json() -> *mut c_char {
    match build_snapshot() {
        Ok(snap) => to_owned_c_json(&snap),
        Err(err) => to_owned_c_json(&ActionResult {
            ok: false,
            message: err,
        }),
    }
}

/// Enables RNDIS USB tethering on an Android device via ADB serial.
///
/// # Safety
/// `serial` must be a valid NUL-terminated UTF-8 C string or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_core_enable_adb_tethering_json(serial: *const c_char) -> *mut c_char {
    if serial.is_null() {
        return to_owned_c_json(&ActionResult {
            ok: false,
            message: "null serial pointer".to_string(),
        });
    }
    let c_str = unsafe { CStr::from_ptr(serial) };
    let Ok(serial_str) = c_str.to_str() else {
        return to_owned_c_json(&ActionResult {
            ok: false,
            message: "invalid UTF-8 serial".to_string(),
        });
    };
    match enable_adb_tethering(serial_str) {
        Ok(msg) => to_owned_c_json(&ActionResult {
            ok: true,
            message: msg,
        }),
        Err(err) => to_owned_c_json(&ActionResult {
            ok: false,
            message: err.to_string(),
        }),
    }
}

// ---------------------------------------------------------------------------
// Isolated, Lazily-Initialized Plexo C ABI Facade
// ---------------------------------------------------------------------------

/// Passive status read: NEVER initializes `plexo_core`.
#[unsafe(no_mangle)]
pub extern "C" fn tether_plexo_status_json() -> *mut c_char {
    let snap = plexo_core::status_without_init();
    to_owned_c_json(&PlexoEnvelope {
        ok: true,
        error: None,
        data: Some(snap),
    })
}

/// Explicit lazy initialization + interface scan triggered ONLY on user request.
#[unsafe(no_mangle)]
pub extern "C" fn tether_plexo_init_and_scan_json() -> *mut c_char {
    let engine = plexo_core::ensure_initialized();
    let snap = engine.snapshot(true);
    to_owned_c_json(&PlexoEnvelope {
        ok: true,
        error: None,
        data: Some(snap),
    })
}

/// Probes an HTTP/HTTPS URL for `Content-Length` and `Accept-Ranges` (4s timeout).
///
/// # Safety
/// `url` must be a valid NUL-terminated UTF-8 C string or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_plexo_probe_url_json(url: *const c_char) -> *mut c_char {
    let url_str = match cstr_to_str(url) {
        Ok(s) => s,
        Err(e) => {
            return to_owned_c_json(&PlexoEnvelope::<()> {
                ok: false,
                error: Some(e),
                data: None,
            })
        }
    };
    let engine = plexo_core::ensure_initialized();
    match engine.probe_url(url_str) {
        Ok(res) => to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(res),
        }),
        Err(e) => to_owned_c_json(&PlexoEnvelope::<()> {
            ok: false,
            error: Some(e),
            data: None,
        }),
    }
}

/// Starts a multi-interface chunked download job from a JSON `DownloadRequest`.
///
/// # Safety
/// `req_json` must be a valid NUL-terminated UTF-8 C string or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_plexo_start_download_json(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_str(req_json) {
        Ok(s) => s,
        Err(e) => {
            return to_owned_c_json(&PlexoEnvelope::<()> {
                ok: false,
                error: Some(e),
                data: None,
            })
        }
    };
    let req: DownloadRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(err) => {
            return to_owned_c_json(&PlexoEnvelope::<()> {
                ok: false,
                error: Some(PlexoError::InvalidUrl(format!("Invalid request JSON: {err}"))),
                data: None,
            })
        }
    };
    let engine = plexo_core::ensure_initialized();
    match engine.start_download(req) {
        Ok(job) => to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(job),
        }),
        Err(e) => to_owned_c_json(&PlexoEnvelope::<()> {
            ok: false,
            error: Some(e),
            data: None,
        }),
    }
}

/// Cancels any active Plexo download job (does not initialize Plexo if idle).
#[unsafe(no_mangle)]
pub extern "C" fn tether_plexo_cancel_json() -> *mut c_char {
    if !plexo_core::is_initialized() {
        return to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(false),
        });
    }
    match plexo_core::ensure_initialized().cancel_active_job() {
        Ok(cancelled) => to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(cancelled),
        }),
        Err(e) => to_owned_c_json(&PlexoEnvelope::<()> {
            ok: false,
            error: Some(e),
            data: None,
        }),
    }
}

/// Updates an interface policy (daily data cap / speed limit).
///
/// # Safety
/// `policy_json` must be a valid NUL-terminated UTF-8 C string or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_plexo_set_policy_json(policy_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_str(policy_json) {
        Ok(s) => s,
        Err(e) => {
            return to_owned_c_json(&PlexoEnvelope::<()> {
                ok: false,
                error: Some(e),
                data: None,
            })
        }
    };
    let pol: InterfacePolicy = match serde_json::from_str(raw) {
        Ok(p) => p,
        Err(err) => {
            return to_owned_c_json(&PlexoEnvelope::<()> {
                ok: false,
                error: Some(PlexoError::InvalidUrl(format!("Invalid policy JSON: {err}"))),
                data: None,
            })
        }
    };
    match plexo_core::ensure_initialized().set_policy(pol) {
        Ok(()) => to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(true),
        }),
        Err(e) => to_owned_c_json(&PlexoEnvelope::<()> {
            ok: false,
            error: Some(e),
            data: None,
        }),
    }
}

/// Resets per-interface daily byte counters in Plexo.
#[unsafe(no_mangle)]
pub extern "C" fn tether_plexo_reset_usage_json() -> *mut c_char {
    if !plexo_core::is_initialized() {
        return to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(true),
        });
    }
    match plexo_core::ensure_initialized().reset_daily_usage() {
        Ok(()) => to_owned_c_json(&PlexoEnvelope {
            ok: true,
            error: None,
            data: Some(true),
        }),
        Err(e) => to_owned_c_json(&PlexoEnvelope::<()> {
            ok: false,
            error: Some(e),
            data: None,
        }),
    }
}

/// Frees a C string allocated by `tether_core_*` or `tether_plexo_*`.
///
/// # Safety
/// `ptr` must have been returned by a `tether_core_*` / `tether_plexo_*` function and freed at most once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_core_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_changelog_is_non_empty() {
        assert!(EMBEDDED_CHANGELOG.contains("2.0.0"));
        assert!(EMBEDDED_CHANGELOG.contains("plexo_core"));
    }

    #[test]
    fn plexo_stays_lazy_on_core_snapshot() {
        let snap = build_snapshot().expect("snapshot should succeed even with no phone");
        assert_eq!(snap.semver, APP_SEMVER);
        assert!(!plexo_core::is_initialized());
    }
}
