//! Exact R36S-V12 hardware button model + tap / long-press / edge detection.

/// All 17 physical buttons on the R36S-V12 (`GO-Super Gamepad`), named by
/// physical position alongside the printed Nintendo face legend so mappings
/// never drift across SDL / PortMaster configs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Button {
    /// Bottom face button (printed `B`, kernel `BTN_SOUTH` 304).
    SouthB = 0,
    /// Right face button (printed `A`, kernel `BTN_EAST` 305).
    EastA = 1,
    /// Top face button (printed `X`, kernel `BTN_NORTH` 307).
    NorthX = 2,
    /// Left face button (printed `Y`, kernel `BTN_WEST` 308).
    WestY = 3,
    L1 = 4,
    R1 = 5,
    L2 = 6,
    R2 = 7,
    DpadUp = 8,
    DpadDown = 9,
    DpadLeft = 10,
    DpadRight = 11,
    Select = 12,
    Start = 13,
    L3 = 14,
    R3 = 15,
    Fn = 16,
}

impl Button {
    pub const COUNT: usize = 17;

    pub const ALL: [Button; Self::COUNT] = [
        Button::SouthB,
        Button::EastA,
        Button::NorthX,
        Button::WestY,
        Button::L1,
        Button::R1,
        Button::L2,
        Button::R2,
        Button::DpadUp,
        Button::DpadDown,
        Button::DpadLeft,
        Button::DpadRight,
        Button::Select,
        Button::Start,
        Button::L3,
        Button::R3,
        Button::Fn,
    ];

    /// Map verified Linux evdev key codes from Black's `odroidgo3-joypad` DTB.
    pub const fn from_evdev_code(code: u16) -> Option<Self> {
        match code {
            304 => Some(Button::SouthB),
            305 => Some(Button::EastA),
            307 => Some(Button::NorthX),
            308 => Some(Button::WestY),
            310 => Some(Button::L1),
            311 => Some(Button::R1),
            312 => Some(Button::L2),
            313 => Some(Button::R2),
            544 => Some(Button::DpadUp),
            545 => Some(Button::DpadDown),
            546 => Some(Button::DpadLeft),
            547 => Some(Button::DpadRight),
            704 | 314 => Some(Button::Select),
            705 | 315 => Some(Button::Start),
            706 | 317 => Some(Button::L3),
            707 | 318 => Some(Button::R3),
            708 | 316 => Some(Button::Fn),
            _ => None,
        }
    }

    pub const fn bit(self) -> u32 {
        1u32 << (self as u8)
    }
}

/// Compact 32-bit bitmask of currently held buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonMask(pub u32);

impl ButtonMask {
    #[inline]
    pub fn set(&mut self, b: Button, down: bool) {
        if down {
            self.0 |= b.bit();
        } else {
            self.0 &= !b.bit();
        }
    }

    #[inline]
    pub const fn has(self, b: Button) -> bool {
        (self.0 & b.bit()) != 0
    }
}

/// Raw polled hardware state for a single frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct RawInput {
    pub buttons: ButtonMask,
    /// Left stick X/Y in `-1.0..=1.0` (`+X` right, `+Y` down like standard evdev/SDL).
    pub left_x: f32,
    pub left_y: f32,
    /// Right stick X/Y in `-1.0..=1.0` (`+X` right, `+Y` down).
    pub right_x: f32,
    pub right_y: f32,
}

/// Processed frame input with edge transitions and hold durations.
#[derive(Debug, Clone)]
pub struct InputFrame {
    pub raw: RawInput,
    pub pressed: ButtonMask,
    pub released: ButtonMask,
    held_secs: [f32; Button::COUNT],
    prev_held_secs: [f32; Button::COUNT],
    last_release_age: [f32; Button::COUNT],
}

impl InputFrame {
    #[inline]
    pub fn down(&self, b: Button) -> bool {
        self.raw.buttons.has(b)
    }

    #[inline]
    pub fn pressed(&self, b: Button) -> bool {
        self.pressed.has(b)
    }

    #[inline]
    pub fn released(&self, b: Button) -> bool {
        self.released.has(b)
    }

    #[inline]
    pub fn held_secs(&self, b: Button) -> f32 {
        self.held_secs[b as usize]
    }

    /// True on the exact frame a held button crosses `threshold` seconds.
    pub fn just_long_pressed(&self, b: Button, threshold: f32) -> bool {
        let i = b as usize;
        self.down(b) && self.prev_held_secs[i] < threshold && self.held_secs[i] >= threshold
    }

    /// True when released after being held shorter than `max_secs`.
    pub fn just_tapped(&self, b: Button, max_secs: f32) -> bool {
        let i = b as usize;
        self.released(b) && self.prev_held_secs[i] < max_secs
    }

    /// True if this tap completed within `window_secs` of the previous release.
    pub fn is_double_tap(&self, b: Button, max_tap_secs: f32, window_secs: f32) -> bool {
        let i = b as usize;
        self.just_tapped(b, max_tap_secs) && self.last_release_age[i] <= window_secs
    }
}

/// Stateful edge/duration tracker fed once per tick.
pub struct InputTracker {
    prev: ButtonMask,
    held_secs: [f32; Button::COUNT],
    since_last_tap: [f32; Button::COUNT],
}

impl Default for InputTracker {
    fn default() -> Self {
        Self {
            prev: ButtonMask::default(),
            held_secs: [0.0; Button::COUNT],
            since_last_tap: [99.0; Button::COUNT],
        }
    }
}

impl InputTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn step(&mut self, raw: RawInput, dt: f32) -> InputFrame {
        let pressed = ButtonMask(raw.buttons.0 & !self.prev.0);
        let released = ButtonMask(!raw.buttons.0 & self.prev.0);
        let prev_held_secs = self.held_secs;
        let mut last_release_age = self.since_last_tap;

        for b in Button::ALL {
            let i = b as usize;
            self.since_last_tap[i] = (self.since_last_tap[i] + dt).min(99.0);
            if raw.buttons.has(b) {
                self.held_secs[i] += dt;
            } else {
                if released.has(b) {
                    last_release_age[i] = self.since_last_tap[i];
                    if prev_held_secs[i] < 0.35 {
                        self.since_last_tap[i] = 0.0;
                    }
                }
                self.held_secs[i] = 0.0;
            }
        }

        self.prev = raw.buttons;
        InputFrame {
            raw,
            pressed,
            released,
            held_secs: self.held_secs,
            prev_held_secs,
            last_release_age,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_vs_long_press_and_double_tap() {
        let mut tracker = InputTracker::new();
        let mut raw = RawInput::default();

        // Short tap (0.1s)
        raw.buttons.set(Button::L3, true);
        let f1 = tracker.step(raw, 0.10);
        assert!(f1.pressed(Button::L3));
        assert!(!f1.just_long_pressed(Button::L3, 0.35));

        raw.buttons.set(Button::L3, false);
        let f2 = tracker.step(raw, 0.05);
        assert!(f2.just_tapped(Button::L3, 0.35));
        assert!(!f2.is_double_tap(Button::L3, 0.35, 0.32));

        // Second tap 0.1s later -> double tap
        raw.buttons.set(Button::L3, true);
        let _ = tracker.step(raw, 0.10);
        raw.buttons.set(Button::L3, false);
        let f4 = tracker.step(raw, 0.05);
        assert!(f4.is_double_tap(Button::L3, 0.35, 0.32));

        // Long hold crossing 0.35s
        raw.buttons.set(Button::R3, true);
        let a = tracker.step(raw, 0.20);
        assert!(!a.just_long_pressed(Button::R3, 0.35));
        let b = tracker.step(raw, 0.20);
        assert!(b.just_long_pressed(Button::R3, 0.35));
        let c = tracker.step(raw, 0.20);
        assert!(!c.just_long_pressed(Button::R3, 0.35));
    }
}
