//! Pocket Sonido Mode — Standalone 8-voice Multi-Engine Synth + Sonido FX Rigs.
//!
//! Designed specifically for the R36S physical layout (`D-Pad`, `Y/B/X/A`,
//! `L1/L2/R1/R2`, Left & Right sticks, `Select`, `Start`, `FN`) with zero
//! `"L3/R3"` jargon and an instant Hold-`FN` on-screen button guide.

use handy_proto::DawMetaUpdate;

use crate::input::{Button, InputFrame};
use crate::mode::{
    AccentFamily, AppMode, ArpPatternSpec, ArpVisual, AudioStatus, GuideEntry, ModeOutputs,
    PadTile, ParamBar, RigDescriptor, StageLayout, StickView, SynthAction, ToggleBadge, UiSnapshot,
};
use crate::stick::{LONG_PRESS_SECS, StickBaseMode, StickEngine};

/// Sub-views inside Pocket Sonido (`SELECT` cycles PLAY -> SYNTH -> FX RIG -> ARP -> BITWIG).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SonidoView {
    Play = 0,
    Synth = 1,
    FxRig = 2,
    Arp = 3,
}

#[derive(Debug, Clone, Copy)]
struct PatchMeta {
    name: &'static str,
    engine: &'static str,
    accent: AccentFamily,
    timbre_label: &'static str,
    motion_label: &'static str,
    default_timbre: f32,
    default_motion: f32,
    default_attack: f32,
    default_release: f32,
}

/// Mirrors `sonido_synth::FACTORY_PATCHES` in exact index order (0..12).
const PATCH_METAS: &[PatchMeta] = &[
    PatchMeta { name: "JUNO WARM", engine: "ANALOG", accent: AccentFamily::Wave, timbre_label: "CUTOFF", motion_label: "RESO", default_timbre: 0.56, default_motion: 0.28, default_attack: 28.0, default_release: 520.0 },
    PatchMeta { name: "ACID SQUELCH", engine: "ANALOG", accent: AccentFamily::Heat, timbre_label: "CUTOFF", motion_label: "RESO", default_timbre: 0.34, default_motion: 0.62, default_attack: 2.0, default_release: 140.0 },
    PatchMeta { name: "SUPERSAW", engine: "ANALOG", accent: AccentFamily::Flux, timbre_label: "CUTOFF", motion_label: "RESO", default_timbre: 0.72, default_motion: 0.45, default_attack: 14.0, default_release: 450.0 },
    PatchMeta { name: "SUB VELVET", engine: "ANALOG", accent: AccentFamily::Echo, timbre_label: "CUTOFF", motion_label: "RESO", default_timbre: 0.38, default_motion: 0.18, default_attack: 8.0, default_release: 280.0 },
    PatchMeta { name: "DX GLASS EP", engine: "FM-4OP", accent: AccentFamily::Wave, timbre_label: "FM IDX", motion_label: "SHIMMER", default_timbre: 0.52, default_motion: 0.30, default_attack: 3.0, default_release: 420.0 },
    PatchMeta { name: "IRON BELL", engine: "FM-4OP", accent: AccentFamily::Volt, timbre_label: "FM IDX", motion_label: "DETUNE", default_timbre: 0.65, default_motion: 0.48, default_attack: 1.5, default_release: 900.0 },
    PatchMeta { name: "FM PLUCK BASS", engine: "FM-4OP", accent: AccentFamily::Heat, timbre_label: "FM BITE", motion_label: "TIMBRE", default_timbre: 0.58, default_motion: 0.25, default_attack: 1.5, default_release: 160.0 },
    PatchMeta { name: "VIBRAPHONE", engine: "MODAL", accent: AccentFamily::Volt, timbre_label: "MALLET", motion_label: "RING", default_timbre: 0.48, default_motion: 0.55, default_attack: 2.0, default_release: 600.0 },
    PatchMeta { name: "CRYSTAL BOWL", engine: "MODAL", accent: AccentFamily::Echo, timbre_label: "MALLET", motion_label: "BOW", default_timbre: 0.55, default_motion: 0.42, default_attack: 12.0, default_release: 900.0 },
    PatchMeta { name: "KALIMBA", engine: "MODAL", accent: AccentFamily::Line, timbre_label: "TINE", motion_label: "RING", default_timbre: 0.62, default_motion: 0.45, default_attack: 1.0, default_release: 380.0 },
    PatchMeta { name: "VOCAL MORPH", engine: "WAVETABLE", accent: AccentFamily::Flux, timbre_label: "VOWEL", motion_label: "CUTOFF", default_timbre: 0.35, default_motion: 0.62, default_attack: 85.0, default_release: 650.0 },
    PatchMeta { name: "SILK HARP", engine: "PLUCK", accent: AccentFamily::Line, timbre_label: "BRIGHT", motion_label: "SUSTAIN", default_timbre: 0.68, default_motion: 0.74, default_attack: 1.0, default_release: 320.0 },
];

#[derive(Debug, Clone, Copy)]
struct ScaleDef {
    name: &'static str,
    intervals: [i8; 8],
}

const SCALES: &[ScaleDef] = &[
    ScaleDef { name: "MINOR", intervals: [0, 2, 3, 5, 7, 8, 10, 12] },
    ScaleDef { name: "MAJOR", intervals: [0, 2, 4, 5, 7, 9, 11, 12] },
    ScaleDef { name: "DORIAN", intervals: [0, 2, 3, 5, 7, 9, 10, 12] },
    ScaleDef { name: "PENTA", intervals: [0, 3, 5, 7, 10, 12, 15, 17] },
    ScaleDef { name: "LYDIAN", intervals: [0, 2, 4, 6, 7, 9, 11, 12] },
    ScaleDef { name: "HIRAJOSHI", intervals: [0, 2, 3, 7, 8, 12, 14, 15] },
];

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

const PLAY_PADS: [(Button, &str); 8] = [
    (Button::DpadLeft, "DL"),
    (Button::DpadDown, "DD"),
    (Button::DpadUp, "DU"),
    (Button::DpadRight, "DR"),
    (Button::WestY, "Y"),
    (Button::SouthB, "B"),
    (Button::NorthX, "X"),
    (Button::EastA, "A"),
];

const DIV_LABELS: [&str; 4] = ["1/4", "1/8", "1/8T", "1/16"];

fn euclidean_hit(step: usize, hits: u8, steps: u8) -> bool {
    let s = usize::from(steps.max(1));
    let k = usize::from(hits).min(s);
    if k == 0 {
        return false;
    }
    if k >= s {
        return true;
    }
    ((step % s) * k) % s < k
}

fn rig_accent(name: &str) -> AccentFamily {
    let up = name.to_ascii_uppercase();
    if up.contains("SHIMMER") || up.contains("SPACE") {
        AccentFamily::Echo
    } else if up.contains("FUZZ") || up.contains("AMP") {
        AccentFamily::Heat
    } else if up.contains("GRANULAR") {
        AccentFamily::Flux
    } else if up.contains("HARMONIC") {
        AccentFamily::Wave
    } else if up.contains("DRY") {
        AccentFamily::Line
    } else {
        AccentFamily::Rig
    }
}

pub struct PocketSonidoMode {
    pub view: SonidoView,
    rigs: Vec<RigDescriptor>,
    patch_idx: usize,
    rig_idx: usize,

    // Sticks: Left = Synth Sculpt (Timbre X / Motion Y), Right = FX Rig (Morph X / Energy Y)
    synth_stick: StickEngine,
    fx_stick: StickEngine,

    // Synth tweak state
    attack_ms: f32,
    release_ms: f32,
    scale_idx: usize,
    root_pc: u8,
    octave: i8,
    chord_mode: bool,
    synth_row: usize,

    // FX Rig state
    rig_macros: [f32; 6],
    rig_toggles: [u8; 2],
    rig_bypass: bool,
    fx_selected_slot: usize, // 0..6 = K1..K6, 6 = T1, 7 = T3

    // Arp & Latch state
    arp_enabled: bool,
    chord_latched: bool,
    arp_pattern_idx: usize, // 0=Up, 1=Down, 2=UpDown, 3=Rand, 4=Chord, 5=Euclidean
    euclid_hits: u8,
    euclid_steps: u8,
    arp_div: u8,
    arp_octaves: u8,
    arp_gate: f32,
    arp_swing: f32,
    bpm: f32,
    arp_row: usize,

    // Tap tempo rolling timestamps
    clock_s: f32,
    last_tap_s: f32,

    // Active pad notes so switching scale/octave never sticks notes
    active_pad_notes: [Vec<u8>; 8],
    // Per-note hold count across all pads: overlapping chords share notes, so a
    // note only starts on its first holder and only stops when its last holder lets go.
    note_refs: [u8; 128],
    initialized: bool,
    last_event: String,
}

impl PocketSonidoMode {
    pub fn new(rigs: Vec<RigDescriptor>) -> Self {
        let rigs = if rigs.is_empty() {
            Self::default_rigs()
        } else {
            rigs
        };
        let p0 = PATCH_METAS[0];
        let mut synth_stick = StickEngine::new(StickBaseMode::Nudge);
        synth_stick.sync_from_host(Some(p0.default_timbre), Some(p0.default_motion));
        let mut fx_stick = StickEngine::new(StickBaseMode::Nudge);
        fx_stick.sync_from_host(Some(0.25), Some(0.55));

        Self {
            view: SonidoView::Play,
            rigs,
            patch_idx: 0,
            rig_idx: 0,
            synth_stick,
            fx_stick,
            attack_ms: p0.default_attack,
            release_ms: p0.default_release,
            scale_idx: 0,
            root_pc: 0,
            octave: 4,
            chord_mode: true,
            synth_row: 0,
            rig_macros: [0.5; 6],
            rig_toggles: [1, 1],
            rig_bypass: false,
            fx_selected_slot: 3,
            arp_enabled: false,
            chord_latched: false,
            arp_pattern_idx: 5, // Euclidean ready to groove right away!
            euclid_hits: 5,
            euclid_steps: 8,
            arp_div: 1, // 1/8
            arp_octaves: 2,
            arp_gate: 0.65,
            arp_swing: 0.08,
            bpm: 112.0,
            arp_row: 0,
            clock_s: 0.0,
            last_tap_s: -10.0,
            active_pad_notes: std::array::from_fn(|_| Vec::new()),
            note_refs: [0; 128],
            initialized: false,
            last_event: "PRESS ANY PAD TO PLAY  |  HOLD FN FOR GUIDE".into(),
        }
    }

    fn default_rigs() -> Vec<RigDescriptor> {
        ["SHIMMER CATHEDRAL", "FUZZ LAB", "SPACE ECHO", "DRY (DIRECT)"]
            .iter()
            .map(|&name| RigDescriptor {
                name: name.into(),
                is_dry: name.starts_with("DRY"),
                effect_ids: Vec::new(),
                macro_names: [
                    "INPUT".into(),
                    "MORPH".into(),
                    "MASTER".into(),
                    "MACRO 4".into(),
                    "MACRO 5".into(),
                    "MACRO 6".into(),
                ],
                toggle_names: ["T1".into(), "T3".into()],
                toggle_labels: [
                    ["UP".into(), "MID".into(), "DN".into()],
                    ["UP".into(), "MID".into(), "DN".into()],
                ],
            })
            .collect()
    }

    fn current_patch(&self) -> PatchMeta {
        PATCH_METAS[self.patch_idx]
    }

    fn current_rig(&self) -> &RigDescriptor {
        &self.rigs[self.rig_idx]
    }

    fn arp_pattern(&self) -> ArpPatternSpec {
        match self.arp_pattern_idx {
            0 => ArpPatternSpec::Up,
            1 => ArpPatternSpec::Down,
            2 => ArpPatternSpec::UpDown,
            3 => ArpPatternSpec::Random,
            4 => ArpPatternSpec::ChordPulse,
            _ => ArpPatternSpec::Euclidean {
                hits: self.euclid_hits,
                steps: self.euclid_steps,
            },
        }
    }

    fn arp_pattern_name(&self) -> String {
        match self.arp_pattern_idx {
            0 => "UP".into(),
            1 => "DOWN".into(),
            2 => "UP-DOWN".into(),
            3 => "RANDOM".into(),
            4 => "CHORD PULSE".into(),
            _ => format!("EUCLID {}/{}", self.euclid_hits, self.euclid_steps),
        }
    }

    fn note_for_degree(&self, degree: usize) -> u8 {
        let scale = SCALES[self.scale_idx];
        let oct_off = (degree / scale.intervals.len()) as i32 * 12;
        let semi = scale.intervals[degree % scale.intervals.len()] as i32;
        let base = (self.octave as i32 + 1) * 12 + self.root_pc as i32;
        (base + semi + oct_off).clamp(24, 108) as u8
    }

    fn notes_for_pad(&self, pad: usize) -> Vec<u8> {
        if !self.chord_mode {
            return vec![self.note_for_degree(pad)];
        }
        vec![
            self.note_for_degree(pad),
            self.note_for_degree(pad + 2),
            self.note_for_degree(pad + 4),
        ]
    }

    fn pad_label(&self, pad: usize) -> String {
        let root = self.note_for_degree(pad);
        let name = NOTE_NAMES[(root % 12) as usize];
        if !self.chord_mode {
            return format!("{name}{}", (root / 12) as i32 - 1);
        }
        let n1 = self.note_for_degree(pad + 2) as i32 - root as i32;
        let n2 = self.note_for_degree(pad + 4) as i32 - root as i32;
        let q = match (n1, n2) {
            (4, 7) => "MAJ",
            (3, 7) => "MIN",
            (3, 6) => "DIM",
            (4, 8) => "AUG",
            (5, 7) => "SUS4",
            (2, 7) => "SUS2",
            _ => "5",
        };
        format!("{name}{q}")
    }

    /// Start a pad's notes, emitting `KeyDown` only for notes no other pad is already holding.
    fn press_slot(&mut self, slot: usize, notes: Vec<u8>, out: &mut ModeOutputs) {
        self.release_slot(slot, out);
        for &n in &notes {
            let r = &mut self.note_refs[usize::from(n & 0x7F)];
            if *r == 0 {
                out.synth_actions.push(SynthAction::KeyDown(n, 108));
            }
            *r = r.saturating_add(1);
        }
        self.active_pad_notes[slot] = notes;
    }

    /// Release a pad's notes, emitting `KeyUp` only when no other pad still holds them.
    fn release_slot(&mut self, slot: usize, out: &mut ModeOutputs) {
        let notes = std::mem::take(&mut self.active_pad_notes[slot]);
        for n in notes {
            let r = &mut self.note_refs[usize::from(n & 0x7F)];
            if *r > 0 {
                *r -= 1;
                if *r == 0 {
                    out.synth_actions.push(SynthAction::KeyUp(n));
                }
            }
        }
    }

    fn release_held_pads(&mut self, out: &mut ModeOutputs) {
        for slot in 0..self.active_pad_notes.len() {
            self.release_slot(slot, out);
        }
    }

    fn select_patch(&mut self, idx: usize, out: &mut ModeOutputs) {
        self.patch_idx = idx % PATCH_METAS.len();
        let p = self.current_patch();
        self.attack_ms = p.default_attack;
        self.release_ms = p.default_release;
        self.synth_stick.clear_loop();
        self.synth_stick
            .sync_from_host(Some(p.default_timbre), Some(p.default_motion));
        out.synth_actions.push(SynthAction::SelectPatch(self.patch_idx));
        self.last_event = format!("SYNTH: {} ({})", p.name, p.engine);
    }

    fn select_rig(&mut self, idx: usize, out: &mut ModeOutputs) {
        self.rig_idx = idx % self.rigs.len();
        self.rig_macros = [0.5; 6];
        self.rig_toggles = [1, 1];
        self.rig_bypass = false;
        self.fx_stick.clear_loop();
        self.fx_stick.sync_from_host(Some(0.25), Some(0.55));
        out.synth_actions.push(SynthAction::SelectRig(self.rig_idx));
        out.synth_actions.push(SynthAction::SetRigMorph(0.25));
        self.last_event = format!("FX RIG: {}", self.current_rig().name);
    }

    fn handle_tap_tempo(&mut self, out: &mut ModeOutputs) {
        let gap = self.clock_s - self.last_tap_s;
        self.last_tap_s = self.clock_s;
        if (0.25..=1.6).contains(&gap) {
            let tapped = (60.0 / gap).clamp(45.0, 220.0);
            self.bpm = (self.bpm * 0.35 + tapped * 0.65).round();
            out.synth_actions.push(SynthAction::SetBpm(self.bpm));
            self.last_event = format!("TAP TEMPO: {:.0} BPM", self.bpm);
        } else {
            self.last_event = "TAP R1+A AGAIN FOR TEMPO".into();
        }
    }

    fn emit_initial_sync(&mut self, out: &mut ModeOutputs) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        out.synth_actions.push(SynthAction::SelectPatch(self.patch_idx));
        out.synth_actions.push(SynthAction::SetBpm(self.bpm));
        out.synth_actions.push(SynthAction::SetArpPattern(self.arp_pattern()));
        out.synth_actions.push(SynthAction::SetArpDivision(self.arp_div));
        out.synth_actions.push(SynthAction::SetArpOctaves(self.arp_octaves));
        out.synth_actions.push(SynthAction::SetArpGate(self.arp_gate));
        out.synth_actions.push(SynthAction::SetArpSwing(self.arp_swing));
        out.synth_actions.push(SynthAction::SetRigMorph(self.fx_stick.x));
    }

    fn update_sticks(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);

        // Optional stick-press gesture loop (never required!)
        if fn_held && input.pressed(Button::L3) {
            self.synth_stick.toggle_base_mode();
        }
        if fn_held && input.pressed(Button::R3) {
            self.fx_stick.toggle_base_mode();
        }

        let l_changed = self.synth_stick.update(
            input.raw.left_x,
            input.raw.left_y,
            dt,
            !fn_held && input.just_tapped(Button::L3, LONG_PRESS_SECS),
            !fn_held && input.is_double_tap(Button::L3, LONG_PRESS_SECS, 0.32),
            !fn_held && input.just_long_pressed(Button::L3, LONG_PRESS_SECS),
            input.released(Button::L3),
            false,
        );
        let r_changed = self.fx_stick.update(
            input.raw.right_x,
            input.raw.right_y,
            dt,
            !fn_held && input.just_tapped(Button::R3, LONG_PRESS_SECS),
            !fn_held && input.is_double_tap(Button::R3, LONG_PRESS_SECS, 0.32),
            !fn_held && input.just_long_pressed(Button::R3, LONG_PRESS_SECS),
            input.released(Button::R3),
            false,
        );

        match self.view {
            SonidoView::Play => {
                if l_changed {
                    out.synth_actions.push(SynthAction::SetTimbre(self.synth_stick.x));
                    out.synth_actions.push(SynthAction::SetMotion(self.synth_stick.y));
                }
                if r_changed {
                    out.synth_actions.push(SynthAction::SetRigMorph(self.fx_stick.x));
                    // Right Stick Y drives the rig's musical K4/K5/K6 energy macros together.
                    let e = self.fx_stick.y;
                    self.rig_macros[3] = e;
                    self.rig_macros[4] = (0.3 + 0.7 * e).min(1.0);
                    self.rig_macros[5] = e;
                    out.synth_actions.push(SynthAction::SetRigMacro(3, self.rig_macros[3]));
                    out.synth_actions.push(SynthAction::SetRigMacro(4, self.rig_macros[4]));
                    out.synth_actions.push(SynthAction::SetRigMacro(5, self.rig_macros[5]));
                }
            }
            SonidoView::Synth => {
                if l_changed {
                    out.synth_actions.push(SynthAction::SetTimbre(self.synth_stick.x));
                    out.synth_actions.push(SynthAction::SetMotion(self.synth_stick.y));
                }
                if r_changed {
                    // Right stick X = Attack (1..800 ms exp), Y = Release (30..2500 ms exp)
                    self.attack_ms = 1.0 * 800.0f32.powf(self.fx_stick.x);
                    self.release_ms = 30.0 * 83.0f32.powf(self.fx_stick.y);
                    out.synth_actions.push(SynthAction::SetAttackMs(self.attack_ms));
                    out.synth_actions.push(SynthAction::SetReleaseMs(self.release_ms));
                }
            }
            SonidoView::FxRig => {
                if l_changed {
                    self.rig_macros[3] = self.synth_stick.x;
                    self.rig_macros[4] = self.synth_stick.y;
                    out.synth_actions.push(SynthAction::SetRigMacro(3, self.rig_macros[3]));
                    out.synth_actions.push(SynthAction::SetRigMacro(4, self.rig_macros[4]));
                }
                if r_changed {
                    out.synth_actions.push(SynthAction::SetRigMorph(self.fx_stick.x));
                    self.rig_macros[5] = self.fx_stick.y;
                    out.synth_actions.push(SynthAction::SetRigMacro(5, self.rig_macros[5]));
                }
            }
            SonidoView::Arp => {
                if l_changed {
                    self.arp_gate = 0.12 + 0.80 * self.synth_stick.x;
                    self.arp_swing = 0.45 * self.synth_stick.y;
                    out.synth_actions.push(SynthAction::SetArpGate(self.arp_gate));
                    out.synth_actions.push(SynthAction::SetArpSwing(self.arp_swing));
                }
                if r_changed {
                    out.synth_actions.push(SynthAction::SetRigMorph(self.fx_stick.x));
                    let e = self.fx_stick.y;
                    self.rig_macros[3] = e;
                    self.rig_macros[5] = e;
                    out.synth_actions.push(SynthAction::SetRigMacro(3, e));
                    out.synth_actions.push(SynthAction::SetRigMacro(5, e));
                }
            }
        }
    }

    fn tick_play_view(&mut self, input: &InputFrame, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);
        let l1 = input.down(Button::L1);
        let r1 = input.down(Button::R1);

        // L2 = Arp ON/OFF, R2 = Chord HOLD/LATCH ON/OFF
        if !fn_held && input.pressed(Button::L2) {
            self.arp_enabled = !self.arp_enabled;
            out.synth_actions.push(SynthAction::SetArpEnabled(self.arp_enabled));
            self.last_event = if self.arp_enabled {
                format!("ARP ON — {} @ {:.0} BPM", self.arp_pattern_name(), self.bpm)
            } else {
                "ARP OFF — DIRECT PLAY".into()
            };
        }
        if !fn_held && input.pressed(Button::R2) {
            self.chord_latched = !self.chord_latched;
            out.synth_actions.push(SynthAction::SetLatch(self.chord_latched));
            self.last_event = if self.chord_latched {
                "CHORD HOLD ON — HANDS FREE TO SCULPT!".into()
            } else {
                "CHORD HOLD OFF".into()
            };
        }

        // L1 held = Synth Shift (zero menu diving!)
        if l1 && !fn_held {
            if input.pressed(Button::DpadLeft) {
                let next = (self.patch_idx + PATCH_METAS.len() - 1) % PATCH_METAS.len();
                self.select_patch(next, out);
            } else if input.pressed(Button::DpadRight) {
                let next = (self.patch_idx + 1) % PATCH_METAS.len();
                self.select_patch(next, out);
            } else if input.pressed(Button::DpadUp) {
                self.release_held_pads(out);
                self.octave = (self.octave + 1).clamp(2, 6);
                self.last_event = format!("OCTAVE: {}", self.octave);
            } else if input.pressed(Button::DpadDown) {
                self.release_held_pads(out);
                self.octave = (self.octave - 1).clamp(2, 6);
                self.last_event = format!("OCTAVE: {}", self.octave);
            } else if input.pressed(Button::WestY) {
                self.release_held_pads(out);
                self.chord_mode = !self.chord_mode;
                self.last_event = if self.chord_mode { "CHORD MODE" } else { "SINGLE NOTE MODE" }.into();
            } else if input.pressed(Button::NorthX) {
                self.release_held_pads(out);
                self.scale_idx = (self.scale_idx + 1) % SCALES.len();
                self.last_event = format!("SCALE: {}", SCALES[self.scale_idx].name);
            } else if input.pressed(Button::SouthB) {
                self.release_held_pads(out);
                self.root_pc = (self.root_pc + 11) % 12;
                self.last_event = format!("ROOT: {}", NOTE_NAMES[self.root_pc as usize]);
            } else if input.pressed(Button::EastA) {
                self.release_held_pads(out);
                self.root_pc = (self.root_pc + 1) % 12;
                self.last_event = format!("ROOT: {}", NOTE_NAMES[self.root_pc as usize]);
            }
            return;
        }

        // R1 held = FX Rig Shift
        if r1 && !fn_held {
            if input.pressed(Button::DpadLeft) {
                let next = (self.rig_idx + self.rigs.len() - 1) % self.rigs.len();
                self.select_rig(next, out);
            } else if input.pressed(Button::DpadRight) {
                let next = (self.rig_idx + 1) % self.rigs.len();
                self.select_rig(next, out);
            } else if input.pressed(Button::DpadUp) {
                self.bpm = (self.bpm + 5.0).clamp(45.0, 220.0);
                out.synth_actions.push(SynthAction::SetBpm(self.bpm));
                self.last_event = format!("TEMPO: {:.0} BPM", self.bpm);
            } else if input.pressed(Button::DpadDown) {
                self.bpm = (self.bpm - 5.0).clamp(45.0, 220.0);
                out.synth_actions.push(SynthAction::SetBpm(self.bpm));
                self.last_event = format!("TEMPO: {:.0} BPM", self.bpm);
            } else if input.pressed(Button::WestY) {
                self.rig_toggles[0] = (self.rig_toggles[0] + 1) % 3;
                out.synth_actions.push(SynthAction::SetRigToggle(0, self.rig_toggles[0]));
                let r = self.current_rig();
                self.last_event = format!(
                    "{}: {}",
                    r.toggle_names[0],
                    r.toggle_labels[0][usize::from(self.rig_toggles[0])]
                );
            } else if input.pressed(Button::NorthX) {
                self.rig_toggles[1] = (self.rig_toggles[1] + 1) % 3;
                out.synth_actions.push(SynthAction::SetRigToggle(1, self.rig_toggles[1]));
                let r = self.current_rig();
                self.last_event = format!(
                    "{}: {}",
                    r.toggle_names[1],
                    r.toggle_labels[1][usize::from(self.rig_toggles[1])]
                );
            } else if input.pressed(Button::SouthB) {
                self.rig_bypass = !self.rig_bypass;
                out.synth_actions.push(SynthAction::SetRigBypass(self.rig_bypass));
                self.last_event = if self.rig_bypass { "FX BYPASSED (DRY)" } else { "FX ACTIVE" }.into();
            } else if input.pressed(Button::EastA) {
                self.handle_tap_tempo(out);
            }
            return;
        }

        // Playable 8 pads (D-Pad + Y/B/X/A); releases are handled globally in `tick`.
        for (idx, (btn, _)) in PLAY_PADS.iter().enumerate() {
            if !fn_held && input.pressed(*btn) {
                let notes = self.notes_for_pad(idx);
                self.press_slot(idx, notes, out);
                self.last_event = format!("PLAY {}", self.pad_label(idx));
            }
        }
    }

    fn tick_synth_view(&mut self, input: &InputFrame, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);
        if fn_held {
            return;
        }
        // L1/R1 always jump synth patches cleanly here
        if input.pressed(Button::L1) {
            let next = (self.patch_idx + PATCH_METAS.len() - 1) % PATCH_METAS.len();
            self.select_patch(next, out);
        } else if input.pressed(Button::R1) {
            let next = (self.patch_idx + 1) % PATCH_METAS.len();
            self.select_patch(next, out);
        }
        if input.pressed(Button::L2) {
            self.arp_enabled = !self.arp_enabled;
            out.synth_actions.push(SynthAction::SetArpEnabled(self.arp_enabled));
        }
        if input.pressed(Button::R2) {
            self.chord_latched = !self.chord_latched;
            out.synth_actions.push(SynthAction::SetLatch(self.chord_latched));
        }

        // D-pad up/down picks parameter row; left/right adjusts it
        if input.pressed(Button::DpadUp) {
            self.synth_row = (self.synth_row + 5) % 6;
        } else if input.pressed(Button::DpadDown) {
            self.synth_row = (self.synth_row + 1) % 6;
        }
        let step = if input.pressed(Button::DpadRight) {
            1i32
        } else if input.pressed(Button::DpadLeft) {
            -1i32
        } else {
            0
        };
        if step != 0 {
            match self.synth_row {
                0 => {
                    let n = PATCH_METAS.len() as i32;
                    let idx = (self.patch_idx as i32 + step).rem_euclid(n) as usize;
                    self.select_patch(idx, out);
                }
                1 => {
                    self.attack_ms = (self.attack_ms * if step > 0 { 1.35 } else { 0.74 }).clamp(1.0, 1500.0);
                    out.synth_actions.push(SynthAction::SetAttackMs(self.attack_ms));
                }
                2 => {
                    self.release_ms = (self.release_ms * if step > 0 { 1.35 } else { 0.74 }).clamp(20.0, 3000.0);
                    out.synth_actions.push(SynthAction::SetReleaseMs(self.release_ms));
                }
                3 => {
                    self.release_held_pads(out);
                    let n = SCALES.len() as i32;
                    self.scale_idx = (self.scale_idx as i32 + step).rem_euclid(n) as usize;
                }
                4 => {
                    self.release_held_pads(out);
                    self.root_pc = (self.root_pc as i32 + step).rem_euclid(12) as u8;
                }
                _ => {
                    self.release_held_pads(out);
                    self.octave = (self.octave + step as i8).clamp(2, 6);
                }
            }
        }

        // Face buttons audition chords live while tweaking!
        for (i, btn) in [Button::WestY, Button::SouthB, Button::NorthX, Button::EastA]
            .iter()
            .enumerate()
        {
            // Slot i + 4 == this button's PLAY_PADS index (Y=4, B=5, X=6, A=7).
            if input.pressed(*btn) {
                let notes = self.notes_for_pad(i);
                self.press_slot(i + 4, notes, out);
            }
        }
    }

    fn tick_fx_rig_view(&mut self, input: &InputFrame, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);
        if fn_held {
            return;
        }
        // L1/R1 browse FX Rigs directly!
        if input.pressed(Button::L1) {
            let next = (self.rig_idx + self.rigs.len() - 1) % self.rigs.len();
            self.select_rig(next, out);
        } else if input.pressed(Button::R1) {
            let next = (self.rig_idx + 1) % self.rigs.len();
            self.select_rig(next, out);
        }
        if input.pressed(Button::L2) {
            self.rig_bypass = !self.rig_bypass;
            out.synth_actions.push(SynthAction::SetRigBypass(self.rig_bypass));
            self.last_event = if self.rig_bypass { "FX BYPASSED" } else { "FX ACTIVE" }.into();
        }
        if input.pressed(Button::R2) {
            self.handle_tap_tempo(out);
        }

        // D-Pad L/R selects macro K1..K6 or T1/T3; U/D adjusts it
        if input.pressed(Button::DpadLeft) {
            self.fx_selected_slot = (self.fx_selected_slot + 7) % 8;
        } else if input.pressed(Button::DpadRight) {
            self.fx_selected_slot = (self.fx_selected_slot + 1) % 8;
        }
        let delta = if input.pressed(Button::DpadUp) {
            1i32
        } else if input.pressed(Button::DpadDown) {
            -1i32
        } else {
            0
        };
        if delta != 0 {
            if self.fx_selected_slot < 6 {
                let k = self.fx_selected_slot;
                self.rig_macros[k] = (self.rig_macros[k] + delta as f32 * 0.08).clamp(0.0, 1.0);
                out.synth_actions.push(SynthAction::SetRigMacro(k, self.rig_macros[k]));
                self.last_event = format!(
                    "{}: {:.0}%",
                    self.current_rig().macro_names[k],
                    self.rig_macros[k] * 100.0
                );
            } else {
                let t = self.fx_selected_slot - 6;
                self.rig_toggles[t] = (self.rig_toggles[t] as i32 + delta).rem_euclid(3) as u8;
                out.synth_actions.push(SynthAction::SetRigToggle(t, self.rig_toggles[t]));
                let r = self.current_rig();
                self.last_event = format!(
                    "{}: {}",
                    r.toggle_names[t],
                    r.toggle_labels[t][usize::from(self.rig_toggles[t])]
                );
            }
        }

        // Y/X flip T1 & T3 directly; B/A audition root & fifth chords!
        if input.pressed(Button::WestY) {
            self.rig_toggles[0] = (self.rig_toggles[0] + 1) % 3;
            out.synth_actions.push(SynthAction::SetRigToggle(0, self.rig_toggles[0]));
        }
        if input.pressed(Button::NorthX) {
            self.rig_toggles[1] = (self.rig_toggles[1] + 1) % 3;
            out.synth_actions.push(SynthAction::SetRigToggle(1, self.rig_toggles[1]));
        }
        // Slots match PLAY_PADS indices (B=5, A=7) so the global release path finds them.
        for (slot, btn, deg) in [(5usize, Button::SouthB, 0usize), (7usize, Button::EastA, 4usize)] {
            if input.pressed(btn) {
                let notes = self.notes_for_pad(deg);
                self.press_slot(slot, notes, out);
            }
        }
    }

    fn tick_arp_view(&mut self, input: &InputFrame, out: &mut ModeOutputs) {
        let fn_held = input.down(Button::Fn);
        if fn_held {
            return;
        }
        if input.pressed(Button::L2) {
            self.arp_enabled = !self.arp_enabled;
            out.synth_actions.push(SynthAction::SetArpEnabled(self.arp_enabled));
        }
        if input.pressed(Button::R2) {
            self.chord_latched = !self.chord_latched;
            out.synth_actions.push(SynthAction::SetLatch(self.chord_latched));
        }
        if input.pressed(Button::L1) {
            self.arp_octaves = if self.arp_octaves <= 1 { 3 } else { self.arp_octaves - 1 };
            out.synth_actions.push(SynthAction::SetArpOctaves(self.arp_octaves));
        }
        if input.pressed(Button::R1) {
            self.arp_div = (self.arp_div + 1) % 4;
            out.synth_actions.push(SynthAction::SetArpDivision(self.arp_div));
        }

        if input.pressed(Button::DpadUp) {
            self.arp_row = (self.arp_row + 5) % 6;
        } else if input.pressed(Button::DpadDown) {
            self.arp_row = (self.arp_row + 1) % 6;
        }
        let step = if input.pressed(Button::DpadRight) {
            1i32
        } else if input.pressed(Button::DpadLeft) {
            -1i32
        } else {
            0
        };
        if step != 0 {
            match self.arp_row {
                0 => {
                    self.arp_pattern_idx = (self.arp_pattern_idx as i32 + step).rem_euclid(6) as usize;
                    out.synth_actions.push(SynthAction::SetArpPattern(self.arp_pattern()));
                }
                1 => {
                    self.euclid_hits = (self.euclid_hits as i32 + step).clamp(1, self.euclid_steps as i32) as u8;
                    self.arp_pattern_idx = 5;
                    out.synth_actions.push(SynthAction::SetArpPattern(self.arp_pattern()));
                }
                2 => {
                    self.euclid_steps = (self.euclid_steps as i32 + step).clamp(2, 16) as u8;
                    self.euclid_hits = self.euclid_hits.min(self.euclid_steps);
                    self.arp_pattern_idx = 5;
                    out.synth_actions.push(SynthAction::SetArpPattern(self.arp_pattern()));
                }
                3 => {
                    self.bpm = (self.bpm + step as f32 * 4.0).clamp(45.0, 220.0);
                    out.synth_actions.push(SynthAction::SetBpm(self.bpm));
                }
                4 => {
                    self.arp_div = (self.arp_div as i32 + step).rem_euclid(4) as u8;
                    out.synth_actions.push(SynthAction::SetArpDivision(self.arp_div));
                }
                _ => {
                    self.arp_octaves = (self.arp_octaves as i32 + step).clamp(1, 3) as u8;
                    out.synth_actions.push(SynthAction::SetArpOctaves(self.arp_octaves));
                }
            }
        }

        // Face buttons feed chords into the running arp!
        for (i, btn) in [Button::WestY, Button::SouthB, Button::NorthX, Button::EastA]
            .iter()
            .enumerate()
        {
            // Slot i + 4 == this button's PLAY_PADS index (Y=4, B=5, X=6, A=7).
            if input.pressed(*btn) {
                let notes = self.notes_for_pad(i);
                self.press_slot(i + 4, notes, out);
            }
        }
    }

    fn guide_for_view(&self) -> Vec<GuideEntry> {
        let mut g = match self.view {
            SonidoView::Play => vec![
                GuideEntry { control: "DPAD + ABXY".into(), action: "PLAY 8 SCALE CHORDS / NOTES".into() },
                GuideEntry { control: "LEFT STICK".into(), action: "SCULPT SYNTH TIMBRE & MOTION".into() },
                GuideEntry { control: "RIGHT STICK".into(), action: "MORPH FX RIG A<->B & ENERGY".into() },
                GuideEntry { control: "L2 / R2".into(), action: "ARP ON-OFF / CHORD HOLD LATCH".into() },
                GuideEntry { control: "L1 + DPAD".into(), action: "PREV-NEXT SYNTH PATCH & OCTAVE".into() },
                GuideEntry { control: "L1 + ABXY".into(), action: "CHORD MODE / SCALE / ROOT NOTE".into() },
                GuideEntry { control: "R1 + DPAD".into(), action: "PREV-NEXT FX RIG & BPM".into() },
                GuideEntry { control: "R1 + ABXY".into(), action: "T1/T3 TOGGLES / BYPASS / TAP TEMPO".into() },
            ],
            SonidoView::Synth => vec![
                GuideEntry { control: "L1 / R1".into(), action: "PREV / NEXT SYNTH PATCH (12)".into() },
                GuideEntry { control: "DPAD".into(), action: "SELECT & ADJUST SYNTH PARAM".into() },
                GuideEntry { control: "LEFT STICK".into(), action: "TIMBRE (X) & MOTION (Y)".into() },
                GuideEntry { control: "RIGHT STICK".into(), action: "ATTACK (X) & RELEASE (Y)".into() },
                GuideEntry { control: "A B X Y".into(), action: "AUDITION CHORDS LIVE".into() },
                GuideEntry { control: "L2 / R2".into(), action: "ARP ON-OFF / CHORD HOLD".into() },
            ],
            SonidoView::FxRig => vec![
                GuideEntry { control: "L1 / R1".into(), action: "PREV / NEXT SONIDO FX RIG".into() },
                GuideEntry { control: "DPAD".into(), action: "PICK & DIAL K1-K6 / T1 / T3".into() },
                GuideEntry { control: "LEFT STICK".into(), action: "RIG MACROS K4 (X) & K5 (Y)".into() },
                GuideEntry { control: "RIGHT STICK".into(), action: "A<->B MORPH (X) & K6 (Y)".into() },
                GuideEntry { control: "Y / X".into(), action: "FLIP T1 / T3 3-WAY TOGGLES".into() },
                GuideEntry { control: "B / A  |  L2".into(), action: "AUDITION CHORDS  |  FX BYPASS".into() },
            ],
            SonidoView::Arp => vec![
                GuideEntry { control: "L2 / R2".into(), action: "ARP ON-OFF / CHORD HOLD LATCH".into() },
                GuideEntry { control: "DPAD".into(), action: "PATTERN / HITS / STEPS / BPM".into() },
                GuideEntry { control: "L1 / R1".into(), action: "OCTAVE SPAN / TIME DIVISION".into() },
                GuideEntry { control: "LEFT STICK".into(), action: "GATE LENGTH (X) & SWING (Y)".into() },
                GuideEntry { control: "RIGHT STICK".into(), action: "FX RIG MORPH (X) & ENERGY (Y)".into() },
                GuideEntry { control: "A B X Y".into(), action: "FEED CHORDS INTO ARP".into() },
            ],
        };
        g.push(GuideEntry {
            control: "SEL / START".into(),
            action: "NEXT VIEW / MODE PICKER DRAWER".into(),
        });
        g.push(GuideEntry {
            control: "FN+U/D | FN+ST".into(),
            action: "BRIGHTNESS | EXIT TO PORTS".into(),
        });
        g
    }
}

impl AppMode for PocketSonidoMode {
    fn id(&self) -> &'static str {
        "sonido"
    }

    fn title(&self) -> &'static str {
        "SONIDO"
    }

    fn release_inputs(&mut self, out: &mut ModeOutputs) {
        self.release_held_pads(out);
    }

    fn select_subview(&mut self, index: usize) {
        self.view = match index {
            0 => SonidoView::Play,
            1 => SonidoView::Synth,
            2 => SonidoView::FxRig,
            _ => SonidoView::Arp,
        };
    }

    fn tick(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs) {
        self.clock_s += dt;
        self.emit_initial_sync(out);

        // Pad releases are processed first, in every view, regardless of L1/R1/FN shift
        // state, so a note can never be orphaned by an early return below.
        for (idx, (btn, _)) in PLAY_PADS.iter().enumerate() {
            if input.released(*btn) {
                self.release_slot(idx, out);
            }
        }

        let fn_held = input.down(Button::Fn);

        // FN + Select = Panic (all notes off + clear clip + clear loops)
        if fn_held && input.pressed(Button::Select) {
            self.release_held_pads(out);
            self.chord_latched = false;
            self.arp_enabled = false;
            self.synth_stick.clear_loop();
            self.fx_stick.clear_loop();
            out.synth_actions.push(SynthAction::SetLatch(false));
            out.synth_actions.push(SynthAction::SetArpEnabled(false));
            out.synth_actions.push(SynthAction::AllNotesOff);
            out.synth_actions.push(SynthAction::ClearClip);
            self.last_event = "ALL NOTES OFF".into();
            return;
        }

        // SELECT cycles PLAY -> SYNTH -> FX RIG -> ARP -> BITWIG MIDI
        if !fn_held && input.pressed(Button::Select) {
            self.release_held_pads(out);
            match self.view {
                SonidoView::Play => self.view = SonidoView::Synth,
                SonidoView::Synth => self.view = SonidoView::FxRig,
                SonidoView::FxRig => self.view = SonidoView::Arp,
                SonidoView::Arp => {
                    self.view = SonidoView::Play;
                    out.cycle_app_mode = true;
                }
            }
            return;
        }

        self.update_sticks(input, dt, out);

        match self.view {
            SonidoView::Play => self.tick_play_view(input, out),
            SonidoView::Synth => self.tick_synth_view(input, out),
            SonidoView::FxRig => self.tick_fx_rig_view(input, out),
            SonidoView::Arp => self.tick_arp_view(input, out),
        }
    }

    fn on_daw_meta(&mut self, _meta: &DawMetaUpdate) {}

    fn view_model(&self) -> UiSnapshot {
        let patch = self.current_patch();
        let rig = self.current_rig();
        let r_accent = rig_accent(&rig.name);
        let scale_str = format!(
            "{} {} OCT{} {}",
            NOTE_NAMES[self.root_pc as usize],
            SCALES[self.scale_idx].name,
            self.octave,
            if self.chord_mode { "CHORD" } else { "NOTE" }
        );

        let left_stick = StickView {
            title: match self.view {
                SonidoView::FxRig => "RIG K4/K5".into(),
                SonidoView::Arp => "GATE / SWING".into(),
                _ => format!("SYNTH: {}", patch.engine),
            },
            x_label: match self.view {
                SonidoView::FxRig => rig.macro_names[3].clone(),
                SonidoView::Arp => "GATE".into(),
                _ => patch.timbre_label.into(),
            },
            y_label: match self.view {
                SonidoView::FxRig => rig.macro_names[4].clone(),
                SonidoView::Arp => "SWING".into(),
                _ => patch.motion_label.into(),
            },
            x_display: match self.view {
                SonidoView::Arp => format!("{:.0}%", self.arp_gate * 100.0),
                _ => format!("{:.0}%", self.synth_stick.x * 100.0),
            },
            y_display: match self.view {
                SonidoView::Arp => format!("{:.0}%", self.arp_swing * 100.0),
                _ => format!("{:.0}%", self.synth_stick.y * 100.0),
            },
            x: self.synth_stick.x,
            y: self.synth_stick.y,
            base_mode: self.synth_stick.base_mode,
            state: self.synth_stick.state,
            accent: patch.accent,
            shifted: false,
            loop_speed: self.synth_stick.loop_speed,
            trail: self.synth_stick.trail().iter().copied().collect(),
            loop_orbit: self.synth_stick.loop_points().to_vec(),
        };

        let right_stick = StickView {
            title: match self.view {
                SonidoView::Synth => "AMP ENV".into(),
                _ => format!("FX: {}", rig.name),
            },
            x_label: match self.view {
                SonidoView::Synth => "ATTACK".into(),
                _ => "A<->B MORPH".into(),
            },
            y_label: match self.view {
                SonidoView::Synth => "RELEASE".into(),
                SonidoView::FxRig => rig.macro_names[5].clone(),
                _ => "FX ENERGY".into(),
            },
            x_display: match self.view {
                SonidoView::Synth => format!("{:.0}MS", self.attack_ms),
                _ => format!("{:.0}%", self.fx_stick.x * 100.0),
            },
            y_display: match self.view {
                SonidoView::Synth => format!("{:.0}MS", self.release_ms),
                _ => format!("{:.0}%", self.fx_stick.y * 100.0),
            },
            x: self.fx_stick.x,
            y: self.fx_stick.y,
            base_mode: self.fx_stick.base_mode,
            state: self.fx_stick.state,
            accent: r_accent,
            shifted: false,
            loop_speed: self.fx_stick.loop_speed,
            trail: self.fx_stick.trail().iter().copied().collect(),
            loop_orbit: self.fx_stick.loop_points().to_vec(),
        };

        let tiles: Vec<PadTile> = PLAY_PADS
            .iter()
            .enumerate()
            .map(|(i, (_, hint))| PadTile {
                button_hint: (*hint).into(),
                label: self.pad_label(i),
                sublabel: format!("DEG {}", i + 1),
                active: !self.active_pad_notes[i].is_empty(),
                latched: self.chord_latched && !self.active_pad_notes[i].is_empty(),
                accent: if i < 4 { patch.accent } else { r_accent },
            })
            .collect();

        let params: Vec<ParamBar> = match self.view {
            SonidoView::Synth => vec![
                ParamBar {
                    label: "PATCH".into(),
                    value: (self.patch_idx as f32 + 1.0) / PATCH_METAS.len() as f32,
                    display: format!("{:02} {}", self.patch_idx + 1, patch.name),
                    active: self.synth_row == 0,
                    accent: patch.accent,
                },
                ParamBar {
                    label: "ATTACK".into(),
                    value: (self.attack_ms / 1500.0).sqrt().clamp(0.0, 1.0),
                    display: format!("{:.0} MS", self.attack_ms),
                    active: self.synth_row == 1,
                    accent: AccentFamily::Wave,
                },
                ParamBar {
                    label: "RELEASE".into(),
                    value: (self.release_ms / 3000.0).sqrt().clamp(0.0, 1.0),
                    display: format!("{:.0} MS", self.release_ms),
                    active: self.synth_row == 2,
                    accent: AccentFamily::Wave,
                },
                ParamBar {
                    label: "SCALE".into(),
                    value: (self.scale_idx as f32 + 1.0) / SCALES.len() as f32,
                    display: SCALES[self.scale_idx].name.into(),
                    active: self.synth_row == 3,
                    accent: AccentFamily::Echo,
                },
                ParamBar {
                    label: "ROOT".into(),
                    value: self.root_pc as f32 / 11.0,
                    display: NOTE_NAMES[self.root_pc as usize].into(),
                    active: self.synth_row == 4,
                    accent: AccentFamily::Echo,
                },
                ParamBar {
                    label: "OCTAVE".into(),
                    value: (self.octave - 2) as f32 / 4.0,
                    display: format!("OCT {}", self.octave),
                    active: self.synth_row == 5,
                    accent: AccentFamily::Volt,
                },
            ],
            _ => (0..6)
                .map(|k| ParamBar {
                    label: rig.macro_names[k].clone(),
                    value: self.rig_macros[k],
                    display: format!("{:.0}%", self.rig_macros[k] * 100.0),
                    active: self.view == SonidoView::FxRig && self.fx_selected_slot == k,
                    accent: if k < 3 { AccentFamily::Volt } else { r_accent },
                })
                .collect(),
        };

        let rig_toggles = vec![
            ToggleBadge {
                name: rig.toggle_names[0].clone(),
                labels: rig.toggle_labels[0].clone(),
                position: self.rig_toggles[0],
            },
            ToggleBadge {
                name: rig.toggle_names[1].clone(),
                labels: rig.toggle_labels[1].clone(),
                position: self.rig_toggles[1],
            },
        ];

        let steps = self.euclid_steps.max(2);
        let step_pulses: Vec<bool> = (0..usize::from(steps))
            .map(|s| match self.arp_pattern_idx {
                5 => euclidean_hit(s, self.euclid_hits, steps),
                _ => true,
            })
            .collect();

        let arp_visual = Some(ArpVisual {
            enabled: self.arp_enabled,
            latched: self.chord_latched,
            pattern_name: self.arp_pattern_name(),
            division_label: DIV_LABELS[usize::from(self.arp_div.min(3))].into(),
            bpm: self.bpm,
            octave_span: self.arp_octaves,
            gate: self.arp_gate,
            swing: self.arp_swing,
            steps,
            hits: self.euclid_hits,
            current_step: 0, // overwritten by renderer from live audio.arp_step
            step_pulses,
            selected_row: self.arp_row,
        });

        let (layout, page_title, accent) = match self.view {
            SonidoView::Play => (StageLayout::SonidoPlay, scale_str, patch.accent),
            SonidoView::Synth => (StageLayout::SonidoSynth, format!("SYNTH // {}", patch.engine), patch.accent),
            SonidoView::FxRig => (StageLayout::SonidoFxRig, format!("FX RIG // {}", rig.name), r_accent),
            SonidoView::Arp => (StageLayout::SonidoArp, format!("ARP // {}", self.arp_pattern_name()), AccentFamily::Volt),
        };

        let page_badge = match (self.arp_enabled, self.chord_latched) {
            (true, true) => "ARP + HOLD".into(),
            (true, false) => "ARP ON".into(),
            (false, true) => "CHORD HOLD".into(),
            (false, false) => format!("{:02}/{}", self.patch_idx + 1, PATCH_METAS.len()),
        };

        UiSnapshot {
            header_tag: "SONIDO//PKT".into(),
            page_title,
            accent,
            layout,
            track_name: patch.name.into(),
            device_name: rig.name.clone(),
            page_badge,
            playing: self.arp_enabled,
            bpm_x10: (self.bpm * 10.0).round() as u16,
            link_rtt_ms: None,
            is_standalone_audio: true,
            rig_bypassed: self.rig_bypass,
            rig_morph: self.fx_stick.x,
            rig_chain: rig.effect_ids.clone(),
            rig_toggles,
            selected_param_idx: if self.view == SonidoView::FxRig {
                self.fx_selected_slot
            } else {
                self.synth_row
            },
            arp_visual,
            audio: AudioStatus::default(),
            left_stick,
            right_stick,
            params,
            tiles,
            status_left: self.last_event.clone(),
            status_right: match self.view {
                SonidoView::Play => "L1:SYNTH  R1:FX RIG  L2:ARP  R2:HOLD".into(),
                SonidoView::Synth => "L1/R1:PATCH  DPAD:EDIT  ABXY:PLAY".into(),
                SonidoView::FxRig => "L1/R1:RIG  DPAD:KNOBS  Y/X:T1/T3  L2:BYP".into(),
                SonidoView::Arp => "L2:ARP  R2:HOLD  DPAD:EDIT  ABXY:CHORD".into(),
            },
            hints: "SEL:VIEW  START:MENU  HOLD FN:GUIDE  FN+START:EXIT".into(),
            brightness_pct: 80,
            fn_guide: self.guide_for_view(),
            mode_drawer: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{InputTracker, RawInput};

    #[test]
    fn play_pad_emits_chord_notes_and_l1_switches_patch() {
        let mut mode = PocketSonidoMode::new(Vec::new());
        let mut tracker = InputTracker::new();

        // Press DpadLeft -> 3-note minor triad
        let mut raw = RawInput::default();
        raw.buttons.set(Button::DpadLeft, true);
        let f1 = tracker.step(raw, 0.016);
        let mut out1 = ModeOutputs::default();
        mode.tick(&f1, 0.016, &mut out1);
        let ons = out1
            .synth_actions
            .iter()
            .filter(|a| matches!(a, SynthAction::KeyDown(_, _)))
            .count();
        assert_eq!(ons, 3);

        // Hold L1 + tap DpadRight -> advances synth patch to index 1
        raw.buttons.set(Button::DpadLeft, false);
        raw.buttons.set(Button::L1, true);
        raw.buttons.set(Button::DpadRight, true);
        let f2 = tracker.step(raw, 0.016);
        let mut out2 = ModeOutputs::default();
        mode.tick(&f2, 0.016, &mut out2);
        assert!(out2.synth_actions.contains(&SynthAction::SelectPatch(1)));
    }

    fn step(
        mode: &mut PocketSonidoMode,
        tracker: &mut InputTracker,
        raw: RawInput,
    ) -> Vec<SynthAction> {
        let f = tracker.step(raw, 0.016);
        let mut out = ModeOutputs::default();
        mode.tick(&f, 0.016, &mut out);
        out.synth_actions
    }

    fn downs(a: &[SynthAction]) -> Vec<u8> {
        a.iter()
            .filter_map(|x| if let SynthAction::KeyDown(n, _) = x { Some(*n) } else { None })
            .collect()
    }

    fn ups(a: &[SynthAction]) -> Vec<u8> {
        a.iter()
            .filter_map(|x| if let SynthAction::KeyUp(n) = x { Some(*n) } else { None })
            .collect()
    }

    #[test]
    fn overlapping_chords_never_leave_stuck_notes() {
        let mut mode = PocketSonidoMode::new(Vec::new());
        let mut tracker = InputTracker::new();
        let mut raw = RawInput::default();
        let _ = step(&mut mode, &mut tracker, raw); // initial sync

        // C minor (C Eb G) on D-Pad Left, then Eb major (Eb G Bb) on D-Pad Up
        raw.buttons.set(Button::DpadLeft, true);
        let a = step(&mut mode, &mut tracker, raw);
        assert_eq!(downs(&a), vec![60, 63, 67]);
        raw.buttons.set(Button::DpadUp, true);
        let b = step(&mut mode, &mut tracker, raw);
        assert_eq!(downs(&b), vec![70], "shared Eb/G must not be started twice");

        // Release C minor: only C stops (Eb/G still held by the Eb chord)
        raw.buttons.set(Button::DpadLeft, false);
        let c = step(&mut mode, &mut tracker, raw);
        assert_eq!(ups(&c), vec![60]);

        // Release Eb major: everything else stops
        raw.buttons.set(Button::DpadUp, false);
        let mut d = ups(&step(&mut mode, &mut tracker, raw));
        d.sort_unstable();
        assert_eq!(d, vec![63, 67, 70]);
    }

    #[test]
    fn releasing_a_pad_while_holding_a_shift_still_stops_it() {
        let mut mode = PocketSonidoMode::new(Vec::new());
        let mut tracker = InputTracker::new();
        let mut raw = RawInput::default();
        let _ = step(&mut mode, &mut tracker, raw);

        raw.buttons.set(Button::DpadLeft, true);
        let _ = step(&mut mode, &mut tracker, raw);
        raw.buttons.set(Button::R1, true);
        let _ = step(&mut mode, &mut tracker, raw);
        raw.buttons.set(Button::DpadLeft, false);
        let mut u = ups(&step(&mut mode, &mut tracker, raw));
        u.sort_unstable();
        assert_eq!(u, vec![60, 63, 67]);
    }

    #[test]
    fn select_cycles_all_four_sonido_views_then_hands_off_to_bitwig() {
        let mut mode = PocketSonidoMode::new(Vec::new());
        let mut tracker = InputTracker::new();
        let mut raw = RawInput::default();

        for expected in [SonidoView::Synth, SonidoView::FxRig, SonidoView::Arp] {
            raw.buttons.set(Button::Select, true);
            let f = tracker.step(raw, 0.016);
            let mut out = ModeOutputs::default();
            mode.tick(&f, 0.016, &mut out);
            assert_eq!(mode.view, expected);
            assert!(!out.cycle_app_mode);
            raw.buttons.set(Button::Select, false);
            let _ = tracker.step(raw, 0.016);
        }

        // 4th Select cycles to next AppMode (Bitwig)
        raw.buttons.set(Button::Select, true);
        let f = tracker.step(raw, 0.016);
        let mut out = ModeOutputs::default();
        mode.tick(&f, 0.016, &mut out);
        assert!(out.cycle_app_mode);
    }
}
