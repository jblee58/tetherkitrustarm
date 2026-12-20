//! Multi-device RNDIS <-> Darwin `feth` <-> `BPF` session manager in pure Rust.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tether_net::bpf::BpfLink;
use tether_net::feth::FethPair;
use tether_net::network::{apply_dhcp, clear_dhcp, query_network_state, NetworkState};
use tether_rndis::{decode_packets, encode_halt_msg, encode_packet};
use tether_usb::rndis_usb::open_and_initialize_rndis;
use nusb::transfer::{ControlOut, ControlType, Recipient};
use nusb::MaybeFuture;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub stable_id: String,
    pub display_name: String,
    pub interface: String,
    pub mtu: u32,
    pub link_speed_mbps: u32,
    pub network: NetworkState,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_frames: u64,
    pub tx_frames: u64,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub uptime_secs: u64,
    pub is_running: bool,
    pub last_error: Option<String>,
}

struct Counters {
    rx_bytes: AtomicU64,
    tx_bytes: AtomicU64,
    rx_frames: AtomicU64,
    tx_frames: AtomicU64,
    last_rx_bytes: Mutex<(u64, Instant)>,
    last_tx_bytes: Mutex<(u64, Instant)>,
    last_rx_bps: Mutex<f64>,
    last_tx_bps: Mutex<f64>,
}

impl Counters {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            rx_bytes: AtomicU64::new(0),
            tx_bytes: AtomicU64::new(0),
            rx_frames: AtomicU64::new(0),
            tx_frames: AtomicU64::new(0),
            last_rx_bytes: Mutex::new((0, now)),
            last_tx_bytes: Mutex::new((0, now)),
            last_rx_bps: Mutex::new(0.0),
            last_tx_bps: Mutex::new(0.0),
        }
    }

    fn sample_rates(&self) -> (f64, f64) {
        let now = Instant::now();
        let cur_rx = self.rx_bytes.load(Ordering::Relaxed);
        let cur_tx = self.tx_bytes.load(Ordering::Relaxed);

        let rx_bps = {
            let mut prev = self.last_rx_bytes.lock().unwrap();
            let dt = now.duration_since(prev.1).as_secs_f64();
            let mut rate = self.last_rx_bps.lock().unwrap();
            if dt >= 0.2 {
                let delta = cur_rx.saturating_sub(prev.0);
                *rate = (delta as f64 * 8.0) / dt;
                *prev = (cur_rx, now);
            }
            *rate
        };

        let tx_bps = {
            let mut prev = self.last_tx_bytes.lock().unwrap();
            let dt = now.duration_since(prev.1).as_secs_f64();
            let mut rate = self.last_tx_bps.lock().unwrap();
            if dt >= 0.2 {
                let delta = cur_tx.saturating_sub(prev.0);
                *rate = (delta as f64 * 8.0) / dt;
                *prev = (cur_tx, now);
            }
            *rate
        };

        (rx_bps, tx_bps)
    }
}

struct ManagedSession {
    stable_id: String,
    display_name: String,
    system_iface: String,
    mtu: u32,
    link_speed_mbps: u32,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
    counters: Arc<Counters>,
    last_error: Arc<Mutex<Option<String>>>,
    bpf_link: Arc<BpfLink>,
    _feth_pair: FethPair,
    _control_iface: nusb::Interface,
    _data_iface: nusb::Interface,
    rx_thread: Option<JoinHandle<()>>,
    tx_thread: Option<JoinHandle<()>>,
}

impl ManagedSession {
    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        self.bpf_link.interrupt();
        clear_dhcp(&self.system_iface);
        if let Some(t) = self.rx_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.tx_thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for ManagedSession {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct SessionManager {
    sessions: Mutex<HashMap<String, ManagedSession>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn start_session(
        &self,
        stable_id: &str,
        desired_mtu: u32,
        set_default_route: bool,
    ) -> Result<SessionSnapshot, String> {
        {
            let guard = self.sessions.lock().unwrap();
            if guard.contains_key(stable_id) {
                return Err(format!("Session already running for {stable_id}"));
            }
        }

        let usb = open_and_initialize_rndis(stable_id, desired_mtu)
            .map_err(|e| format!("USB/RNDIS init failed: {e}"))?;

        let feth_pair = FethPair::create(usb.params.mtu, usb.params.device_mac)
            .map_err(|e| format!("feth creation failed: {e}"))?;

        let sys_iface = feth_pair.system_side.name().to_string();
        let drv_iface = feth_pair.driver_side.name().to_string();
        let max_frame = usb.params.mtu as usize + 14;

        let bpf = BpfLink::open(&drv_iface, max_frame)
            .map_err(|e| format!("BPF open on {drv_iface} failed: {e}"))?;
        let bpf_arc = Arc::new(bpf);

        // Open a second BPF fd on `drv_iface` for TX extraction so RX write() & TX read()
        // never contend. BIOCSSEESENT=0 ensures RX writes are not looped back to TX read fd.
        let mut bpf_tx = BpfLink::open(&drv_iface, max_frame)
            .map_err(|e| format!("BPF TX open on {drv_iface} failed: {e}"))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Counters::new());
        let last_error = Arc::new(Mutex::new(None));

        let control_iface = usb.control_iface;
        let control_iface_num = usb.control_iface_num;
        let _data_iface = usb._data_iface;
        let display_name = usb.display_name;
        let params = usb.params;
        let mut bulk_in = usb.bulk_in;
        let mut bulk_out = usb.bulk_out;
        let tx_max = params.device_max_transfer_size as usize;

        // RX thread: USB bulk IN -> RNDIS decode -> BPF write into macOS
        let rx_stop = stop_flag.clone();
        let rx_bpf = bpf_arc.clone();
        let rx_counters = counters.clone();
        let rx_err = last_error.clone();
        let rx_thread = std::thread::Builder::new()
            .name(format!("rx-{sys_iface}"))
            .spawn(move || {
                let mut pool = 0;
                while pool < 12 {
                    let buf = bulk_in.allocate(16384);
                    bulk_in.submit(buf);
                    pool += 1;
                }
                while !rx_stop.load(Ordering::Acquire) {
                    let Some(comp) = bulk_in.wait_next_complete(Duration::from_millis(200)) else {
                        continue;
                    };
                    let mut buf = comp.buffer;
                    if comp.status.is_ok() && !buf.is_empty() {
                        if let Ok(frames) = decode_packets(&buf) {
                            for frame in frames {
                                if rx_bpf.write_frame(frame).is_ok() {
                                    rx_counters
                                        .rx_bytes
                                        .fetch_add(frame.len() as u64, Ordering::Relaxed);
                                    rx_counters.rx_frames.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                    } else if let Err(e) = comp.status {
                        if !rx_stop.load(Ordering::Acquire) {
                            *rx_err.lock().unwrap() = Some(format!("USB RX: {e:?}"));
                            if e == nusb::transfer::TransferError::Disconnected {
                                rx_stop.store(true, Ordering::Release);
                                break;
                            }
                        }
                    }
                    buf.clear();
                    buf.set_requested_len(16384);
                    bulk_in.submit(buf);
                }
                bulk_in.cancel_all();
            })
            .map_err(|e| format!("Spawn RX thread: {e}"))?;

        // TX thread: BPF read from macOS -> RNDIS encode -> USB bulk OUT
        let tx_stop = stop_flag.clone();
        let tx_counters = counters.clone();
        let tx_err = last_error.clone();
        let tx_thread = std::thread::Builder::new()
            .name(format!("tx-{sys_iface}"))
            .spawn(move || {
                let mut pkt = Vec::with_capacity(2048);
                while !tx_stop.load(Ordering::Acquire) {
                    match bpf_tx.read_frames() {
                        Ok(frames) => {
                            for frame in frames {
                                pkt.clear();
                                encode_packet(&frame, &mut pkt);
                                if pkt.len() > tx_max {
                                    continue;
                                }
                                let mut out_buf = bulk_out.allocate(pkt.len());
                                out_buf.extend_from_slice(&pkt);
                                let comp = bulk_out.transfer_blocking(out_buf, Duration::from_millis(500));
                                if comp.status.is_ok() {
                                    tx_counters
                                        .tx_bytes
                                        .fetch_add(frame.len() as u64, Ordering::Relaxed);
                                    tx_counters.tx_frames.fetch_add(1, Ordering::Relaxed);
                                } else if let Err(e) = comp.status {
                                    if e == nusb::transfer::TransferError::Disconnected {
                                        tx_stop.store(true, Ordering::Release);
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            *tx_err.lock().unwrap() = Some(format!("BPF TX: {e}"));
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                }
            })
            .map_err(|e| format!("Spawn TX thread: {e}"))?;

        // Data-plane is now live; run DHCP on system-side fethX
        let net_state = match apply_dhcp(&sys_iface, set_default_route) {
            Ok(net) => net,
            Err(e) => {
                stop_flag.store(true, Ordering::Release);
                bpf_arc.interrupt();
                let _ = rx_thread.join();
                let _ = tx_thread.join();
                let halt = encode_halt_msg(999);
                let _ = control_iface
                    .control_out(
                        ControlOut {
                            control_type: ControlType::Class,
                            recipient: Recipient::Interface,
                            request: 0x00,
                            value: 0,
                            index: control_iface_num as u16,
                            data: &halt,
                        },
                        Duration::from_millis(300),
                    )
                    .wait();
                return Err(format!("{e}"));
            }
        };

        let managed = ManagedSession {
            stable_id: stable_id.to_string(),
            display_name,
            system_iface: sys_iface.clone(),
            mtu: params.mtu,
            link_speed_mbps: params.link_speed_mbps,
            started_at: Instant::now(),
            stop_flag,
            counters,
            last_error,
            bpf_link: bpf_arc,
            _feth_pair: feth_pair,
            _control_iface: control_iface,
            _data_iface,
            rx_thread: Some(rx_thread),
            tx_thread: Some(tx_thread),
        };

        let snap = SessionSnapshot {
            stable_id: managed.stable_id.clone(),
            display_name: managed.display_name.clone(),
            interface: managed.system_iface.clone(),
            mtu: managed.mtu,
            link_speed_mbps: managed.link_speed_mbps,
            network: net_state,
            rx_bytes: 0,
            tx_bytes: 0,
            rx_frames: 0,
            tx_frames: 0,
            rx_bps: 0.0,
            tx_bps: 0.0,
            uptime_secs: 0,
            is_running: true,
            last_error: None,
        };

        self.sessions
            .lock()
            .unwrap()
            .insert(stable_id.to_string(), managed);

        Ok(snap)
    }

    pub fn stop_session(&self, stable_id: &str) -> bool {
        let removed = self.sessions.lock().unwrap().remove(stable_id);
        if let Some(mut session) = removed {
            session.stop();
            true
        } else {
            false
        }
    }

    pub fn stop_all(&self) -> usize {
        let mut all = self.sessions.lock().unwrap();
        let count = all.len();
        for (_, mut s) in all.drain() {
            s.stop();
        }
        count
    }

    pub fn snapshots(&self) -> Vec<SessionSnapshot> {
        let mut guard = self.sessions.lock().unwrap();
        let mut dead = Vec::new();
        let mut out = Vec::new();

        for (id, s) in guard.iter() {
            let running = !s.stop_flag.load(Ordering::Acquire);
            if !running {
                dead.push(id.clone());
                continue;
            }
            let (rx_bps, tx_bps) = s.counters.sample_rates();
            let net = query_network_state(&s.system_iface);
            out.push(SessionSnapshot {
                stable_id: s.stable_id.clone(),
                display_name: s.display_name.clone(),
                interface: s.system_iface.clone(),
                mtu: s.mtu,
                link_speed_mbps: s.link_speed_mbps,
                network: net,
                rx_bytes: s.counters.rx_bytes.load(Ordering::Relaxed),
                tx_bytes: s.counters.tx_bytes.load(Ordering::Relaxed),
                rx_frames: s.counters.rx_frames.load(Ordering::Relaxed),
                tx_frames: s.counters.tx_frames.load(Ordering::Relaxed),
                rx_bps,
                tx_bps,
                uptime_secs: s.started_at.elapsed().as_secs(),
                is_running: running,
                last_error: s.last_error.lock().unwrap().clone(),
            });
        }

        for id in dead {
            if let Some(mut s) = guard.remove(&id) {
                s.stop();
            }
        }

        out
    }
}
