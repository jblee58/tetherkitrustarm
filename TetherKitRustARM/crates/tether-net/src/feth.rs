//! Darwin `feth` (`if_fake`) virtual interface pair lifecycle in pure Rust.

use crate::{
    is_running_as_root, FethRequest, IfDrv, NetError, IFNAMSIZ, SIOCGIFFLAGS, SIOCIFCREATE,
    SIOCIFDESTROY, SIOCSDRVSPEC, SIOCSIFFLAGS, SIOCSIFLLADDR, SIOCSIFMTU,
};
use std::ffi::CStr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const FETH_CMD_SET_PEER: libc::c_ulong = 1;

struct IoctlSocket(OwnedFd);

impl IoctlSocket {
    fn open() -> Result<Self, NetError> {
        let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
        if fd < 0 {
            return Err(NetError::Ioctl {
                op: "socket(AF_INET)",
                source: std::io::Error::last_os_error(),
            });
        }
        Ok(Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    fn call<T>(&self, request: libc::c_ulong, arg: &mut T, op: &'static str) -> Result<(), NetError> {
        let rc = unsafe { libc::ioctl(self.0.as_raw_fd(), request, arg as *mut T) };
        if rc < 0 {
            return Err(NetError::Ioctl {
                op,
                source: std::io::Error::last_os_error(),
            });
        }
        Ok(())
    }
}

fn make_ifreq(name: &str) -> libc::ifreq {
    let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
    let bytes = name.as_bytes();
    let len = bytes.len().min(IFNAMSIZ - 1);
    for i in 0..len {
        ifr.ifr_name[i] = bytes[i] as libc::c_char;
    }
    ifr
}

fn read_ifr_name(ifr: &libc::ifreq) -> String {
    unsafe { CStr::from_ptr(ifr.ifr_name.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

pub struct FethInterface {
    name: String,
}

impl FethInterface {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn create() -> Result<Self, NetError> {
        let sock = IoctlSocket::open()?;
        let mut ifr = make_ifreq("feth");
        sock.call(SIOCIFCREATE, &mut ifr, "ioctl(SIOCIFCREATE)")?;
        let created = read_ifr_name(&ifr);
        Ok(Self { name: created })
    }

    pub fn peer_with(&self, peer: &FethInterface) -> Result<(), NetError> {
        let sock = IoctlSocket::open()?;
        let mut payload = FethRequest {
            reserved: [0; 4],
            data: [0; 128],
        };
        let pbytes = peer.name().as_bytes();
        let len = pbytes.len().min(IFNAMSIZ - 1);
        payload.data[..len].copy_from_slice(&pbytes[..len]);

        let mut drv = IfDrv {
            ifd_name: [0; IFNAMSIZ],
            ifd_cmd: FETH_CMD_SET_PEER,
            ifd_len: std::mem::size_of::<FethRequest>(),
            ifd_data: (&mut payload as *mut FethRequest).cast::<libc::c_void>(),
        };
        let nbytes = self.name.as_bytes();
        let nlen = nbytes.len().min(IFNAMSIZ - 1);
        drv.ifd_name[..nlen].copy_from_slice(&nbytes[..nlen]);

        sock.call(SIOCSDRVSPEC, &mut drv, "ioctl(SIOCSDRVSPEC, SET_PEER)")
    }

    pub fn set_mtu(&self, mtu: u32) -> Result<(), NetError> {
        let sock = IoctlSocket::open()?;
        let mut ifr = make_ifreq(&self.name);
        ifr.ifr_ifru.ifru_mtu = mtu as libc::c_int;
        sock.call(SIOCSIFMTU, &mut ifr, "ioctl(SIOCSIFMTU)")
    }

    pub fn set_mac(&self, mac: [u8; 6]) -> Result<(), NetError> {
        let sock = IoctlSocket::open()?;
        let mut ifr = make_ifreq(&self.name);
        unsafe {
            ifr.ifr_ifru.ifru_addr.sa_len = 6;
            ifr.ifr_ifru.ifru_addr.sa_family = libc::AF_LINK as libc::sa_family_t;
            for i in 0..6 {
                ifr.ifr_ifru.ifru_addr.sa_data[i] = mac[i] as libc::c_char;
            }
        }
        sock.call(SIOCSIFLLADDR, &mut ifr, "ioctl(SIOCSIFLLADDR)")
    }

    pub fn set_up(&self, up: bool) -> Result<(), NetError> {
        let sock = IoctlSocket::open()?;
        let mut ifr = make_ifreq(&self.name);
        sock.call(SIOCGIFFLAGS, &mut ifr, "ioctl(SIOCGIFFLAGS)")?;
        unsafe {
            let mut flags = ifr.ifr_ifru.ifru_flags as u16;
            if up {
                flags |= libc::IFF_UP as u16;
            } else {
                flags &= !(libc::IFF_UP as u16);
            }
            ifr.ifr_ifru.ifru_flags = flags as libc::c_short;
        }
        sock.call(SIOCSIFFLAGS, &mut ifr, "ioctl(SIOCSIFFLAGS)")
    }
}

impl Drop for FethInterface {
    fn drop(&mut self) {
        if self.name.is_empty() {
            return;
        }
        if let Ok(sock) = IoctlSocket::open() {
            let mut ifr = make_ifreq(&self.name);
            let _ = sock.call(SIOCIFDESTROY, &mut ifr, "ioctl(SIOCIFDESTROY)");
        }
        self.name.clear();
    }
}

pub struct FethPair {
    pub system_side: FethInterface,
    pub driver_side: FethInterface,
}

impl FethPair {
    /// Creates `fethX` (system NIC) <-> `fethY` (BPF link side), binds peer,
    /// sets MTU + phone MAC on system side, and brings both UP.
    pub fn create(mtu: u32, device_mac: Option<[u8; 6]>) -> Result<Self, NetError> {
        if !is_running_as_root() {
            return Err(NetError::RootRequired);
        }

        let system_side = FethInterface::create()?;
        let driver_side = FethInterface::create()?;
        driver_side.peer_with(&system_side)?;

        system_side.set_mtu(mtu)?;
        driver_side.set_mtu(mtu)?;

        if let Some(mac) = device_mac {
            system_side.set_mac(mac)?;
        }

        driver_side.set_up(true)?;
        system_side.set_up(true)?;

        Ok(Self {
            system_side,
            driver_side,
        })
    }
}
