//! Universal device provider abstraction for macOS Apple Silicon (`arm64`).
//!
//! Supports both:
//! - **Android** (USB RNDIS + optional ADB telemetry with strict 3s timeouts)
//! - **iPhone / iPad** (Apple USB vendor `0x05AC` + native macOS `iPhone USB` network interface)
//!
//! Every provider enforces a hard timeout so startup and polling NEVER block the UI.

use crate::{discover_devices_with_timeout, UsbDeviceSummary};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use thiserror::Error;

pub const DEFAULT_PROVIDER_TIMEOUT: Duration = Duration::from_secs(3);

/// Universal smartphone ecosystem classification.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceType {
    Android,
    #[serde(rename = "iphone")]
    IPhone,
    Unknown,
}

/// Normalized device record across Android and iPhone providers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DetectedDevice {
    pub id: String,
    pub device_type: DeviceType,
    pub display_name: String,
    pub transport: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub serial_number: Option<String>,
    pub network_interface: Option<String>,
    pub ip_address: Option<String>,
    pub is_tethering_ready: bool,
    pub is_connected: bool,
    pub battery_level: Option<u8>,
    pub is_charging: bool,
    pub temperature_celsius: Option<f32>,
    pub adb_serial: Option<String>,
    pub legacy_usb: Option<UsbDeviceSummary>,
}

#[derive(Debug, Error, Clone, Serialize, Deserialize)]
pub enum ProviderError {
    #[error("Provider '{provider}' timed out after {timeout_ms} ms")]
    Timeout { provider: String, timeout_ms: u64 },
    #[error("Provider '{provider}' failed: {message}")]
    Failed { provider: String, message: String },
}

/// Abstraction implemented by each ecosystem detector.
pub trait DeviceProvider: Send + Sync {
    fn provider_name(&self) -> &'static str;
    fn probe(&self, timeout: Duration) -> Result<Vec<DetectedDevice>, ProviderError>;
}

/// Android USB (RNDIS + ADB) provider.
pub struct AndroidProvider;

impl DeviceProvider for AndroidProvider {
    fn provider_name(&self) -> &'static str {
        "android-usb-rndis"
    }

    fn probe(&self, timeout: Duration) -> Result<Vec<DetectedDevice>, ProviderError> {
        let usb_devices = discover_devices_with_timeout(true, timeout).map_err(|e| {
            let msg = e.to_string();
            if msg.to_ascii_lowercase().contains("timed out") {
                ProviderError::Timeout {
                    provider: self.provider_name().to_string(),
                    timeout_ms: timeout.as_millis() as u64,
                }
            } else {
                ProviderError::Failed {
                    provider: self.provider_name().to_string(),
                    message: msg,
                }
            }
        })?;

        let mut out = Vec::new();
        for dev in usb_devices {
            // Skip Apple devices if somehow returned
            if dev.vendor_id == 0x05AC {
                continue;
            }
            let display_name = dev.display_name();
            let transport = if dev.is_rndis_ready {
                "USB RNDIS".to_string()
            } else if dev.adb.is_some() {
                "USB ADB".to_string()
            } else {
                "USB".to_string()
            };
            let is_android = dev.adb.is_some() || dev.is_rndis_ready;
            out.push(DetectedDevice {
                id: dev.stable_id.clone(),
                device_type: if is_android {
                    DeviceType::Android
                } else {
                    DeviceType::Unknown
                },
                display_name,
                transport,
                vendor_id: Some(dev.vendor_id),
                product_id: Some(dev.product_id),
                serial_number: dev.serial_number.clone(),
                network_interface: None,
                ip_address: None,
                is_tethering_ready: dev.is_rndis_ready,
                is_connected: false,
                battery_level: dev.adb.as_ref().and_then(|a| a.battery_level),
                is_charging: dev.adb.as_ref().map(|a| a.is_charging).unwrap_or(false),
                temperature_celsius: dev.adb.as_ref().and_then(|a| a.temperature_celsius),
                adb_serial: dev.adb.as_ref().map(|a| a.serial.clone()),
                legacy_usb: Some(dev),
            });
        }
        Ok(out)
    }
}

/// Apple iPhone / iPad USB Hotspot provider (native macOS interface + IOKit USB check).
pub struct IPhoneProvider;

impl DeviceProvider for IPhoneProvider {
    fn provider_name(&self) -> &'static str {
        "iphone-usb-hotspot"
    }

    fn probe(&self, timeout: Duration) -> Result<Vec<DetectedDevice>, ProviderError> {
        let deadline = Instant::now() + timeout;
        let remaining = || deadline.saturating_duration_since(Instant::now());

        // 1. Inspect Apple USB devices via nusb on a bounded thread
        let usb_ios = probe_apple_ios_usb(remaining().min(Duration::from_secs(2)))
            .unwrap_or_default();

        // 2. Inspect macOS Hardware Ports for native `iPhone USB` / `iPad USB` interface
        let mut iface_map = HashMap::new();
        if remaining() > Duration::from_millis(150) {
            if let Ok(raw_ports) = run_command_timeout(
                "/usr/sbin/networksetup",
                &["-listallhardwareports"],
                remaining().min(Duration::from_secs(2)),
            ) {
                iface_map = parse_iphone_hardware_ports(&raw_ports);
            }
        }

        // 3. Check active IPv4 addresses via ifconfig
        let ipv4_map = if !iface_map.is_empty() && remaining() > Duration::from_millis(150) {
            run_command_timeout(
                "/sbin/ifconfig",
                &["-u"],
                remaining().min(Duration::from_secs(2)),
            )
            .map(|raw| parse_ipv4_by_iface(&raw))
            .unwrap_or_default()
        } else {
            HashMap::new()
        };

        let mut out = Vec::new();
        let mut matched_ifaces = Vec::new();

        for dev in usb_ios {
            let matched = iface_map.iter().next().map(|(iface, label)| (iface.clone(), label.clone()));
            let (iface, ip) = if let Some((ifname, _)) = matched {
                matched_ifaces.push(ifname.clone());
                let ip = ipv4_map.get(&ifname).cloned();
                (Some(ifname), ip)
            } else {
                (None, None)
            };
            let is_connected = ip.is_some();
            out.push(DetectedDevice {
                id: dev.id,
                device_type: DeviceType::IPhone,
                display_name: dev.name,
                transport: "USB iPhone Hotspot".to_string(),
                vendor_id: Some(dev.vendor_id),
                product_id: Some(dev.product_id),
                serial_number: dev.serial,
                network_interface: iface,
                ip_address: ip,
                is_tethering_ready: true,
                is_connected,
                battery_level: None,
                is_charging: false,
                temperature_celsius: None,
                adb_serial: None,
                legacy_usb: None,
            });
        }

        // Also surface any active `iPhone USB` interface even if USB string descriptor was hidden
        for (ifname, label) in iface_map {
            if matched_ifaces.contains(&ifname) {
                continue;
            }
            let ip = ipv4_map.get(&ifname).cloned();
            if ip.is_none() && out.is_empty() {
                // Only report standby iPhone interface if UP with an IP, otherwise macOS keeps stale service entries
                continue;
            }
            out.push(DetectedDevice {
                id: format!("iphone-net-{ifname}"),
                device_type: DeviceType::IPhone,
                display_name: label,
                transport: "System Hotspot".to_string(),
                vendor_id: Some(0x05AC),
                product_id: None,
                serial_number: None,
                network_interface: Some(ifname),
                ip_address: ip.clone(),
                is_tethering_ready: true,
                is_connected: ip.is_some(),
                battery_level: None,
                is_charging: false,
                temperature_celsius: None,
                adb_serial: None,
                legacy_usb: None,
            });
        }

        Ok(out)
    }
}

/// Runs all registered providers concurrently with bounded per-provider timeouts.
pub fn discover_all_devices(timeout: Duration) -> (Vec<DetectedDevice>, Vec<String>) {
    let providers: Vec<Box<dyn DeviceProvider>> =
        vec![Box::new(AndroidProvider), Box::new(IPhoneProvider)];

    let mut handles = Vec::new();
    for provider in providers {
        let name = provider.provider_name();
        let h = thread::Builder::new()
            .name(format!("probe-{name}"))
            .spawn(move || (name, provider.probe(timeout)));
        if let Ok(handle) = h {
            handles.push(handle);
        }
    }

    let mut devices = Vec::new();
    let mut warnings = Vec::new();
    for h in handles {
        match h.join() {
            Ok((_, Ok(list))) => devices.extend(list),
            Ok((name, Err(err))) => warnings.push(format!("{name}: {err}")),
            Err(_) => warnings.push("provider worker thread panicked".to_string()),
        }
    }
    (devices, warnings)
}

struct AppleUsbHint {
    id: String,
    name: String,
    vendor_id: u16,
    product_id: u16,
    serial: Option<String>,
}

fn is_apple_ios_product(vendor_id: u16, product_id: u16, product: Option<&str>) -> bool {
    if vendor_id != 0x05AC {
        return false;
    }
    if let Some(p) = product {
        let lower = p.to_ascii_lowercase();
        if lower.contains("iphone") || lower.contains("ipad") {
            return true;
        }
    }
    // Standard Apple mobile device USB PIDs (normal, tethering, recovery/mux)
    matches!(product_id, 0x1290..=0x12AF)
}

fn probe_apple_ios_usb(timeout: Duration) -> Result<Vec<AppleUsbHint>, ProviderError> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("nusb-ios-scan".to_string())
        .spawn(move || {
            use nusb::MaybeFuture;
            let res = nusb::list_devices().wait().map(|iter| {
                let mut found = Vec::new();
                for info in iter {
                    let vid = info.vendor_id();
                    let pid = info.product_id();
                    let prod = info.product_string().map(|s| s.to_string());
                    if is_apple_ios_product(vid, pid, prod.as_deref()) {
                        let serial = info.serial_number().map(|s| s.to_string());
                        let id = match &serial {
                            Some(sn) => format!("{vid:04x}:{pid:04x}-{sn}"),
                            None => format!("{vid:04x}:{pid:04x}-bus{}", info.bus_id()),
                        };
                        found.push(AppleUsbHint {
                            id,
                            name: prod.unwrap_or_else(|| "iPhone".to_string()),
                            vendor_id: vid,
                            product_id: pid,
                            serial,
                        });
                    }
                }
                found
            });
            let _ = tx.send(res);
        })
        .map_err(|e| ProviderError::Failed {
            provider: "iphone-usb-hotspot".into(),
            message: e.to_string(),
        })?;

    match rx.recv_timeout(timeout) {
        Ok(Ok(list)) => Ok(list),
        Ok(Err(e)) => Err(ProviderError::Failed {
            provider: "iphone-usb-hotspot".into(),
            message: e.to_string(),
        }),
        Err(_) => Err(ProviderError::Timeout {
            provider: "iphone-usb-hotspot".into(),
            timeout_ms: timeout.as_millis() as u64,
        }),
    }
}

/// Runs an external command with a hard timeout and pipe draining to prevent deadlocks.
pub fn run_command_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} spawn failed: {e}"))?;

    let mut out_thread = child.stdout.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let mut err_thread = child.stderr.take().map(|mut s| {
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
                    return Err(format!("{program} timed out after {} ms", timeout.as_millis()));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} wait failed: {e}"));
            }
        }
    };

    let stdout = out_thread.take().and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err_thread.take().and_then(|h| h.join().ok()).unwrap_or_default();
    if !status.success() {
        return Err(String::from_utf8_lossy(&stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

fn parse_iphone_hardware_ports(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current: Option<String> = None;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(port) = t.strip_prefix("Hardware Port:") {
            current = Some(port.trim().to_string());
        } else if let Some(dev) = t.strip_prefix("Device:") {
            if let Some(label) = current.take() {
                let lower = label.to_ascii_lowercase();
                if lower.contains("iphone") || lower.contains("ipad") {
                    map.insert(dev.trim().to_string(), label);
                }
            }
        }
    }
    map
}

fn parse_ipv4_by_iface(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut cur: Option<String> = None;
    for line in raw.lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') {
            cur = line.split_once(':').map(|(name, _)| name.trim().to_string());
        } else if let Some(ref name) = cur {
            if let Some(rest) = line.trim().strip_prefix("inet ") {
                if let Some(ip) = rest.split_whitespace().next() {
                    if !ip.starts_with("127.") && !ip.starts_with("169.254.") {
                        map.insert(name.clone(), ip.to_string());
                    }
                }
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_ios_detection_matches_iphone_pid_and_name() {
        assert!(is_apple_ios_product(0x05AC, 0x12A8, Some("iPhone")));
        assert!(is_apple_ios_product(0x05AC, 0x12AB, None));
        assert!(!is_apple_ios_product(0x05AC, 0x8007, Some("Keyboard")));
        assert!(!is_apple_ios_product(0x18D1, 0x4EE7, Some("Pixel 9")));
    }

    #[test]
    fn iphone_hardware_port_parser_extracts_device() {
        let sample = "Hardware Port: Wi-Fi\nDevice: en0\n\nHardware Port: iPhone USB\nDevice: en8\n";
        let map = parse_iphone_hardware_ports(sample);
        assert_eq!(map.get("en8").map(String::as_str), Some("iPhone USB"));
        assert!(!map.contains_key("en0"));
    }

    #[test]
    fn ipv4_parser_filters_loopback_and_link_local() {
        let sample = "lo0: flags=8049\n\tinet 127.0.0.1 netmask 0xff000000\nen8: flags=8863\n\tinet 172.20.10.3 netmask 0xfffffff0\nen9: flags=8863\n\tinet 169.254.1.2 netmask 0xffff0000\n";
        let map = parse_ipv4_by_iface(sample);
        assert_eq!(map.get("en8").map(String::as_str), Some("172.20.10.3"));
        assert!(!map.contains_key("lo0"));
        assert!(!map.contains_key("en9"));
    }
}
