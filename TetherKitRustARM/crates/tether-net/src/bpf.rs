//! Darwin `/dev/bpf*` link reader/writer in pure Rust.

use crate::{NetError, IFNAMSIZ};
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};

const BIOCSBLEN: libc::c_ulong = 0xC004_4266;
const BIOCSHDRCMPLT: libc::c_ulong = 0x8004_4275;
const BIOCSETIF: libc::c_ulong = 0x8020_426C;
const BIOCGDLT: libc::c_ulong = 0x4004_426A;
const BIOCIMMEDIATE: libc::c_ulong = 0x8004_4270;
const BIOCSSEESENT: libc::c_ulong = 0x8004_4277;
const BIOCSRTIMEOUT: libc::c_ulong = 0x8010_426D;
const DLT_EN10MB: libc::c_uint = 1;
const BPF_HDR_MIN_LEN: usize = 18;
const MIN_ETH_FRAME_LEN: usize = 14;

#[inline]
fn bpf_wordalign(x: usize) -> usize {
    (x + 3) & !3
}

pub struct BpfLink {
    fd: OwnedFd,
    kernel_buf_len: usize,
    max_frame_bytes: usize,
    read_buf: Vec<u8>,
    interrupted: AtomicBool,
}

impl BpfLink {
    pub fn open(interface_name: &str, max_frame_bytes: usize) -> Result<Self, NetError> {
        let mut opened: Option<OwnedFd> = None;
        let mut last_err = None;
        for idx in 0..256 {
            let path = format!("/dev/bpf{idx}");
            let c_path = CString::new(path).unwrap();
            let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
            if fd >= 0 {
                opened = Some(unsafe { OwnedFd::from_raw_fd(fd) });
                break;
            }
            let err = std::io::Error::last_os_error();
            let code = err.raw_os_error().unwrap_or(0);
            last_err = Some(err);
            if code == libc::EBUSY {
                continue;
            }
            if code == libc::ENOENT {
                break;
            }
            if code == libc::EACCES || code == libc::EPERM {
                return Err(NetError::RootRequired);
            }
        }

        let fd = opened.ok_or_else(|| {
            NetError::Bpf(format!(
                "No /dev/bpf* available: {}",
                last_err
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "unknown".into())
            ))
        })?;
        let raw = fd.as_raw_fd();

        // 1. BIOCSBLEN (before BIOCSETIF)
        let mut buf_len: libc::c_uint = 1024 * 1024;
        if unsafe { libc::ioctl(raw, BIOCSBLEN, &mut buf_len) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCSBLEN)",
                source: std::io::Error::last_os_error(),
            });
        }

        // 2. BIOCSHDRCMPLT = 1 (required on feth; otherwise write() fails with ENXIO)
        let mut hdr_cmplt: libc::c_int = 1;
        if unsafe { libc::ioctl(raw, BIOCSHDRCMPLT, &mut hdr_cmplt) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCSHDRCMPLT)",
                source: std::io::Error::last_os_error(),
            });
        }

        // 3. BIOCSETIF -> bind to driver-side feth
        let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
        let bytes = interface_name.as_bytes();
        let len = bytes.len().min(IFNAMSIZ - 1);
        for i in 0..len {
            ifr.ifr_name[i] = bytes[i] as libc::c_char;
        }
        if unsafe { libc::ioctl(raw, BIOCSETIF, &mut ifr) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCSETIF)",
                source: std::io::Error::last_os_error(),
            });
        }

        // 4. BIOCGDLT == DLT_EN10MB
        let mut dlt: libc::c_uint = 0;
        if unsafe { libc::ioctl(raw, BIOCGDLT, &mut dlt) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCGDLT)",
                source: std::io::Error::last_os_error(),
            });
        }
        if dlt != DLT_EN10MB {
            return Err(NetError::Bpf(format!("Expected DLT_EN10MB (1), got {dlt}")));
        }

        // 5. BIOCIMMEDIATE = 1
        let mut imm: libc::c_uint = 1;
        if unsafe { libc::ioctl(raw, BIOCIMMEDIATE, &mut imm) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCIMMEDIATE)",
                source: std::io::Error::last_os_error(),
            });
        }

        // 6. BIOCSSEESENT = 0 (never loop back frames we inject into feth)
        let mut see_sent: libc::c_uint = 0;
        if unsafe { libc::ioctl(raw, BIOCSSEESENT, &mut see_sent) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCSSEESENT)",
                source: std::io::Error::last_os_error(),
            });
        }

        // 7. BIOCSRTIMEOUT = 150 ms so stop requests are noticed promptly
        let mut tv = libc::timeval {
            tv_sec: 0,
            tv_usec: 150_000,
        };
        if unsafe { libc::ioctl(raw, BIOCSRTIMEOUT, &mut tv) } < 0 {
            return Err(NetError::Ioctl {
                op: "ioctl(BIOCSRTIMEOUT)",
                source: std::io::Error::last_os_error(),
            });
        }

        let klen = buf_len as usize;
        Ok(Self {
            fd,
            kernel_buf_len: klen,
            max_frame_bytes,
            read_buf: vec![0u8; klen],
            interrupted: AtomicBool::new(false),
        })
    }

    pub fn interrupt(&self) {
        self.interrupted.store(true, Ordering::Release);
    }

    /// Reads captured Ethernet frames transmitted by macOS out through `feth`.
    pub fn read_frames(&mut self) -> Result<Vec<Vec<u8>>, NetError> {
        if self.interrupted.load(Ordering::Acquire) {
            return Ok(Vec::new());
        }
        let n = unsafe {
            libc::read(
                self.fd.as_raw_fd(),
                self.read_buf.as_mut_ptr().cast::<libc::c_void>(),
                self.kernel_buf_len,
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            let code = err.raw_os_error().unwrap_or(0);
            if code == libc::EINTR || code == libc::EAGAIN {
                return Ok(Vec::new());
            }
            return Err(NetError::Bpf(format!("BPF read failed: {err}")));
        }
        let total = n as usize;
        if total == 0 {
            return Ok(Vec::new());
        }

        let mut frames = Vec::new();
        let mut offset = 0usize;
        while offset + BPF_HDR_MIN_LEN <= total {
            let rec = &self.read_buf[offset..total];
            // struct bpf_hdr: bh_tstamp(8), bh_caplen(4 @ 8), bh_datalen(4 @ 12), bh_hdrlen(2 @ 16)
            let cap_len = u32::from_le_bytes(rec[8..12].try_into().unwrap()) as usize;
            let orig_len = u32::from_le_bytes(rec[12..16].try_into().unwrap()) as usize;
            let hdr_len = u16::from_le_bytes(rec[16..18].try_into().unwrap()) as usize;
            if hdr_len < BPF_HDR_MIN_LEN {
                break;
            }
            let rec_bytes = hdr_len + cap_len;
            if offset + rec_bytes > total {
                break;
            }
            if cap_len == orig_len && cap_len >= MIN_ETH_FRAME_LEN && cap_len <= self.max_frame_bytes
            {
                frames.push(rec[hdr_len..hdr_len + cap_len].to_vec());
            }
            offset += bpf_wordalign(rec_bytes);
        }
        Ok(frames)
    }

    /// Injects a single Ethernet frame received from the phone into macOS via BPF.
    pub fn write_frame(&self, frame: &[u8]) -> Result<usize, NetError> {
        if frame.len() < MIN_ETH_FRAME_LEN || frame.len() > self.max_frame_bytes {
            return Ok(0);
        }
        let written = unsafe {
            libc::write(
                self.fd.as_raw_fd(),
                frame.as_ptr().cast::<libc::c_void>(),
                frame.len(),
            )
        };
        if written < 0 {
            let err = std::io::Error::last_os_error();
            let code = err.raw_os_error().unwrap_or(0);
            if code == libc::EINTR || code == libc::EAGAIN || code == libc::ENOBUFS {
                return Ok(0);
            }
            return Err(NetError::Bpf(format!("BPF write failed: {err}")));
        }
        Ok(written as usize)
    }
}
