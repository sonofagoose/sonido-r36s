//! Expressive dual-mode analog stick engine (`Nudge` + `Pad` + `Latch` + `Gesture Loop`).
//!
//! Solves the classic spring-return thumbstick problem for musical control:
//! - `Nudge` (relative velocity): syncs from Bitwig's real parameter value so
//!   switching devices never jumps; push to glide, release and it stays put.
//! - `Pad` (absolute Kaoss): full 0..1 positional sweeps with spring return;
//!   tap stick-click to `Latch` at the current XY point.
//! - `Gesture Loop` (in both modes): hold stick-click >= 0.35s to record up to
//!   8 seconds of 2D thumb movement, then release to loop it continuously as a
//!   custom glowing 2D LFO.

use std::collections::VecDeque;

/// Max trail length kept for phosphor rendering (~0.8s @ 60 Hz).
pub const TRAIL_LEN: usize = 48;

/// Max recorded loop points (8 seconds @ 60 Hz).
pub const MAX_LOOP_POINTS: usize = 480;

/// Hold duration (seconds) to begin recording a 2D gesture loop.
pub const LONG_PRESS_SECS: f32 = 0.35;

/// Base interaction behavior of a stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickBaseMode {
    /// Relative velocity: push to glide, release to stay put.
    Nudge,
    /// Absolute 0..1 positional Kaoss pad with spring return + tap-to-latch.
    Pad,
}

/// Active overlay state on top of the stick's base mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickState {
    Active,
    Latched,
    Recording,
    Looping,
}

/// Per-stick controller with deadzone, response curve, latch, and 2D gesture looper.
#[derive(Debug, Clone)]
pub struct StickEngine {
    pub base_mode: StickBaseMode,
    pub state: StickState,
    /// Current logical XY output in `0.0..=1.0` (`+X` right, `+Y` up!).
    pub x: f32,
    pub y: f32,
    /// Last physical stick reading (after deadzone, `-1..+1`, `+Y` up).
    pub phys_x: f32,
    pub phys_y: f32,
    /// Playback speed multiplier for `Looping` (`0.5`, `1.0`, `2.0`).
    pub loop_speed: f32,
    /// Recorded loop path in `0.0..=1.0`.
    loop_pts: Vec<(f32, f32)>,
    loop_cursor: f32,
    /// Recent output positions for vector phosphor trail.
    trail: VecDeque<(f32, f32)>,
    deadzone: f32,
    nudge_speed: f32,
}

impl StickEngine {
    pub fn new(base_mode: StickBaseMode) -> Self {
        let mut trail = VecDeque::with_capacity(TRAIL_LEN);
        trail.push_back((0.5, 0.5));
        Self {
            base_mode,
            state: StickState::Active,
            x: 0.5,
            y: 0.5,
            phys_x: 0.0,
            phys_y: 0.0,
            loop_speed: 1.0,
            loop_pts: Vec::new(),
            loop_cursor: 0.0,
            trail,
            deadzone: 0.08,
            nudge_speed: 1.15,
        }
    }

    pub fn trail(&self) -> &VecDeque<(f32, f32)> {
        &self.trail
    }

    pub fn loop_points(&self) -> &[(f32, f32)] {
        &self.loop_pts
    }

    pub fn loop_progress(&self) -> f32 {
        if self.loop_pts.is_empty() {
            0.0
        } else {
            (self.loop_cursor / self.loop_pts.len() as f32).fract()
        }
    }

    /// Flip `Nudge` <-> `Pad` cleanly without losing current position.
    pub fn toggle_base_mode(&mut self) {
        self.base_mode = match self.base_mode {
            StickBaseMode::Nudge => StickBaseMode::Pad,
            StickBaseMode::Pad => StickBaseMode::Nudge,
        };
        if self.state == StickState::Latched {
            self.state = StickState::Active;
        }
    }

    /// Stop any active recording/loop/latch and return to base mode.
    pub fn clear_loop(&mut self) {
        self.loop_pts.clear();
        self.loop_cursor = 0.0;
        self.state = StickState::Active;
    }

    /// Sync position from DAW feedback when user is not actively moving/looping.
    pub fn sync_from_host(&mut self, host_x: Option<f32>, host_y: Option<f32>) {
        let user_moving = self.phys_x.abs() > 0.01 || self.phys_y.abs() > 0.01;
        if user_moving || matches!(self.state, StickState::Recording | StickState::Looping) {
            return;
        }
        if let Some(hx) = host_x {
            self.x = hx.clamp(0.0, 1.0);
        }
        if let Some(hy) = host_y {
            self.y = hy.clamp(0.0, 1.0);
        }
    }

    fn apply_deadzone(&self, raw_x: f32, raw_y: f32) -> (f32, f32) {
        // Flip Y so pushing UP produces +1.0 (musical standard: up = brighter/higher).
        let x = raw_x.clamp(-1.0, 1.0);
        let y = (-raw_y).clamp(-1.0, 1.0);
        let mag = (x * x + y * y).sqrt();
        if mag <= self.deadzone {
            return (0.0, 0.0);
        }
        let scaled = ((mag - self.deadzone) / (1.0 - self.deadzone)).min(1.0);
        let scale = scaled / mag;
        (x * scale, y * scale)
    }

    fn curve(v: f32) -> f32 {
        v.signum() * v.abs().powf(1.65)
    }

    /// Map unit-disc coordinates `(u, v)` smoothly onto the full `[-1, 1]^2` square
    /// (elliptical grid mapping) so physical round thumbsticks reach all four XY corners.
    fn disc_to_square(u: f32, v: f32) -> (f32, f32) {
        let u2 = u * u;
        let v2 = v * v;
        let r2 = 2.0 * std::f32::consts::SQRT_2;
        let sx = 0.5 * (2.0 + u2 - v2 + r2 * u).max(0.0).sqrt()
            - 0.5 * (2.0 + u2 - v2 - r2 * u).max(0.0).sqrt();
        let sy = 0.5 * (2.0 - u2 + v2 + r2 * v).max(0.0).sqrt()
            - 0.5 * (2.0 - u2 + v2 - r2 * v).max(0.0).sqrt();
        (sx.clamp(-1.0, 1.0), sy.clamp(-1.0, 1.0))
    }

    /// Step the stick engine for one frame. Returns `true` if logical `(x, y)` should be emitted.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        raw_x: f32,
        raw_y: f32,
        dt: f32,
        tapped: bool,
        double_tapped: bool,
        long_pressed: bool,
        released_click: bool,
        fine_modifier: bool,
    ) -> bool {
        let prev = (self.x, self.y);
        let (px, py) = self.apply_deadzone(raw_x, raw_y);
        self.phys_x = px;
        self.phys_y = py;

        // 1. State transitions driven by L3/R3 click
        if long_pressed {
            self.loop_pts.clear();
            self.loop_cursor = 0.0;
            self.state = StickState::Recording;
        } else if self.state == StickState::Recording && released_click {
            if self.loop_pts.len() >= 6 {
                self.loop_cursor = 0.0;
                self.state = StickState::Looping;
            } else {
                self.loop_pts.clear();
                self.state = StickState::Active;
            }
        } else if tapped {
            match self.state {
                StickState::Looping => {
                    self.state = StickState::Active;
                }
                StickState::Latched => {
                    self.state = StickState::Active;
                }
                StickState::Active => match self.base_mode {
                    StickBaseMode::Pad => {
                        self.state = StickState::Latched;
                    }
                    StickBaseMode::Nudge => {
                        if double_tapped {
                            self.x = 0.5;
                            self.y = 0.5;
                        }
                    }
                },
                StickState::Recording => {}
            }
        }

        // 2. Compute new logical (x, y)
        let speed_mul = if fine_modifier { 0.32 } else { 1.0 };
        match self.state {
            StickState::Active | StickState::Recording => {
                match self.base_mode {
                    StickBaseMode::Nudge => {
                        let vx = Self::curve(px) * self.nudge_speed * speed_mul;
                        let vy = Self::curve(py) * self.nudge_speed * speed_mul;
                        self.x = (self.x + vx * dt).clamp(0.0, 1.0);
                        self.y = (self.y + vy * dt).clamp(0.0, 1.0);
                    }
                    StickBaseMode::Pad => {
                        let (sx, sy) = Self::disc_to_square(px, py);
                        self.x = (0.5 + 0.5 * sx).clamp(0.0, 1.0);
                        self.y = (0.5 + 0.5 * sy).clamp(0.0, 1.0);
                    }
                }
                if self.state == StickState::Recording {
                    if self.loop_pts.len() < MAX_LOOP_POINTS {
                        self.loop_pts.push((self.x, self.y));
                    } else {
                        // Auto-close loop at 8s cap
                        self.loop_cursor = 0.0;
                        self.state = StickState::Looping;
                    }
                }
            }
            StickState::Latched => {
                // Hold frozen XY; ignore spring-return movement until unlatched
            }
            StickState::Looping => {
                let n = self.loop_pts.len();
                if n >= 2 {
                    self.loop_cursor = (self.loop_cursor + dt * 60.0 * self.loop_speed) % n as f32;
                    let i0 = self.loop_cursor.floor() as usize % n;
                    let i1 = (i0 + 1) % n;
                    let frac = self.loop_cursor - self.loop_cursor.floor();
                    let (x0, y0) = self.loop_pts[i0];
                    let (x1, y1) = self.loop_pts[i1];
                    self.x = x0 + (x1 - x0) * frac;
                    self.y = y0 + (y1 - y0) * frac;
                }
            }
        }

        // 3. Push phosphor trail point
        if self.trail.len() >= TRAIL_LEN {
            self.trail.pop_front();
        }
        self.trail.push_back((self.x, self.y));

        (self.x - prev.0).abs() > 1e-4
            || (self.y - prev.1).abs() > 1e-4
            || (double_tapped && self.base_mode == StickBaseMode::Nudge)
    }

    #[inline]
    pub fn cc_x(&self) -> u8 {
        (self.x.clamp(0.0, 1.0) * 127.0).round() as u8
    }

    #[inline]
    pub fn cc_y(&self) -> u8 {
        (self.y.clamp(0.0, 1.0) * 127.0).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudge_integrates_and_holds_on_release() {
        let mut s = StickEngine::new(StickBaseMode::Nudge);
        s.sync_from_host(Some(0.25), Some(0.75));
        assert!((s.x - 0.25).abs() < 1e-4);

        // Push right for 0.2s
        let changed = s.update(1.0, 0.0, 0.2, false, false, false, false, false);
        assert!(changed);
        let after_push = s.x;
        assert!(after_push > 0.4);

        // Release stick -> holds position!
        let changed2 = s.update(0.0, 0.0, 0.2, false, false, false, false, false);
        assert!(!changed2);
        assert!((s.x - after_push).abs() < 1e-6);

        // Double tap -> centers to 0.5
        s.update(0.0, 0.0, 0.016, true, true, false, false, false);
        assert!((s.x - 0.5).abs() < 1e-6);
        assert!((s.y - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pad_latches_and_ignores_spring_return() {
        let mut s = StickEngine::new(StickBaseMode::Pad);
        // Push full right-up (evdev Y = -1.0 is up)
        s.update(1.0, -1.0, 0.016, false, false, false, false, false);
        assert_eq!(s.cc_x(), 127);
        assert_eq!(s.cc_y(), 127);

        // Tap click -> Latch!
        s.update(1.0, -1.0, 0.016, true, false, false, false, false);
        assert_eq!(s.state, StickState::Latched);

        // Release stick to center -> still latched at 127,127!
        s.update(0.0, 0.0, 0.016, false, false, false, false, false);
        assert_eq!(s.cc_x(), 127);
        assert_eq!(s.cc_y(), 127);

        // Tap again -> unlatch back to center
        s.update(0.0, 0.0, 0.016, true, false, false, false, false);
        assert_eq!(s.state, StickState::Active);
        assert_eq!(s.cc_x(), 64);
    }

    #[test]
    fn gesture_loop_records_and_plays_back() {
        let mut s = StickEngine::new(StickBaseMode::Pad);
        // Begin recording via long press
        s.update(0.0, 0.0, 0.016, false, false, true, false, false);
        assert_eq!(s.state, StickState::Recording);

        // Record 10 frames sweeping X from 0 to 1
        for i in 0..10 {
            let rx = (i as f32 / 9.0) * 2.0 - 1.0;
            s.update(rx, 0.0, 1.0 / 60.0, false, false, false, false, false);
        }
        // Release click -> transitions to Looping
        s.update(0.0, 0.0, 1.0 / 60.0, false, false, false, true, false);
        assert_eq!(s.state, StickState::Looping);
        assert!(s.loop_points().len() >= 10);

        // Step playback with stick untouched -> X moves along recorded path!
        let mut seen = Vec::new();
        for _ in 0..10 {
            s.update(0.0, 0.0, 1.0 / 60.0, false, false, false, false, false);
            seen.push(s.cc_x());
        }
        assert!(seen.iter().max().unwrap() - seen.iter().min().unwrap() > 80);

        // Tap click stops loop
        s.update(0.0, 0.0, 1.0 / 60.0, true, false, false, false, false);
        assert_eq!(s.state, StickState::Active);
    }
}
