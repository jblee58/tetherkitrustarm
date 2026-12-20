//! Pure Rust Darwin (macOS 26+ Apple Silicon) virtual `feth` (`if_fake`),
//! `/dev/bpf*`, DHCP (`ipconfig` + `route`), and environment diagnostics.

pub mod bpf;
pub mod feth;
pub mod network;

use serde::{Deserialize, Serialize};
use std::ffi::CString;
use std::mem::{offset_of, size_of};
use thiserror::Error;

pub const IFNAMSIZ: usize = 16;

/// Measured Darwin `SIOCSDRVSPEC` = `_IOW('i', 123, struct ifdrv)` (40 bytes on LP64 arm64).
pub const SIOCSDRVSPEC: libc::c_ulong = 0x8028_697B;
/// Measured Darwin `SIOCGDRVSPEC` = `_IOWR('i', 123, struct ifdrv)` (40 bytes on LP64 arm64).
pub const SIOCGDRVSPEC: libc::c_ulong = 0xC028_697B;

pub const SIOCIFCREATE: libc::c_ulong = 0xC020_6978;
pub const SIOCIFDESTROY: libc::c_ulong = 0x8020_6979;
pub const SIOCSIFMTU: libc::c_ulong = 0x8020_6934;
pub const SIOCSIFLLADDR: libc::c_ulong = 0x8020_693C;
pub const SIOCGIFFLAGS: libc::c_ulong = 0xC020_6911;
pub const SIOCSIFFLAGS: libc::c_ulong = 0x8020_6910;
pub const SIOCGIFADDR: libc::c_ulong = 0xC020_6921;
pub const SIOCGIFNETMASK: libc::c_ulong = 0xC020_6925;

/// Darwin `struct ifdrv` layout for `feth` private ioctls.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct IfDrv {
    pub ifd_name: [u8; IFNAMSIZ],
    pub ifd_cmd: libc::c_ulong,
    pub ifd_len: usize,
    pub ifd_data: *mut libc::c_void,
}

/// Darwin `struct if_fake_request` layout (160 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FethRequest {
    pub reserved: [u64; 4],
    pub data: [u8; 128],
}

// Compile-time ABI verification matching Apple XNU xnu/bsd/net/if.h & if_fake_var.h.
const _: () = {
    assert!(size_of::<IfDrv>() == 40);
    assert!(offset_of!(IfDrv, ifd_cmd) == 16);
    assert!(offset_of!(IfDrv, ifd_len) == 24);
    assert!(offset_of!(IfDrv, ifd_data) == 32);
    assert!(size_of::<FethRequest>() == 160);
    assert!(offset_of!(FethRequest, data) == 32);
};

#[derive(Debug, Error)]
pub enum NetError {
    #[error("failed to read sysctl {name}: {source}")]
    SysctlFailed {
        name: String,
        #[source]
        source: std::io::Error,
    },
    #[error("root privileges required for feth/BPF operations")]
    RootRequired,
    #[error("ioctl {op} failed: {source}")]
    Ioctl {
        op: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("BPF error: {0}")]
    Bpf(String),
    #[error("network configuration error: {0}")]
    NetworkConfig(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinEnvStatus {
    pub is_root: bool,
    pub feth_max_mtu: Option<i32>,
    pub feth_bsd_mode: Option<i32>,
    pub bpf_max_devices: Option<i32>,
    pub sysctl_issues: Vec<String>,
}

pub fn is_running_as_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn read_i32_sysctl(name: &str) -> Result<i32, NetError> {
    let c_name = CString::new(name).map_err(|_| NetError::SysctlFailed {
        name: name.to_string(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "interior NUL"),
    })?;
    let mut value: i32 = 0;
    let mut size = size_of::<i32>();
    let rc = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            &mut value as *mut i32 as *mut libc::c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Err(NetError::SysctlFailed {
            name: name.to_string(),
            source: std::io::Error::last_os_error(),
        });
    }
    Ok(value)
}

/// Checks Darwin kernel prerequisites (`feth` sysctls, BPF limits, UID).
pub fn inspect_environment() -> DarwinEnvStatus {
    let feth_max_mtu = read_i32_sysctl("net.link.fake.max_mtu").ok();
    let feth_bsd_mode = read_i32_sysctl("net.link.fake.bsd_mode").ok();
    let bpf_max_devices = read_i32_sysctl("debug.bpf_maxdevices").ok();

    let mut sysctl_issues = Vec::new();
    if let Some(bsd_mode) = feth_bsd_mode {
        if bsd_mode != 1 {
            sysctl_issues.push(format!(
                "net.link.fake.bsd_mode = {bsd_mode} (expected: 1 — run: sudo sysctl -w net.link.fake.bsd_mode=1)"
            ));
        }
    }

    DarwinEnvStatus {
        is_root: is_running_as_root(),
        feth_max_mtu,
        feth_bsd_mode,
        bpf_max_devices,
        sysctl_issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwin_abi_sizes_match_xnu() {
        assert_eq!(size_of::<IfDrv>(), 40);
        assert_eq!(size_of::<FethRequest>(), 160);
    }

    #[test]
    fn sysctl_environment_probe_succeeds() {
        let env = inspect_environment();
        assert!(env.feth_max_mtu.unwrap_or(0) >= 1500);
    }
}
