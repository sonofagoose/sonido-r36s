//! Direct ALSA control ioctl reader for Black's RK817 `Playback Path` (`HP` vs `SPK`).
//!
//! Ported from `gameguy/game/src/plat/jack.zig`: on these R36S clones the kernel
//! headphone switch reads backwards, but `Playback Path` on `/dev/snd/controlC0`
//! accurately flips to `HP` (2) when headphones are plugged in and `SPK` (1) when out.

use std::os::fd::RawFd;

const CTL_ELEM_READ: libc::c_ulong = 0xC4C8_5512;
const IFACE_MIXER: i32 = 2;
const VALUE_SIZE: usize = 1224;
const VALUE_AT: usize = 72;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JackPath {
    Unknown,
    Off,
    Speaker,
    Headphones,
    Both,
}

pub struct JackMonitor {
    fd: RawFd,
}

impl Default for JackMonitor {
    fn default() -> Self {
        Self::open()
    }
}

impl JackMonitor {
    pub fn open() -> Self {
        if !cfg!(target_arch = "aarch64") {
            return Self { fd: -1 };
        }
        let path = b"/dev/snd/controlC0\0";
        let fd = unsafe {
            libc::open(
                path.as_ptr() as *const libc::c_char,
                libc::O_RDONLY | libc::O_NONBLOCK,
            )
        };
        Self { fd }
    }

    /// True if sound is going to Black's small built-in mono speaker.
    pub fn is_speaker(&self) -> bool {
        if !cfg!(target_arch = "aarch64") {
            return false;
        }
        !matches!(self.read_path(), JackPath::Headphones)
    }

    pub fn read_path(&self) -> JackPath {
        if self.fd < 0 {
            return JackPath::Unknown;
        }
        let mut buf = [0u8; VALUE_SIZE];
        buf[4..8].copy_from_slice(&IFACE_MIXER.to_le_bytes());
        let name = b"Playback Path";
        buf[16..16 + name.len()].copy_from_slice(name);
        let rc = unsafe { libc::ioctl(self.fd, CTL_ELEM_READ, buf.as_mut_ptr()) };
        if rc < 0 {
            return JackPath::Unknown;
        }
        let val = u32::from_le_bytes([
            buf[VALUE_AT],
            buf[VALUE_AT + 1],
            buf[VALUE_AT + 2],
            buf[VALUE_AT + 3],
        ]);
        match val {
            0 => JackPath::Off,
            1 => JackPath::Speaker,
            2 => JackPath::Headphones,
            3 => JackPath::Both,
            _ => JackPath::Unknown,
        }
    }
}

impl Drop for JackMonitor {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
            self.fd = -1;
        }
    }
}
