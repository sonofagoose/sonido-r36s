//! Phase 1 `AppMode`: Bitwig Studio Dual-XY MIDI Performance Controller.
//!
//! Three instant-switch performance pages:
//! 1. `XY MACROS`    — Bitwig Cursor Device Remote Controls 1–8 + Page/Device nav + 2-way HUD
//! 2. `CHORD & PLAY` — 8-pad diatonic chord/scale keyboard + Pitch/Mod + Filter XY
//! 3. `PERFORM / FX` — 8 bold toggle/momentary FX triggers + dual Kaoss XY sweep pads

use handy_proto::DawMetaUpdate;

use crate::input::{Button, InputFrame};
use crate::mode::{
    AccentFamily, AppMode, AudioStatus, GuideEntry, ModeOutputs, PadTile, ParamBar, StageLayout,
    StickView, UiSnapshot,
};
use crate::stick::{LONG_PRESS_SECS, StickBaseMode, StickEngine};

/// Channel 1 (0-indexed = 0): Notes, Pitch Bend, Mod, Sustain, Perform FX CCs.
pub const CH_PLAY: u8 = 0;
/// Channel 16 (0-indexed = 15): Bitwig Controller Script CCs (Remotes, Nav, Transport).
pub const CH_CTRL: u8 = 15;

pub const CC_REMOTE_BASE: u8 = 20; // CC 20..27 -> Remote Controls 1..8
pub const CC_MACRO_HIT_BASE: u8 = 28; // CC 28..31 -> A/B/X/Y quick hits
pub const CC_FX_XY_BASE: u8 = 16; // CC 16..19 -> Perform XY pads A & B
pub const CC_FX_TOGGLE_BASE: u8 = 30; // CC 30..33 -> D-pad FX toggles
pub const CC_FX_HIT_BASE: u8 = 34; // CC 34..37 -> Face momentary FX hits
pub const CC_PAGE_PREV: u8 = 102;
pub const CC_PAGE_NEXT: u8 = 103;
pub const CC_DEV_PREV: u8 = 104;
pub const CC_DEV_NEXT: u8 = 105;
pub const CC_TRK_PREV: u8 = 106;
pub const CC_TRK_NEXT: u8 = 107;
pub const CC_PLAY_STOP: u8 = 108;
pub const CC_TAP_TEMPO: u8 = 109;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiPage {
    XyMacros = 0,
    ChordPlay = 1,
    PerformFx = 2,
}

impl MidiPage {
    pub fn next(self) -> Self {
        match self {
            MidiPage::XyMacros => MidiPage::ChordPlay,
            MidiPage::ChordPlay => MidiPage::PerformFx,
            MidiPage::PerformFx => MidiPage::XyMacros,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            MidiPage::XyMacros => MidiPage::PerformFx,
            MidiPage::ChordPlay => MidiPage::XyMacros,
            MidiPage::PerformFx => MidiPage::ChordPlay,
        }
    }
}

#[derive(Debug, Clone)]
struct RemoteSlot {
    name: String,
    display: String,
    value: u8,
}

impl RemoteSlot {
    fn empty(idx: usize) -> Self {
        Self {
            name: format!("MACRO {}", idx + 1),
            display: "50%".into(),
            value: 64,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ScaleDef {
    name: &'static str,
    /// 8 scale-degree semitone offsets from root.
    intervals: [i8; 8],
}

const SCALES: &[ScaleDef] = &[
    ScaleDef {
        name: "MINOR",
        intervals: [0, 2, 3, 5, 7, 8, 10, 12],
    },
    ScaleDef {
        name: "MAJOR",
        intervals: [0, 2, 4, 5, 7, 9, 11, 12],
    },
    ScaleDef {
        name: "DORIAN",
        intervals: [0, 2, 3, 5, 7, 9, 10, 12],
    },
    ScaleDef {
        name: "PENTA",
        intervals: [0, 3, 5, 7, 10, 12, 15, 17],
    },
    ScaleDef {
        name: "LYDIAN",
        intervals: [0, 2, 4, 6, 7, 9, 11, 12],
    },
    ScaleDef {
        name: "HIRAJOSHI",
        intervals: [0, 2, 3, 7, 8, 12, 14, 15],
    },
];

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

const PLAY_PAD_BUTTONS: [(Button, &str); 8] = [
    (Button::DpadLeft, "DL"),
    (Button::DpadDown, "DD"),
    (Button::DpadUp, "DU"),
    (Button::DpadRight, "DR"),
    (Button::WestY, "Y"),
    (Button::SouthB, "B"),
    (Button::NorthX, "X"),
    (Button::EastA, "A"),
];

const FX_TOGGLE_DEFS: [(Button, &str, &str); 4] = [
    (Button::DpadLeft, "DL", "DUB"),
    (Button::DpadDown, "DD", "WASH"),
    (Button::DpadUp, "DU", "CRUSH"),
    (Button::DpadRight, "DR", "HALF"),
];

const FX_HIT_DEFS: [(Button, &str, &str); 4] = [
    (Button::WestY, "Y", "STUTTER"),
    (Button::SouthB, "B", "FREEZE"),
    (Button::NorthX, "X", "GLITCH"),
    (Button::EastA, "A", "DROP"),
];

const MACRO_HIT_DEFS: [(Button, &str, &str); 4] = [
    (Button::WestY, "Y", "BYPASS"),
    (Button::SouthB, "B", "UI WIN"),
    (Button::NorthX, "X", "OVRDUB"),
    (Button::EastA, "A", "CLICK"),
];

pub struct MidiControllerMode {
    pub page: MidiPage,
    // Separate stick engines per page so switching pages preserves loops & latched spots!
    macro_left: StickEngine,
    macro_right: StickEngine,
    play_left: StickEngine,
    play_right: StickEngine,
    fx_left: StickEngine,
    fx_right: StickEngine,

    // Bitwig DAW state from two-way SysEx feedback
    track_name: String,
    device_name: String,
    remote_page_name: String,
    remote_page_idx: u8,
    remote_page_cnt: u8,
    playing: bool,
    bpm_x10: u16,
    remotes: [RemoteSlot; 8],

    // Chord & Play state
    scale_idx: usize,
    root_pc: u8, // 0 = C .. 11 = B
    octave: i8,  // default 4 (C4 = 60)
    chord_mode: bool,
    sustain_down: bool,
    active_pad_notes: [Vec<u8>; 8],

    // Perform / FX state
    fx_toggles: [bool; 4],
    fx_hits: [bool; 4],
    macro_hits: [bool; 4],

    // Dedup last emitted CCs & Pitch Bend so we never spam the bus
    last_macro_cc: [u8; 8],
    last_fx_cc: [u8; 4],
    last_play_pb: u16,
    last_play_mod: u8,
    last_play_flt: [u8; 2],

    // UI telemetry
    left_shifted: bool,
    right_shifted: bool,
    last_event_text: String,
}

impl Default for MidiControllerMode {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiControllerMode {
    pub fn new() -> Self {
        Self {
            page: MidiPage::XyMacros,
            // Empowering defaults:
            // - XY Macros: NUDGE (syncs to Bitwig knobs, zero jump, holds where you dial!)
            // - Chord & Play: Left = PAD (pitch/mod spring), Right = NUDGE (filter holds!)
            // - Perform / FX: PAD (instant Kaoss throws + L3/R3 latch + 8s gesture loop!)
            macro_left: StickEngine::new(StickBaseMode::Nudge),
            macro_right: StickEngine::new(StickBaseMode::Nudge),
            play_left: StickEngine::new(StickBaseMode::Pad),
            play_right: StickEngine::new(StickBaseMode::Nudge),
            fx_left: StickEngine::new(StickBaseMode::Pad),
            fx_right: StickEngine::new(StickBaseMode::Pad),

            track_name: "BITWIG / MIDI".into(),
            device_name: "HANDY DUAL-XY".into(),
            remote_page_name: "PAGE 1".into(),
            remote_page_idx: 0,
            remote_page_cnt: 1,
            playing: false,
            bpm_x10: 1200,
            remotes: std::array::from_fn(RemoteSlot::empty),

            scale_idx: 0,
            root_pc: 0,
            octave: 4,
            chord_mode: true,
            sustain_down: false,
            active_pad_notes: std::array::from_fn(|_| Vec::new()),

            fx_toggles: [false; 4],
            fx_hits: [false; 4],
            macro_hits: [false; 4],

            last_macro_cc: [64; 8],
            last_fx_cc: [64; 4],
            last_play_pb: 8192,
            last_play_mod: 0,
            last_play_flt: [64; 2],

            left_shifted: false,
            right_shifted: false,
            last_event_text: "READY — CONNECT BITWIG".into(),
        }
    }

    fn note_for_degree(&self, degree: usize) -> u8 {
        let scale = SCALES[self.scale_idx];
        let oct_offset = (degree / scale.intervals.len()) as i32 * 12;
        let semi = scale.intervals[degree % scale.intervals.len()] as i32;
        let base = (self.octave as i32 + 1) * 12 + self.root_pc as i32;
        (base + semi + oct_offset).clamp(12, 115) as u8
    }

    fn notes_for_pad(&self, pad: usize) -> Vec<u8> {
        if !self.chord_mode {
            return vec![self.note_for_degree(pad)];
        }
        // Diatonic triad + subtle 7th/octave voicing from the active scale
        let n0 = self.note_for_degree(pad);
        let n1 = self.note_for_degree(pad + 2);
        let n2 = self.note_for_degree(pad + 4);
        vec![n0, n1, n2]
    }

    fn pad_chord_label(&self, pad: usize) -> String {
        let root = self.note_for_degree(pad);
        let name = NOTE_NAMES[(root % 12) as usize];
        if !self.chord_mode {
            let oct = (root / 12) as i32 - 1;
            return format!("{name}{oct}");
        }
        let n1 = self.note_for_degree(pad + 2) as i32 - root as i32;
        let n2 = self.note_for_degree(pad + 4) as i32 - root as i32;
        let qual = match (n1, n2) {
            (4, 7) => "MAJ",
            (3, 7) => "MIN",
            (3, 6) => "DIM",
            (4, 8) => "AUG",
            (5, 7) => "SUS4",
            (2, 7) => "SUS2",
            _ => "5",
        };
        format!("{name}{qual}")
    }

    fn release_all_play_notes(&mut self, out: &mut ModeOutputs) {
        for pad_notes in &mut self.active_pad_notes {
            for note in pad_notes.drain(..) {
                out.push_note_off(CH_PLAY, note);
            }
        }
        if self.sustain_down {
            self.sustain_down = false;
            out.push_cc(CH_PLAY, 64, 0);
        }
    }

    fn midi_panic(&mut self, out: &mut ModeOutputs) {
        self.release_all_play_notes(out);
        out.push_cc(CH_PLAY, 123, 0); // All Notes Off
        out.push_cc(CH_PLAY, 120, 0); // All Sound Off
        out.push_cc(CH_PLAY, 64, 0);
        out.push_pitch_bend(CH_PLAY, 8192);
        self.last_play_pb = 8192;
        self.last_event_text = "MIDI PANIC — ALL NOTES OFF".into();
    }

    fn sync_macro_sticks_to_remotes(&mut self) {
        let l_base = if self.left_shifted { 4 } else { 0 };
        let r_base = if self.right_shifted { 6 } else { 2 };
        self.macro_left.sync_from_host(
            Some(self.remotes[l_base].value as f32 / 127.0),
            Some(self.remotes[l_base + 1].value as f32 / 127.0),
        );
        self.macro_right.sync_from_host(
            Some(self.remotes[r_base].value as f32 / 127.0),
            Some(self.remotes[r_base + 1].value as f32 / 127.0),
        );
    }

    fn tick_xy_macros(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);
        let fine = input.down(Button::L2);

        let new_l_shift = input.down(Button::L1);
        let new_r_shift = input.down(Button::R1);
        if new_l_shift != self.left_shifted || new_r_shift != self.right_shifted {
            self.left_shifted = new_l_shift;
            self.right_shifted = new_r_shift;
            self.sync_macro_sticks_to_remotes();
        }

        // FN + L3/R3 flips NUDGE <-> PAD live
        if fn_held && input.pressed(Button::L3) {
            self.macro_left.toggle_base_mode();
            self.last_event_text = format!("LEFT STICK -> {:?}", self.macro_left.base_mode);
        }
        if fn_held && input.pressed(Button::R3) {
            self.macro_right.toggle_base_mode();
            self.last_event_text = format!("RIGHT STICK -> {:?}", self.macro_right.base_mode);
        }

        let l_tap = !fn_held && input.just_tapped(Button::L3, LONG_PRESS_SECS);
        let l_dtap = !fn_held && input.is_double_tap(Button::L3, LONG_PRESS_SECS, 0.32);
        let l_long = !fn_held && input.just_long_pressed(Button::L3, LONG_PRESS_SECS);
        let l_rel = input.released(Button::L3);

        let r_tap = !fn_held && input.just_tapped(Button::R3, LONG_PRESS_SECS);
        let r_dtap = !fn_held && input.is_double_tap(Button::R3, LONG_PRESS_SECS, 0.32);
        let r_long = !fn_held && input.just_long_pressed(Button::R3, LONG_PRESS_SECS);
        let r_rel = input.released(Button::R3);

        let l_changed = self.macro_left.update(
            input.raw.left_x,
            input.raw.left_y,
            dt,
            l_tap,
            l_dtap,
            l_long,
            l_rel,
            fine,
        );
        let r_changed = self.macro_right.update(
            input.raw.right_x,
            input.raw.right_y,
            dt,
            r_tap,
            r_dtap,
            r_long,
            r_rel,
            fine,
        );

        let l_base = if self.left_shifted { 4 } else { 0 };
        let r_base = if self.right_shifted { 6 } else { 2 };

        if l_changed {
            for (offset, val) in [(0, self.macro_left.cc_x()), (1, self.macro_left.cc_y())] {
                let slot = l_base + offset;
                if val != self.last_macro_cc[slot] {
                    self.last_macro_cc[slot] = val;
                    self.remotes[slot].value = val;
                    out.push_cc(CH_CTRL, CC_REMOTE_BASE + slot as u8, val);
                    self.last_event_text =
                        format!("{} = {}", self.remotes[slot].name, val);
                }
            }
        }
        if r_changed {
            for (offset, val) in [(0, self.macro_right.cc_x()), (1, self.macro_right.cc_y())] {
                let slot = r_base + offset;
                if val != self.last_macro_cc[slot] {
                    self.last_macro_cc[slot] = val;
                    self.remotes[slot].value = val;
                    out.push_cc(CH_CTRL, CC_REMOTE_BASE + slot as u8, val);
                    self.last_event_text =
                        format!("{} = {}", self.remotes[slot].name, val);
                }
            }
        }

        // D-pad navigation: Remote Pages (L/R) & Devices (U/D), or Tracks with FN
        if !fn_held {
            if input.pressed(Button::DpadLeft) {
                out.push_cc(CH_CTRL, CC_PAGE_PREV, 127);
                self.last_event_text = "REMOTE PAGE PREV".into();
            }
            if input.pressed(Button::DpadRight) {
                out.push_cc(CH_CTRL, CC_PAGE_NEXT, 127);
                self.last_event_text = "REMOTE PAGE NEXT".into();
            }
            if input.pressed(Button::DpadUp) {
                out.push_cc(CH_CTRL, CC_DEV_PREV, 127);
                self.last_event_text = "DEVICE PREV".into();
            }
            if input.pressed(Button::DpadDown) {
                out.push_cc(CH_CTRL, CC_DEV_NEXT, 127);
                self.last_event_text = "DEVICE NEXT".into();
            }
        } else {
            if input.pressed(Button::DpadLeft) {
                out.push_cc(CH_CTRL, CC_TRK_PREV, 127);
                self.last_event_text = "TRACK PREV".into();
            }
            if input.pressed(Button::DpadRight) {
                out.push_cc(CH_CTRL, CC_TRK_NEXT, 127);
                self.last_event_text = "TRACK NEXT".into();
            }
        }

        // Face buttons = 4 quick momentary macro/morph hits
        for (idx, (btn, _hint, name)) in MACRO_HIT_DEFS.iter().enumerate() {
            let down = input.down(*btn);
            if down != self.macro_hits[idx] {
                self.macro_hits[idx] = down;
                let v = if down { 127 } else { 0 };
                out.push_cc(CH_CTRL, CC_MACRO_HIT_BASE + idx as u8, v);
                self.last_event_text = format!("{name} = {v}");
            }
        }

        // Transport Play/Stop & Tap Tempo
        if !fn_held && input.pressed(Button::Start) {
            out.push_cc(CH_CTRL, CC_PLAY_STOP, 127);
            self.last_event_text = "TRANSPORT PLAY/STOP".into();
        }
        if !fn_held && input.pressed(Button::R2) {
            out.push_cc(CH_CTRL, CC_TAP_TEMPO, 127);
            self.last_event_text = "TAP TEMPO".into();
        }
    }

    fn tick_chord_play(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);

        // Scale / Root / Octave / Chord controls
        if !fn_held && input.pressed(Button::Start) {
            self.release_all_play_notes(out);
            self.scale_idx = (self.scale_idx + 1) % SCALES.len();
            self.last_event_text = format!("SCALE: {}", SCALES[self.scale_idx].name);
        }
        if input.pressed(Button::L1) {
            self.release_all_play_notes(out);
            if fn_held {
                self.root_pc = (self.root_pc + 11) % 12;
                self.last_event_text = format!("ROOT: {}", NOTE_NAMES[self.root_pc as usize]);
            } else {
                self.octave = (self.octave - 1).clamp(1, 6);
                self.last_event_text = format!("OCTAVE: {}", self.octave);
            }
        }
        if input.pressed(Button::R1) {
            self.release_all_play_notes(out);
            if fn_held {
                self.root_pc = (self.root_pc + 1) % 12;
                self.last_event_text = format!("ROOT: {}", NOTE_NAMES[self.root_pc as usize]);
            } else {
                self.octave = (self.octave + 1).clamp(1, 6);
                self.last_event_text = format!("OCTAVE: {}", self.octave);
            }
        }
        if !fn_held && input.pressed(Button::L2) {
            self.release_all_play_notes(out);
            self.chord_mode = !self.chord_mode;
            self.last_event_text = if self.chord_mode {
                "MODE: CHORDS".into()
            } else {
                "MODE: SINGLE NOTES".into()
            };
        }

        // Sustain pedal on R2
        let sus = !fn_held && input.down(Button::R2);
        if sus != self.sustain_down {
            self.sustain_down = sus;
            out.push_cc(CH_PLAY, 64, if sus { 127 } else { 0 });
        }

        // 8 playable pads (D-pad + face buttons)
        for (pad_idx, (btn, _hint)) in PLAY_PAD_BUTTONS.iter().enumerate() {
            if !fn_held && input.pressed(*btn) {
                let notes = self.notes_for_pad(pad_idx);
                for &n in &notes {
                    out.push_note_on(CH_PLAY, n, 108);
                }
                self.active_pad_notes[pad_idx] = notes;
                self.last_event_text = format!("PLAY {}", self.pad_chord_label(pad_idx));
            } else if input.released(*btn) {
                for n in self.active_pad_notes[pad_idx].drain(..) {
                    out.push_note_off(CH_PLAY, n);
                }
            }
        }

        // Left stick: Pitch Bend (X) + Mod Wheel (Y upward)
        self.play_left.update(
            input.raw.left_x,
            input.raw.left_y,
            dt,
            false,
            false,
            false,
            false,
            false,
        );
        let pb = (self.play_left.x.clamp(0.0, 1.0) * 16383.0).round() as u16;
        if pb.abs_diff(self.last_play_pb) >= 32 || (pb == 8192 && self.last_play_pb != 8192) {
            self.last_play_pb = pb;
            out.push_pitch_bend(CH_PLAY, pb);
        }
        let mod_val = (self.play_left.phys_y.max(0.0) * 127.0).round() as u8;
        if mod_val != self.last_play_mod {
            self.last_play_mod = mod_val;
            out.push_cc(CH_PLAY, 1, mod_val);
        }

        // Right stick: Filter Cutoff (CC 74) + Resonance/Macro (CC 71) with Latch/Loop!
        if fn_held && input.pressed(Button::R3) {
            self.play_right.toggle_base_mode();
        }
        let r_changed = self.play_right.update(
            input.raw.right_x,
            input.raw.right_y,
            dt,
            !fn_held && input.just_tapped(Button::R3, LONG_PRESS_SECS),
            !fn_held && input.is_double_tap(Button::R3, LONG_PRESS_SECS, 0.32),
            !fn_held && input.just_long_pressed(Button::R3, LONG_PRESS_SECS),
            input.released(Button::R3),
            false,
        );
        if r_changed {
            let cut = self.play_right.cc_x();
            let res = self.play_right.cc_y();
            if cut != self.last_play_flt[0] {
                self.last_play_flt[0] = cut;
                out.push_cc(CH_PLAY, 74, cut);
            }
            if res != self.last_play_flt[1] {
                self.last_play_flt[1] = res;
                out.push_cc(CH_PLAY, 71, res);
            }
        }
    }

    fn tick_perform_fx(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);

        if fn_held && input.pressed(Button::L3) {
            self.fx_left.toggle_base_mode();
        }
        if fn_held && input.pressed(Button::R3) {
            self.fx_right.toggle_base_mode();
        }

        // L1 / R1 adjust gesture loop playback speed (0.5x / 1x / 2x)
        if !fn_held && input.pressed(Button::L1) {
            let next = if self.fx_left.loop_speed > 1.5 {
                1.0
            } else {
                0.5
            };
            self.fx_left.loop_speed = next;
            self.fx_right.loop_speed = next;
            self.last_event_text = format!("LOOP SPEED: {next:.1}X");
        }
        if !fn_held && input.pressed(Button::R1) {
            let next = if self.fx_left.loop_speed < 0.75 {
                1.0
            } else {
                2.0
            };
            self.fx_left.loop_speed = next;
            self.fx_right.loop_speed = next;
            self.last_event_text = format!("LOOP SPEED: {next:.1}X");
        }

        // L2 = Kill all FX toggles & loops
        if !fn_held && input.pressed(Button::L2) {
            self.fx_left.clear_loop();
            self.fx_right.clear_loop();
            for i in 0..4 {
                if self.fx_toggles[i] {
                    self.fx_toggles[i] = false;
                    out.push_cc(CH_PLAY, CC_FX_TOGGLE_BASE + i as u8, 0);
                }
            }
            self.last_event_text = "ALL FX KILLED".into();
        }

        if !fn_held && input.pressed(Button::R2) {
            out.push_cc(CH_CTRL, CC_TAP_TEMPO, 127);
            self.last_event_text = "TAP TEMPO".into();
        }
        if !fn_held && input.pressed(Button::Start) {
            out.push_cc(CH_CTRL, CC_PLAY_STOP, 127);
            self.last_event_text = "TRANSPORT PLAY/STOP".into();
        }

        let l_changed = self.fx_left.update(
            input.raw.left_x,
            input.raw.left_y,
            dt,
            !fn_held && input.just_tapped(Button::L3, LONG_PRESS_SECS),
            !fn_held && input.is_double_tap(Button::L3, LONG_PRESS_SECS, 0.32),
            !fn_held && input.just_long_pressed(Button::L3, LONG_PRESS_SECS),
            input.released(Button::L3),
            false,
        );
        let r_changed = self.fx_right.update(
            input.raw.right_x,
            input.raw.right_y,
            dt,
            !fn_held && input.just_tapped(Button::R3, LONG_PRESS_SECS),
            !fn_held && input.is_double_tap(Button::R3, LONG_PRESS_SECS, 0.32),
            !fn_held && input.just_long_pressed(Button::R3, LONG_PRESS_SECS),
            input.released(Button::R3),
            false,
        );

        if l_changed {
            for (i, val) in [(0, self.fx_left.cc_x()), (1, self.fx_left.cc_y())] {
                if val != self.last_fx_cc[i] {
                    self.last_fx_cc[i] = val;
                    out.push_cc(CH_PLAY, CC_FX_XY_BASE + i as u8, val);
                    self.last_event_text = format!("FX PAD A CC{} = {}", CC_FX_XY_BASE + i as u8, val);
                }
            }
        }
        if r_changed {
            for (i, val) in [(2, self.fx_right.cc_x()), (3, self.fx_right.cc_y())] {
                if val != self.last_fx_cc[i] {
                    self.last_fx_cc[i] = val;
                    out.push_cc(CH_PLAY, CC_FX_XY_BASE + i as u8, val);
                    self.last_event_text = format!("FX PAD B CC{} = {}", CC_FX_XY_BASE + i as u8, val);
                }
            }
        }

        // D-pad = 4 latching FX toggles
        if !fn_held {
            for (idx, (btn, _hint, name)) in FX_TOGGLE_DEFS.iter().enumerate() {
                if input.pressed(*btn) {
                    self.fx_toggles[idx] = !self.fx_toggles[idx];
                    let v = if self.fx_toggles[idx] { 127 } else { 0 };
                    out.push_cc(CH_PLAY, CC_FX_TOGGLE_BASE + idx as u8, v);
                    self.last_event_text = format!("{name} {}", if v > 0 { "ON" } else { "OFF" });
                }
            }
        }

        // Face buttons = 4 momentary performance hits
        for (idx, (btn, _hint, name)) in FX_HIT_DEFS.iter().enumerate() {
            let down = input.down(*btn);
            if down != self.fx_hits[idx] {
                self.fx_hits[idx] = down;
                let v = if down { 127 } else { 0 };
                out.push_cc(CH_PLAY, CC_FX_HIT_BASE + idx as u8, v);
                self.last_event_text = format!("{name} = {v}");
            }
        }
    }

    fn stick_view(
        stick: &StickEngine,
        title: &str,
        x_label: &str,
        y_label: &str,
        x_display: String,
        y_display: String,
        accent: AccentFamily,
        shifted: bool,
    ) -> StickView {
        StickView {
            title: title.into(),
            x_label: x_label.into(),
            y_label: y_label.into(),
            x_display,
            y_display,
            x: stick.x,
            y: stick.y,
            base_mode: stick.base_mode,
            state: stick.state,
            accent,
            shifted,
            loop_speed: stick.loop_speed,
            trail: stick.trail().iter().copied().collect(),
            loop_orbit: stick.loop_points().to_vec(),
        }
    }
}

impl AppMode for MidiControllerMode {
    fn id(&self) -> &'static str {
        "midi"
    }

    fn title(&self) -> &'static str {
        "BITWIG"
    }

    fn select_subview(&mut self, index: usize) {
        self.page = match index {
            0 => MidiPage::XyMacros,
            1 => MidiPage::ChordPlay,
            _ => MidiPage::PerformFx,
        };
    }

    fn tick(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);

        // Global MIDI Panic on FN + Select
        if fn_held && input.pressed(Button::Select) {
            self.midi_panic(out);
            self.macro_left.clear_loop();
            self.macro_right.clear_loop();
            self.fx_left.clear_loop();
            self.fx_right.clear_loop();
            return;
        }

        // Cycle performance page on Select; after PerformFx return to Pocket Sonido!
        if !fn_held && input.pressed(Button::Select) {
            if self.page == MidiPage::ChordPlay {
                self.release_all_play_notes(out);
            }
            if self.page == MidiPage::PerformFx {
                self.page = MidiPage::XyMacros;
                out.cycle_app_mode = true;
            } else {
                self.page = self.page.next();
                self.last_event_text = format!("PAGE -> {:?}", self.page);
            }
            return;
        }

        match self.page {
            MidiPage::XyMacros => self.tick_xy_macros(input, dt, out),
            MidiPage::ChordPlay => self.tick_chord_play(input, dt, out),
            MidiPage::PerformFx => self.tick_perform_fx(input, dt, out),
        }
    }

    fn on_daw_meta(&mut self, meta: &DawMetaUpdate) {
        match meta {
            DawMetaUpdate::TrackName(s) => {
                if !s.is_empty() {
                    self.track_name = s.to_uppercase();
                }
            }
            DawMetaUpdate::DeviceName(s) => {
                if !s.is_empty() {
                    self.device_name = s.to_uppercase();
                }
            }
            DawMetaUpdate::PageInfo { index, count, name } => {
                self.remote_page_idx = *index;
                self.remote_page_cnt = (*count).max(1);
                self.remote_page_name = if name.is_empty() {
                    format!("PAGE {}", index + 1)
                } else {
                    name.to_uppercase()
                };
            }
            DawMetaUpdate::ParamInfo {
                slot,
                value,
                name,
                display,
            } => {
                let idx = *slot as usize;
                if idx < 8 {
                    if !name.is_empty() {
                        self.remotes[idx].name = name.to_uppercase();
                    }
                    if !display.is_empty() {
                        self.remotes[idx].display = display.to_uppercase();
                    } else {
                        self.remotes[idx].display = format!("{value}");
                    }
                    self.remotes[idx].value = *value;
                    self.last_macro_cc[idx] = *value;
                    self.sync_macro_sticks_to_remotes();
                }
            }
            DawMetaUpdate::Transport { playing, bpm_x10 } => {
                self.playing = *playing;
                if *bpm_x10 > 0 {
                    self.bpm_x10 = *bpm_x10;
                }
            }
        }
    }

    fn view_model(&self) -> UiSnapshot {
        let page_badge = format!(
            "{} ({}/{})",
            self.remote_page_name,
            self.remote_page_idx + 1,
            self.remote_page_cnt.max(1)
        );

        let params: Vec<ParamBar> = (0..8)
            .map(|i| {
                let l_base = if self.left_shifted { 4 } else { 0 };
                let r_base = if self.right_shifted { 6 } else { 2 };
                let active_l = i == l_base || i == l_base + 1;
                let active_r = i == r_base || i == r_base + 1;
                ParamBar {
                    label: self.remotes[i].name.clone(),
                    value: self.remotes[i].value as f32 / 127.0,
                    display: self.remotes[i].display.clone(),
                    active: active_l || active_r,
                    accent: if active_l {
                        AccentFamily::Wave
                    } else if active_r {
                        AccentFamily::Flux
                    } else {
                        AccentFamily::Echo
                    },
                }
            })
            .collect();

        match self.page {
            MidiPage::XyMacros => {
                let lb = if self.left_shifted { 4 } else { 0 };
                let rb = if self.right_shifted { 6 } else { 2 };
                let left = Self::stick_view(
                    &self.macro_left,
                    if self.left_shifted { "L-XY [5/6]" } else { "L-XY [1/2]" },
                    &self.remotes[lb].name,
                    &self.remotes[lb + 1].name,
                    self.remotes[lb].display.clone(),
                    self.remotes[lb + 1].display.clone(),
                    AccentFamily::Wave,
                    self.left_shifted,
                );
                let right = Self::stick_view(
                    &self.macro_right,
                    if self.right_shifted { "R-XY [7/8]" } else { "R-XY [3/4]" },
                    &self.remotes[rb].name,
                    &self.remotes[rb + 1].name,
                    self.remotes[rb].display.clone(),
                    self.remotes[rb + 1].display.clone(),
                    AccentFamily::Flux,
                    self.right_shifted,
                );
                let guide = vec![
                    GuideEntry { control: "L / R STICKS".into(), action: "BITWIG REMOTES 1-4 (L1/R1 = 5-8)".into() },
                    GuideEntry { control: "DPAD L/R | U/D".into(), action: "REMOTE PAGE | DEVICE PREV/NEXT".into() },
                    GuideEntry { control: "Y / B / X / A".into(), action: "BYPASS / UI WIN / OVERDUB / CLICK".into() },
                    GuideEntry { control: "R2  |  L2".into(), action: "TAP TEMPO  |  FINE PRECISION".into() },
                    GuideEntry { control: "PRESS STICKS".into(), action: "HOLD TO LOOP 2D GESTURE (L/R-CLK)".into() },
                    GuideEntry { control: "SEL / START".into(), action: "NEXT VIEW / MODE PICKER DRAWER".into() },
                    GuideEntry { control: "FN+U/D | FN+ST".into(), action: "BRIGHTNESS | EXIT TO PORTS".into() },
                ];
                UiSnapshot {
                    header_tag: "HANDY//DAW".into(),
                    page_title: "BITWIG XY MACROS".into(),
                    accent: AccentFamily::Wave,
                    layout: StageLayout::DualXyMacros,
                    track_name: self.track_name.clone(),
                    device_name: self.device_name.clone(),
                    page_badge,
                    playing: self.playing,
                    bpm_x10: self.bpm_x10,
                    link_rtt_ms: None,
                    is_standalone_audio: false,
                    rig_bypassed: false,
                    rig_morph: 0.0,
                    rig_chain: Vec::new(),
                    rig_toggles: Vec::new(),
                    selected_param_idx: 0,
                    arp_visual: None,
                    audio: AudioStatus::default(),
                    left_stick: left,
                    right_stick: right,
                    params,
                    tiles: Vec::new(),
                    status_left: self.last_event_text.clone(),
                    status_right: "L1/R1:5-8  PRESS STICK:LOOP  L2:FINE".into(),
                    hints: "SEL:VIEW  START:MENU  HOLD FN:GUIDE  FN+START:EXIT".into(),
                    brightness_pct: 80,
                    fn_guide: guide,
                    mode_drawer: None,
                }
            }
            MidiPage::ChordPlay => {
                let scale_name = SCALES[self.scale_idx].name;
                let root = NOTE_NAMES[self.root_pc as usize];
                let tiles = PLAY_PAD_BUTTONS
                    .iter()
                    .enumerate()
                    .map(|(i, (_b, hint))| PadTile {
                        button_hint: (*hint).into(),
                        label: self.pad_chord_label(i),
                        sublabel: format!("DEG {}", i + 1),
                        active: !self.active_pad_notes[i].is_empty(),
                        latched: self.sustain_down && !self.active_pad_notes[i].is_empty(),
                        accent: if i < 4 {
                            AccentFamily::Echo
                        } else {
                            AccentFamily::Wave
                        },
                    })
                    .collect();
                let left = Self::stick_view(
                    &self.play_left,
                    "PITCH / MOD",
                    "BEND",
                    "MOD",
                    format!("{:+}", self.last_play_pb as i32 - 8192),
                    format!("{}", self.last_play_mod),
                    AccentFamily::Volt,
                    false,
                );
                let right = Self::stick_view(
                    &self.play_right,
                    "FILTER XY",
                    "CUTOFF",
                    "RESO",
                    format!("{}", self.play_right.cc_x()),
                    format!("{}", self.play_right.cc_y()),
                    AccentFamily::Flux,
                    false,
                );
                let guide = vec![
                    GuideEntry { control: "DPAD + ABXY".into(), action: "PLAY 8 BITWIG CHORDS / NOTES".into() },
                    GuideEntry { control: "L / R STICKS".into(), action: "PITCH+MOD / FILTER CUTOFF+RESO".into() },
                    GuideEntry { control: "L1 / R1".into(), action: "OCTAVE DOWN / UP (FN+ = ROOT)".into() },
                    GuideEntry { control: "L2 / R2".into(), action: "CHORD MODE / SUSTAIN PEDAL".into() },
                    GuideEntry { control: "SEL / START".into(), action: "NEXT VIEW / MODE PICKER DRAWER".into() },
                ];
                UiSnapshot {
                    header_tag: "HANDY//DAW".into(),
                    page_title: format!(
                        "{} {} OCT{} {}",
                        root,
                        scale_name,
                        self.octave,
                        if self.chord_mode { "CHORD" } else { "NOTE" }
                    ),
                    accent: AccentFamily::Echo,
                    layout: StageLayout::ChordPads,
                    track_name: self.track_name.clone(),
                    device_name: self.device_name.clone(),
                    page_badge: if self.sustain_down {
                        "SUSTAIN".into()
                    } else {
                        "CH 1".into()
                    },
                    playing: self.playing,
                    bpm_x10: self.bpm_x10,
                    link_rtt_ms: None,
                    is_standalone_audio: false,
                    rig_bypassed: false,
                    rig_morph: 0.0,
                    rig_chain: Vec::new(),
                    rig_toggles: Vec::new(),
                    selected_param_idx: 0,
                    arp_visual: None,
                    audio: AudioStatus::default(),
                    left_stick: left,
                    right_stick: right,
                    params: Vec::new(),
                    tiles,
                    status_left: self.last_event_text.clone(),
                    status_right: "L1/R1:OCT  FN+L1/R1:ROOT  L2:CHORD  R2:SUS".into(),
                    hints: "SEL:VIEW  START:MENU  HOLD FN:GUIDE  FN+START:EXIT".into(),
                    brightness_pct: 80,
                    fn_guide: guide,
                    mode_drawer: None,
                }
            }
            MidiPage::PerformFx => {
                let mut tiles = Vec::with_capacity(8);
                for (i, (_b, hint, name)) in FX_TOGGLE_DEFS.iter().enumerate() {
                    tiles.push(PadTile {
                        button_hint: (*hint).into(),
                        label: (*name).into(),
                        sublabel: format!("CC{}", CC_FX_TOGGLE_BASE + i as u8),
                        active: self.fx_toggles[i],
                        latched: self.fx_toggles[i],
                        accent: AccentFamily::Heat,
                    });
                }
                for (i, (_b, hint, name)) in FX_HIT_DEFS.iter().enumerate() {
                    tiles.push(PadTile {
                        button_hint: (*hint).into(),
                        label: (*name).into(),
                        sublabel: format!("CC{}", CC_FX_HIT_BASE + i as u8),
                        active: self.fx_hits[i],
                        latched: false,
                        accent: AccentFamily::Flux,
                    });
                }
                let left = Self::stick_view(
                    &self.fx_left,
                    "FX PAD A",
                    "CC 16",
                    "CC 17",
                    format!("{}", self.fx_left.cc_x()),
                    format!("{}", self.fx_left.cc_y()),
                    AccentFamily::Heat,
                    false,
                );
                let right = Self::stick_view(
                    &self.fx_right,
                    "FX PAD B",
                    "CC 18",
                    "CC 19",
                    format!("{}", self.fx_right.cc_x()),
                    format!("{}", self.fx_right.cc_y()),
                    AccentFamily::Flux,
                    false,
                );
                let guide = vec![
                    GuideEntry { control: "L / R STICKS".into(), action: "KAOSS FX XY PADS (CC16-19)".into() },
                    GuideEntry { control: "DPAD".into(), action: "4 LATCHING FX TOGGLES (CC30-33)".into() },
                    GuideEntry { control: "Y / B / X / A".into(), action: "4 MOMENTARY FX HITS (CC34-37)".into() },
                    GuideEntry { control: "L1 / R1".into(), action: "LOOP SPEED 0.5X / 1X / 2X".into() },
                    GuideEntry { control: "L2 / R2".into(), action: "KILL ALL FX / TAP TEMPO".into() },
                    GuideEntry { control: "SEL / START".into(), action: "BACK TO SONIDO / MODE DRAWER".into() },
                ];
                UiSnapshot {
                    header_tag: "HANDY//DAW".into(),
                    page_title: "BITWIG PERFORM FX".into(),
                    accent: AccentFamily::Heat,
                    layout: StageLayout::PerformFx,
                    track_name: self.track_name.clone(),
                    device_name: self.device_name.clone(),
                    page_badge: format!("LOOP {:.1}X", self.fx_left.loop_speed),
                    playing: self.playing,
                    bpm_x10: self.bpm_x10,
                    link_rtt_ms: None,
                    is_standalone_audio: false,
                    rig_bypassed: false,
                    rig_morph: 0.0,
                    rig_chain: Vec::new(),
                    rig_toggles: Vec::new(),
                    selected_param_idx: 0,
                    arp_visual: None,
                    audio: AudioStatus::default(),
                    left_stick: left,
                    right_stick: right,
                    params: Vec::new(),
                    tiles,
                    status_left: self.last_event_text.clone(),
                    status_right: "PRESS STICK:LATCH/LOOP  L1/R1:SPD  L2:KILL".into(),
                    hints: "SEL:SONIDO  START:MENU  HOLD FN:GUIDE  FN+START:EXIT".into(),
                    brightness_pct: 80,
                    fn_guide: guide,
                    mode_drawer: None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{InputTracker, RawInput};
    use handy_proto::Packet;

    #[test]
    fn xy_macros_syncs_from_bitwig_and_emits_cc() {
        let mut mode = MidiControllerMode::new();
        let mut tracker = InputTracker::new();

        mode.on_daw_meta(&DawMetaUpdate::DeviceName("Sonido Graph Player".into()));
        mode.on_daw_meta(&DawMetaUpdate::ParamInfo {
            slot: 0,
            value: 30,
            name: "Shimmer".into(),
            display: "24%".into(),
        });
        assert_eq!(mode.remotes[0].name, "SHIMMER");
        assert_eq!(mode.macro_left.cc_x(), 30);

        // Push left stick right -> CC 20 rises above 30
        let mut raw = RawInput::default();
        raw.left_x = 1.0;
        let frame = tracker.step(raw, 0.15);
        let mut out = ModeOutputs::default();
        mode.tick(&frame, 0.15, &mut out);
        assert!(out.packets.iter().any(|p| matches!(
            p,
            Packet::MidiShort([0xBF, 20, v], 3) if *v > 30
        )));
    }

    #[test]
    fn chord_play_emits_triad_and_clean_note_offs() {
        let mut mode = MidiControllerMode::new();
        mode.page = MidiPage::ChordPlay;
        let mut tracker = InputTracker::new();

        let mut raw = RawInput::default();
        raw.buttons.set(Button::DpadLeft, true);
        let f1 = tracker.step(raw, 0.016);
        let mut out1 = ModeOutputs::default();
        mode.tick(&f1, 0.016, &mut out1);
        let ons: Vec<_> = out1
            .packets
            .iter()
            .filter(|p| matches!(p, Packet::MidiShort([0x90, _, _], 3)))
            .collect();
        assert_eq!(ons.len(), 3); // C minor triad: C4, D#4, G4

        raw.buttons.set(Button::DpadLeft, false);
        let f2 = tracker.step(raw, 0.016);
        let mut out2 = ModeOutputs::default();
        mode.tick(&f2, 0.016, &mut out2);
        let offs: Vec<_> = out2
            .packets
            .iter()
            .filter(|p| matches!(p, Packet::MidiShort([0x80, _, 0], 3)))
            .collect();
        assert_eq!(offs.len(), 3);
    }

    #[test]
    fn perform_fx_toggles_and_momentary_hits() {
        let mut mode = MidiControllerMode::new();
        mode.page = MidiPage::PerformFx;
        let mut tracker = InputTracker::new();

        let mut raw = RawInput::default();
        raw.buttons.set(Button::DpadLeft, true);
        raw.buttons.set(Button::EastA, true);
        let f1 = tracker.step(raw, 0.016);
        let mut out1 = ModeOutputs::default();
        mode.tick(&f1, 0.016, &mut out1);
        assert!(out1.packets.contains(&Packet::MidiShort([0xB0, 30, 127], 3)));
        assert!(out1.packets.contains(&Packet::MidiShort([0xB0, 37, 127], 3)));

        // Release both: toggle stays ON, momentary sends 0
        raw.buttons.set(Button::DpadLeft, false);
        raw.buttons.set(Button::EastA, false);
        let f2 = tracker.step(raw, 0.016);
        let mut out2 = ModeOutputs::default();
        mode.tick(&f2, 0.016, &mut out2);
        assert!(!out2.packets.contains(&Packet::MidiShort([0xB0, 30, 0], 3)));
        assert!(out2.packets.contains(&Packet::MidiShort([0xB0, 37, 0], 3)));
    }
}
