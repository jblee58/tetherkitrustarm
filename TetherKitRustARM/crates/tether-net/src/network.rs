//! Darwin IPv4 DHCP configuration (`ipconfig`), scoped/default route setup,
//! and kernel IPv4 address readback (`SIOCGIFADDR` / `ipconfig getsummary`).

use crate::{NetError, IFNAMSIZ, SIOCGIFADDR, SIOCGIFNETMASK};
use serde::{Deserialize, Serialize};
use std::ffi::CStr;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct NetworkState {
    pub interface: String,
    pub has_address: bool,
    pub address: String,
    pub netmask: String,
    pub router: String,
    pub dns_servers: Vec<String>,
    pub is_default_route: bool,
}

fn query_ipv4_ioctl(interface: &str, request: libc::c_ulong) -> Option<String> {
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if fd < 0 {
        return None;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
    let bytes = interface.as_bytes();
    let len = bytes.len().min(IFNAMSIZ - 1);
    for i in 0..len {
        ifr.ifr_name[i] = bytes[i] as libc::c_char;
    }
    ifr.ifr_ifru.ifru_addr.sa_family = libc::AF_INET as libc::sa_family_t;
    if unsafe { libc::ioctl(fd.as_raw_fd(), request, &mut ifr) } != 0 {
        return None;
    }
    let addr = unsafe {
        let sa = &*(&ifr.ifr_ifru.ifru_addr as *const libc::sockaddr as *const libc::sockaddr_in);
        Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr))
    };
    Some(addr.to_string())
}

pub fn query_network_state(interface: &str) -> NetworkState {
    let address = query_ipv4_ioctl(interface, SIOCGIFADDR).unwrap_or_default();
    let netmask = query_ipv4_ioctl(interface, SIOCGIFNETMASK).unwrap_or_default();
    let (router, dns_servers) = read_ipconfig_summary(interface);
    let is_default_route = check_is_primary_default_route(interface);

    NetworkState {
        interface: interface.to_string(),
        has_address: !address.is_empty(),
        address,
        netmask,
        router,
        dns_servers,
        is_default_route,
    }
}

/// Applies DHCP on `fethX` (`ipconfig set <iface> DHCP`) and waits up to 10s
/// for a stable lease + installs scoped/global routes.
pub fn apply_dhcp(interface: &str, set_default_route: bool) -> Result<NetworkState, NetError> {
    let out = Command::new("/usr/sbin/ipconfig")
        .args(["set", interface, "DHCP"])
        .output()
        .map_err(|e| NetError::NetworkConfig(format!("failed to invoke ipconfig: {e}")))?;

    if !out.status.success() {
        return Err(NetError::NetworkConfig(format!(
            "ipconfig set {interface} DHCP failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }

    // Wait up to 10s for Android's DHCP server (and skip brief 192.0.0.2 464XLAT transitions).
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last_router = String::new();
    let mut stable_ticks = 0u8;

    while Instant::now() < deadline {
        let state = query_network_state(interface);
        if state.has_address && !state.router.is_empty() {
            if state.router == last_router {
                stable_ticks += 1;
                if stable_ticks >= 4 {
                    break;
                }
            } else {
                last_router = state.router.clone();
                stable_ticks = 1;
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    let state = query_network_state(interface);
    if !state.has_address {
        return Err(NetError::NetworkConfig(format!(
            "Timeout DHCP sur {interface} : vérifiez que le partage de connexion USB est bien activé sur le téléphone."
        )));
    }

    if !state.router.is_empty() {
        // Install scoped default route so per-interface sockets / IP_BOUND_IF always resolve cleanly
        let _ = Command::new("/sbin/route")
            .args(["-n", "delete", "-inet", "-ifscope", interface, "default"])
            .output();
        let _ = Command::new("/sbin/route")
            .args([
                "-n",
                "add",
                "-inet",
                "-ifscope",
                interface,
                "default",
                &state.router,
            ])
            .output();

        if set_default_route {
            let _ = Command::new("/sbin/route")
                .args(["-n", "change", "-inet", "default", &state.router])
                .output();
            let _ = Command::new("/sbin/route")
                .args(["-n", "add", "-inet", "default", &state.router])
                .output();
        }
    }

    Ok(query_network_state(interface))
}

pub fn clear_dhcp(interface: &str) {
    let _ = Command::new("/usr/sbin/ipconfig")
        .args(["set", interface, "NONE"])
        .output();
}

fn read_ipconfig_summary(interface: &str) -> (String, Vec<String>) {
    let mut router = String::new();
    let mut dns = Vec::new();
    if let Ok(out) = Command::new("/usr/sbin/ipconfig")
        .args(["getoption", interface, "router"])
        .output()
    {
        if out.status.success() {
            router = String::from_utf8_lossy(&out.stdout).trim().to_string();
        }
    }
    if let Ok(out) = Command::new("/usr/sbin/ipconfig")
        .args(["getoption", interface, "domain_name_server"])
        .output()
    {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let s = line.trim();
                if !s.is_empty() {
                    dns.push(s.to_string());
                }
            }
        }
    }
    (router, dns)
}

fn check_is_primary_default_route(interface: &str) -> bool {
    if let Ok(out) = Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            return text.lines().any(|l| {
                l.trim_start()
                    .strip_prefix("interface:")
                    .map(|v| v.trim() == interface)
                    .unwrap_or(false)
            });
        }
    }
    false
}

/// Cleans up leftover `feth*` interfaces left by an abruptly killed daemon.
pub fn cleanup_orphan_feths() -> usize {
    let mut cleaned = 0;
    let Ok(out) = Command::new("/sbin/ifconfig").args(["-l"]).output() else {
        return 0;
    };
    let list = String::from_utf8_lossy(&out.stdout);
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if fd < 0 {
        return 0;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };

    for name in list.split_whitespace() {
        if !name.starts_with("feth") {
            continue;
        }
        let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
        let bytes = name.as_bytes();
        let len = bytes.len().min(IFNAMSIZ - 1);
        for i in 0..len {
            ifr.ifr_name[i] = bytes[i] as libc::c_char;
        }
        if unsafe { libc::ioctl(fd.as_raw_fd(), crate::SIOCIFDESTROY, &mut ifr) } == 0 {
            cleaned += 1;
        }
    }
    let _ = CStr::from_bytes_with_nul(b"\0");
    cleaned
}
