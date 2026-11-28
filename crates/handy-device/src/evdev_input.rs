//! Direct non-blocking Linux `evdev` reader for R36S (`GO-Super Gamepad`).
//!
//! Reads `/dev/input/event*` directly using raw `libc` ioctls so we get exact
//! kernel key codes (`BTN_SOUTH/EAST/NORTH/WEST`, `BTN_TRIGGER_HAPPY1..5` =
//! Select/Start/L3/R3/FN) and exact `EVIOCGABS` stick bounds (`-1800..+1800`)
//! with zero external crate dependencies.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use handy_core::{Button, RawInput};

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;

// Linux ioctl numbers for EVIOCGNAME(len=128) and EVIOCGABS(axis)
const fn ior(ty: u32, nr: u32, size: u32) -> libc::c_ulong {
    ((2u32 << 30) | (size << 16) | (ty << 8) | nr) as libc::c_ulong
}
const EVIOCGNAME_128: libc::c_ulong = ior(b'E' as u32, 0x06, 128);
const fn eviocgabs(axis: u32) -> libc::c_ulong {
    ior(b'E' as u32, 0x40 + axis, std::mem::size_of::<InputAbsInfo>() as u32)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputAbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    typ: u16,
    code: u16,
    value: i32,
}

#[derive(Clone, Copy)]
struct AxisCal {
    min: f32,
    max: f32,
}

impl AxisCal {
    fn norm(self, v: i32) -> f32 {
        let span = (self.max - self.min).max(1.0);
        let mid = 0.5 * (self.min + self.max);
        ((v as f32 - mid) / (0.5 * span)).clamp(-1.0, 1.0)
    }
}

pub struct EvdevGamepad {
    file: File,
    pub name: String,
    state: RawInput,
    cal: [AxisCal; 4], // X, Y, RX, RY
}

impl EvdevGamepad {
    /// Scan `/dev/input/event0..15` for the R36S joypad (or any gamepad).
    pub fn open_auto() -> Option<Self> {
        let mut fallback: Option<(File, String)> = None;
        for idx in 0..16 {
            let path = format!("/dev/input/event{idx}");
            let Ok(file) = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
            else {
                continue;
            };
            let name = read_dev_name(file.as_raw_fd()).unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            if lower.contains("go-super") || lower.contains("odroidgo") || lower.contains("r36s") {
                return Some(Self::from_file(file, name));
            }
            if fallback.is_none() && (lower.contains("gamepad") || lower.contains("joystick")) {
                fallback = Some((file, name));
            }
        }
        fallback.map(|(f, n)| Self::from_file(f, n))
    }

    fn from_file(file: File, name: String) -> Self {
        let fd = file.as_raw_fd();
        let axes = [ABS_X, ABS_Y, ABS_RX, ABS_RY];
        let mut cal = [AxisCal {
            min: -1800.0,
            max: 1800.0,
        }; 4];
        for (i, &ax) in axes.iter().enumerate() {
            let mut info = InputAbsInfo::default();
            let rc = unsafe { libc::ioctl(fd, eviocgabs(ax as u32), &mut info) };
            if rc >= 0 && info.maximum > info.minimum {
                cal[i] = AxisCal {
                    min: info.minimum as f32,
                    max: info.maximum as f32,
                };
            }
        }
        Self {
            file,
            name,
            state: RawInput::default(),
            cal,
        }
    }

    /// Drain all pending kernel input events and return the current `RawInput`.
    pub fn poll(&mut self) -> RawInput {
        let ev_size = std::mem::size_of::<InputEvent>();
        let mut buf = [0u8; 64 * 24];
        loop {
            match self.file.read(&mut buf) {
                Ok(n) if n >= ev_size => {
                    let count = n / ev_size;
                    for i in 0..count {
                        let ev: InputEvent = unsafe {
                            std::ptr::read_unaligned(
                                buf.as_ptr().add(i * ev_size) as *const InputEvent
                            )
                        };
                        match ev.typ {
                            EV_KEY => {
                                if let Some(btn) = Button::from_evdev_code(ev.code) {
                                    self.state.buttons.set(btn, ev.value != 0);
                                }
                            }
                            EV_ABS => match ev.code {
                                ABS_X => self.state.left_x = self.cal[0].norm(ev.value),
                                ABS_Y => self.state.left_y = self.cal[1].norm(ev.value),
                                ABS_RX => self.state.right_x = self.cal[2].norm(ev.value),
                                ABS_RY => self.state.right_y = self.cal[3].norm(ev.value),
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                }
                _ => break,
            }
        }
        self.state
    }
}

fn read_dev_name(fd: libc::c_int) -> Option<String> {
    let mut buf = [0u8; 128];
    let rc = unsafe { libc::ioctl(fd, EVIOCGNAME_128, buf.as_mut_ptr()) };
    if rc < 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}
