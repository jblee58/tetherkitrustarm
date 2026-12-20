//! TetherKitRustARM Core engine + C ABI exported to Swift (`CTetherCore`).

pub mod session;

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use tether_net::{inspect_environment, DarwinEnvStatus};
use tether_usb::{discover_devices, enable_adb_tethering, UsbDeviceSummary};

pub const CORE_VERSION: &str = "2.0.0-rust-arm64";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreSnapshot {
    pub version: String,
    pub arch: String,
    pub environment: DarwinEnvStatus,
    pub devices: Vec<UsbDeviceSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
}

pub fn build_snapshot() -> Result<CoreSnapshot, String> {
    let environment = inspect_environment();
    let devices = discover_devices(true).map_err(|e| e.to_string())?;
    Ok(CoreSnapshot {
        version: CORE_VERSION.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        environment,
        devices,
    })
}

fn to_owned_c_json<T: Serialize>(value: &T) -> *mut c_char {
    let json = serde_json::to_string(value)
        .unwrap_or_else(|e| format!("{{\"error\":\"serialization failed: {e}\"}}"));
    CString::new(json)
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_version() -> *const c_char {
    c"2.0.0-rust-arm64".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_check_environment_json() -> *mut c_char {
    to_owned_c_json(&inspect_environment())
}

#[unsafe(no_mangle)]
pub extern "C" fn tether_core_discover_devices_json() -> *mut c_char {
    match discover_devices(true) {
        Ok(list) => to_owned_c_json(&list),
        Err(err) => to_owned_c_json(&ActionResult {
            ok: false,
            message: err.to_string(),
        }),
    }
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
        Ok(msg) => to_owned_c_json(&ActionResult { ok: true, message: msg }),
        Err(err) => to_owned_c_json(&ActionResult {
            ok: false,
            message: err.to_string(),
        }),
    }
}

/// Frees a C string allocated by `tether_core_*_json`.
///
/// # Safety
/// `ptr` must have been returned by a `tether_core_*` function and freed at most once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tether_core_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}
