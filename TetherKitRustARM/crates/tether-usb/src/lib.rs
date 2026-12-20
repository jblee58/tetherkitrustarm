//! Pure Rust USB RNDIS device discovery (via `nusb` / macOS IOKit) + ADB integration + RNDIS endpoints.

pub mod rndis_usb;

use nusb::MaybeFuture;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use tether_rndis::{is_rndis_control_signature, InterfaceSignature, DATA_SIGNATURE};
use thiserror::Error;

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
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AdbTelemetry {
    pub serial: String,
    pub model: Option<String>,
    pub usb_config: Option<String>,
    pub battery_level: Option<u8>,
    pub is_charging: bool,
    pub temperature_celsius: Option<f32>,
}

/// Discovered USB device candidate (RNDIS or Android ADB-capable).
#[derive(Debug, Clone, Serialize, Deserialize)]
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
pub fn discover_devices(include_adb: bool) -> Result<Vec<UsbDeviceSummary>, UsbError> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|e| UsbError::Enumeration(e.to_string()))?;

    let adb_map = if include_adb {
        probe_adb_devices().unwrap_or_default()
    } else {
        HashMap::new()
    };

    let mut out = Vec::new();
    for info in devices {
        let mut control_iface = None;
        let mut data_iface = None;
        let mut saw_rndis = false;

        for iface in info.interfaces() {
            let sig = InterfaceSignature::new(iface.class(), iface.subclass(), iface.protocol());
            if is_rndis_control_signature(sig) && control_iface.is_none() {
                control_iface = Some(iface.interface_number());
                saw_rndis = true;
            } else if sig == DATA_SIGNATURE && data_iface.is_none() {
                data_iface = Some(iface.interface_number());
            }
        }

        let serial = info.serial_number().map(|s| s.to_string());
        let adb_entry = serial.as_ref().and_then(|sn| adb_map.get(sn).cloned());

        // Keep either active RNDIS devices or ADB-connected Android phones (so UI can offer auto-tether).
        if !saw_rndis && adb_entry.is_none() {
            continue;
        }

        let port_chain = info
            .port_chain()
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(".");

        let stable_id = if let Some(ref sn) = serial {
            format!("{:04x}:{:04x}-{}", info.vendor_id(), info.product_id(), sn)
        } else {
            format!(
                "{:04x}:{:04x}-bus{}-port{}",
                info.vendor_id(),
                info.product_id(),
                info.bus_id(),
                port_chain
            )
        };

        out.push(UsbDeviceSummary {
            stable_id,
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            bus_id: info.bus_id().to_string(),
            device_address: info.device_address(),
            port_chain,
            manufacturer: info.manufacturer_string().map(|s| s.to_string()),
            product: info.product_string().map(|s| s.to_string()),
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
    let adb = find_adb_binary().ok_or(UsbError::AdbNotFound)?;
    let output = Command::new(adb)
        .args(["devices", "-l"])
        .output()
        .map_err(|e| UsbError::AdbFailed(e.to_string()))?;

    if !output.status.success() {
        return Err(UsbError::AdbFailed(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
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

        if let Ok(cfg) = run_adb_shell(adb, serial, "getprop sys.usb.config") {
            let trimmed_cfg = cfg.trim();
            if !trimmed_cfg.is_empty() {
                telemetry.usb_config = Some(trimmed_cfg.to_string());
            }
        }
        if let Ok(bat) = run_adb_shell(adb, serial, "dumpsys battery") {
            parse_dumpsys_battery(&bat, &mut telemetry);
        }

        map.insert(serial.to_string(), telemetry);
    }

    Ok(map)
}

/// Enables RNDIS USB tethering automatically on an ADB-authorized Android phone.
pub fn enable_adb_tethering(serial: &str) -> Result<String, UsbError> {
    let adb = find_adb_binary().ok_or(UsbError::AdbNotFound)?;
    let out = run_adb_shell(adb, serial, "svc usb setFunctions rndis")?;
    Ok(out.trim().to_string())
}

fn run_adb_shell(adb: &str, serial: &str, cmd: &str) -> Result<String, UsbError> {
    let output = Command::new(adb)
        .args(["-s", serial, "shell", cmd])
        .output()
        .map_err(|e| UsbError::AdbFailed(e.to_string()))?;
    if !output.status.success() {
        return Err(UsbError::AdbFailed(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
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
