//! Pure Rust USB RNDIS device discovery (via `nusb` / macOS IOKit) + ADB integration + RNDIS endpoints.

pub mod provider;
pub mod rndis_usb;

use nusb::MaybeFuture;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tether_rndis::{is_rndis_control_signature, InterfaceSignature, DATA_SIGNATURE};
use thiserror::Error;

pub const DEFAULT_USB_TIMEOUT: Duration = Duration::from_secs(3);
pub const DEFAULT_ADB_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Error)]
pub enum UsbError {
    #[error("USB enumeration failed: {0}")]
    Enumeration(String),
    #[error("ADB binary not found")]
    AdbNotFound,
    #[error("ADB command failed: {0}")]
    AdbFailed(String),
}

/// Battery & thermal snapshot read over ADB.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AdbTelemetry {
    pub serial: String,
    pub model: Option<String>,
    pub usb_config: Option<String>,
    pub battery_level: Option<u8>,
    pub is_charging: bool,
    pub temperature_celsius: Option<f32>,
}

/// Discovered USB device candidate (RNDIS or Android ADB-capable).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsbDeviceSummary {
    pub stable_id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub bus_id: String,
    pub device_address: u8,
    pub port_chain: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
    pub is_rndis_ready: bool,
    pub control_interface: Option<u8>,
    pub data_interface: Option<u8>,
    pub adb: Option<AdbTelemetry>,
}

impl UsbDeviceSummary {
    pub fn display_name(&self) -> String {
        if let Some(ref adb) = self.adb {
            if let Some(ref model) = adb.model {
                if let Some(ref mfg) = self.manufacturer {
                    if !model.to_lowercase().contains(&mfg.to_lowercase()) {
                        return format!("{mfg} {model}");
                    }
                }
                return model.clone();
            }
        }
        match (&self.manufacturer, &self.product) {
            (Some(m), Some(p)) if !m.is_empty() && !p.is_empty() => {
                if p.to_lowercase().contains(&m.to_lowercase()) {
                    p.clone()
                } else {
                    format!("{m} {p}")
                }
            }
            (_, Some(p)) if !p.is_empty() => p.clone(),
            (Some(m), _) if !m.is_empty() => m.clone(),
            _ => format!("USB {:04x}:{:04x}", self.vendor_id, self.product_id),
        }
    }
}

/// Enumerates all USB devices via `nusb` (IOKit) and enriches Android phones with ADB telemetry.
/// Enforces a hard timeout so startup never stalls.
pub fn discover_devices(include_adb: bool) -> Result<Vec<UsbDeviceSummary>, UsbError> {
    discover_devices_with_timeout(include_adb, DEFAULT_USB_TIMEOUT)
}

/// Same as `discover_devices`, bounded by an explicit `timeout`.
pub fn discover_devices_with_timeout(
    include_adb: bool,
    timeout: Duration,
) -> Result<Vec<UsbDeviceSummary>, UsbError> {
    let deadline = Instant::now() + timeout;
    let remaining = || deadline.saturating_duration_since(Instant::now());

    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("nusb-list-devices".to_string())
        .spawn(move || {
            let res = nusb::list_devices()
                .wait()
                .map(|iter| {
                    iter.map(|info| {
                        let mut control_iface = None;
                        let mut data_iface = None;
                        let mut saw_rndis = false;
                        for iface in info.interfaces() {
                            let sig = InterfaceSignature::new(
                                iface.class(),
                                iface.subclass(),
                                iface.protocol(),
                            );
                            if is_rndis_control_signature(sig) && control_iface.is_none() {
                                control_iface = Some(iface.interface_number());
                                saw_rndis = true;
                            } else if sig == DATA_SIGNATURE && data_iface.is_none() {
                                data_iface = Some(iface.interface_number());
                            }
                        }
                        let port_chain = info
                            .port_chain()
                            .iter()
                            .map(|p| p.to_string())
                            .collect::<Vec<_>>()
                            .join(".");
                        (
                            info.vendor_id(),
                            info.product_id(),
                            info.bus_id().to_string(),
                            info.device_address(),
                            port_chain,
                            info.manufacturer_string().map(|s| s.to_string()),
                            info.product_string().map(|s| s.to_string()),
                            info.serial_number().map(|s| s.to_string()),
                            saw_rndis,
                            control_iface,
                            data_iface,
                        )
                    })
                    .collect::<Vec<_>>()
                })
                .map_err(|e| UsbError::Enumeration(e.to_string()));
            let _ = tx.send(res);
        })
        .map_err(|e| UsbError::Enumeration(e.to_string()))?;

    let raw_devices = rx
        .recv_timeout(remaining().max(Duration::from_millis(250)))
        .map_err(|_| {
            UsbError::Enumeration(format!(
                "USB enumeration timed out after {} ms",
                timeout.as_millis()
            ))
        })??;

    let adb_budget = remaining().min(DEFAULT_ADB_TIMEOUT);
    let adb_map = if include_adb && adb_budget > Duration::from_millis(200) {
        probe_adb_devices_with_timeout(adb_budget).unwrap_or_default()
    } else {
        HashMap::new()
    };

    let mut out = Vec::new();
    for (
        vendor_id,
        product_id,
        bus_id,
        device_address,
        port_chain,
        manufacturer,
        product,
        serial,
        saw_rndis,
        control_iface,
        data_iface,
    ) in raw_devices
    {
        let adb_entry = serial.as_ref().and_then(|sn| adb_map.get(sn).cloned());

        // Keep either active RNDIS devices or ADB-connected Android phones (so UI can offer auto-tether).
        if !saw_rndis && adb_entry.is_none() {
            continue;
        }

        let stable_id = if let Some(ref sn) = serial {
            format!("{vendor_id:04x}:{product_id:04x}-{sn}")
        } else {
            format!("{vendor_id:04x}:{product_id:04x}-bus{bus_id}-port{port_chain}")
        };

        out.push(UsbDeviceSummary {
            stable_id,
            vendor_id,
            product_id,
            bus_id,
            device_address,
            port_chain,
            manufacturer,
            product,
            serial_number: serial,
            is_rndis_ready: saw_rndis && data_iface.is_some(),
            control_interface: control_iface,
            data_interface: data_iface,
            adb: adb_entry,
        });
    }

    Ok(out)
}

/// Locates `adb` binary on Apple Silicon macOS (Homebrew or PATH).
pub fn find_adb_binary() -> Option<&'static str> {
    for candidate in [
        "/opt/homebrew/bin/adb",
        "/usr/local/bin/adb",
        "/usr/bin/adb",
    ] {
        if Path::new(candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Queries connected Android devices via `adb devices -l` and gathers battery/tethering info.
pub fn probe_adb_devices() -> Result<HashMap<String, AdbTelemetry>, UsbError> {
    probe_adb_devices_with_timeout(DEFAULT_ADB_TIMEOUT)
}

pub fn probe_adb_devices_with_timeout(
    timeout: Duration,
) -> Result<HashMap<String, AdbTelemetry>, UsbError> {
    let deadline = Instant::now() + timeout;
    let remaining = || deadline.saturating_duration_since(Instant::now());

    let adb = find_adb_binary().ok_or(UsbError::AdbNotFound)?;
    let stdout = provider::run_command_timeout(adb, &["devices", "-l"], remaining().max(Duration::from_millis(200)))
        .map_err(UsbError::AdbFailed)?;

    let mut map = HashMap::new();
    for line in stdout.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        if state != "device" {
            continue;
        }
        let mut model = None;
        for token in parts {
            if let Some(val) = token.strip_prefix("model:") {
                model = Some(val.replace('_', " "));
            }
        }

        let mut telemetry = AdbTelemetry {
            serial: serial.to_string(),
            model,
            ..Default::default()
        };

        if remaining() > Duration::from_millis(150) {
            if let Ok(cfg) = run_adb_shell(adb, serial, "getprop sys.usb.config", remaining()) {
                let trimmed_cfg = cfg.trim();
                if !trimmed_cfg.is_empty() {
                    telemetry.usb_config = Some(trimmed_cfg.to_string());
                }
            }
        }
        if remaining() > Duration::from_millis(150) {
            if let Ok(bat) = run_adb_shell(adb, serial, "dumpsys battery", remaining()) {
                parse_dumpsys_battery(&bat, &mut telemetry);
            }
        }

        map.insert(serial.to_string(), telemetry);
    }

    Ok(map)
}

/// Enables RNDIS USB tethering automatically on an ADB-authorized Android phone.
pub fn enable_adb_tethering(serial: &str) -> Result<String, UsbError> {
    let adb = find_adb_binary().ok_or(UsbError::AdbNotFound)?;
    let out = run_adb_shell(adb, serial, "svc usb setFunctions rndis", Duration::from_secs(4))?;
    Ok(out.trim().to_string())
}

fn run_adb_shell(adb: &str, serial: &str, cmd: &str, timeout: Duration) -> Result<String, UsbError> {
    provider::run_command_timeout(
        adb,
        &["-s", serial, "shell", cmd],
        timeout.max(Duration::from_millis(200)),
    )
    .map_err(UsbError::AdbFailed)
}

fn parse_dumpsys_battery(raw: &str, out: &mut AdbTelemetry) {
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("level:") {
            if let Ok(pct) = val.trim().parse::<u8>() {
                out.battery_level = Some(pct);
            }
        } else if let Some(val) = trimmed.strip_prefix("status:") {
            // Android BatteryManager: 2 = CHARGING, 5 = FULL
            if let Ok(st) = val.trim().parse::<u8>() {
                out.is_charging = st == 2 || st == 5;
            }
        } else if let Some(val) = trimmed.strip_prefix("temperature:") {
            if let Ok(tenths) = val.trim().parse::<i32>() {
                out.temperature_celsius = Some((tenths as f32) / 10.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_parser_extracts_fields() {
        let sample = "  status: 2\n  level: 59\n  temperature: 232\n";
        let mut t = AdbTelemetry::default();
        parse_dumpsys_battery(sample, &mut t);
        assert_eq!(t.battery_level, Some(59));
        assert!(t.is_charging);
        assert_eq!(t.temperature_celsius, Some(23.2));
    }
}
