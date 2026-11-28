//! Modular `AppMode` trait, `AppShell`, pure `SynthAction` events, and renderer-agnostic UI model.

use handy_proto::{DawMetaUpdate, Packet};

use crate::input::{Button, InputFrame};
use crate::stick::{StickBaseMode, StickState};

/// Sonido design-system color families for mode/page accents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentFamily {
    Wave,
    Flux,
    Echo,
    Heat,
    Volt,
    Line,
    Rig,
}

/// Pure arpeggiator pattern spec shared between `handy-core` and `handy-audio`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArpPatternSpec {
    Up,
    Down,
    UpDown,
    Random,
    ChordPulse,
    Euclidean { hits: u8, steps: u8 },
}

/// Pure audio commands emitted by modes and forwarded to `PocketAudioHost`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SynthAction {
    KeyDown(u8, u8),
    KeyUp(u8),
    AllNotesOff,
    SelectPatch(usize),
    SelectRig(usize),
    SetTimbre(f32),
    SetMotion(f32),
    SetAttackMs(f32),
    SetReleaseMs(f32),
    SetPitchBend(f32),
    SetRigMorph(f32),
    SetRigMacro(usize, f32),
    SetRigToggle(usize, u8),
    SetRigBypass(bool),
    SetArpEnabled(bool),
    SetLatch(bool),
    SetArpPattern(ArpPatternSpec),
    SetArpDivision(u8), // 0=1/4, 1=1/8, 2=1/8T, 3=1/16
    SetBpm(f32),
    SetArpOctaves(u8),
    SetArpGate(f32),
    SetArpSwing(f32),
    ClearClip,
}

/// Immutable rig metadata passed into `PocketSonidoMode`.
#[derive(Debug, Clone)]
pub struct RigDescriptor {
    pub name: String,
    pub is_dry: bool,
    pub effect_ids: Vec<String>,
    pub macro_names: [String; 6],
    pub toggle_names: [String; 2],
    pub toggle_labels: [[String; 3]; 2],
}

/// Live audio telemetry fed from `PocketAudioHost` to the UI every frame.
#[derive(Debug, Clone)]
pub struct AudioStatus {
    pub scope: [f32; 128],
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub clipped: bool,
    pub active_voices: u8,
    pub cpu_pct: f32,
    pub arp_step: usize,
    pub is_speaker: bool,
    pub audio_ready: bool,
}

impl Default for AudioStatus {
    fn default() -> Self {
        Self {
            scope: [0.0; 128],
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            clipped: false,
            active_voices: 0,
            cpu_pct: 0.0,
            arp_step: 0,
            is_speaker: false,
            audio_ready: false,
        }
    }
}

/// Visual state for one glowing XY pad on screen.
#[derive(Debug, Clone)]
pub struct StickView {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub x_display: String,
    pub y_display: String,
    pub x: f32,
    pub y: f32,
    pub base_mode: StickBaseMode,
    pub state: StickState,
    pub accent: AccentFamily,
    pub shifted: bool,
    pub loop_speed: f32,
    pub trail: Vec<(f32, f32)>,
    pub loop_orbit: Vec<(f32, f32)>,
}

/// One compact LED macro bar (for Bitwig remotes or Sonido K1–K6).
#[derive(Debug, Clone)]
pub struct ParamBar {
    pub label: String,
    pub value: f32,
    pub display: String,
    pub active: bool,
    pub accent: AccentFamily,
}

/// One interactive pad tile (Chord / Note / FX trigger).
#[derive(Debug, Clone)]
pub struct PadTile {
    pub button_hint: String,
    pub label: String,
    pub sublabel: String,
    pub active: bool,
    pub latched: bool,
    pub accent: AccentFamily,
}

/// One 3-way rig toggle display (T1 / T3).
#[derive(Debug, Clone)]
pub struct ToggleBadge {
    pub name: String,
    pub labels: [String; 3],
    pub position: u8,
}

/// Visual snapshot for the Euclidean/Arpeggiator ring view.
#[derive(Debug, Clone)]
pub struct ArpVisual {
    pub enabled: bool,
    pub latched: bool,
    pub pattern_name: String,
    pub division_label: String,
    pub bpm: f32,
    pub octave_span: u8,
    pub gate: f32,
    pub swing: f32,
    pub steps: u8,
    pub hits: u8,
    pub current_step: usize,
    pub step_pulses: Vec<bool>,
    pub selected_row: usize,
}

/// One entry in the translucent Hold-`FN` Visual Button Guide overlay.
#[derive(Debug, Clone)]
pub struct GuideEntry {
    pub control: String,
    pub action: String,
}

/// Layout variant selected by the active mode/page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageLayout {
    /// Pocket Sonido PLAY: Live neon oscilloscope + L/R meters + 8 chord pads + dual mini-XY.
    SonidoPlay,
    /// Pocket Sonido SYNTH tweak: Patch browser + engine badge + live scope + ADSR/timbre sliders.
    SonidoSynth,
    /// Pocket Sonido FX RIG (Hothouse twin): Rig chain chips + A/B morph + K1–K6 LED bars + T1/T3.
    SonidoFxRig,
    /// Pocket Sonido ARP: Spinning 16-step Euclidean ring + arp parameter rows + FX XY.
    SonidoArp,
    /// Bitwig XY MACROS: Two large 260×260 XY pads + 8-bar remote strip below.
    DualXyMacros,
    /// Bitwig CHORD & PLAY: 8 playable pads + dual XY monitors.
    ChordPads,
    /// Bitwig PERFORM / FX: Dual Kaoss XY pads + 8 toggle/momentary FX pads.
    PerformFx,
}

/// Complete renderer-agnostic snapshot for one 60 Hz frame.
#[derive(Debug, Clone)]
pub struct UiSnapshot {
    pub header_tag: String,
    pub page_title: String,
    pub accent: AccentFamily,
    pub layout: StageLayout,
    pub track_name: String,
    pub device_name: String,
    pub page_badge: String,
    pub playing: bool,
    pub bpm_x10: u16,
    pub link_rtt_ms: Option<f32>,
    pub is_standalone_audio: bool,
    pub rig_bypassed: bool,
    pub rig_morph: f32,
    pub rig_chain: Vec<String>,
    pub rig_toggles: Vec<ToggleBadge>,
    pub selected_param_idx: usize,
    pub arp_visual: Option<ArpVisual>,
    pub audio: AudioStatus,
    pub left_stick: StickView,
    pub right_stick: StickView,
    pub params: Vec<ParamBar>,
    pub tiles: Vec<PadTile>,
    pub status_left: String,
    pub status_right: String,
    pub hints: String,
    pub brightness_pct: u8,
    /// Non-empty when holding `FN`: renders the translucent button-guide overlay.
    pub fn_guide: Vec<GuideEntry>,
    /// Present when `START` drawer is open: `(labels, highlighted_idx)`.
    pub mode_drawer: Option<(Vec<String>, usize)>,
}

/// Side-effects emitted by an `AppMode` during a single tick.
#[derive(Debug, Default)]
pub struct ModeOutputs {
    pub packets: Vec<Packet>,
    pub synth_actions: Vec<SynthAction>,
    pub request_exit: bool,
    pub backlight_delta: i16,
    /// Request shell to step to the next top-level mode (e.g. Sonido -> Bitwig).
    pub cycle_app_mode: bool,
}

impl ModeOutputs {
    pub fn push_midi(&mut self, bytes: [u8; 3], len: u8) {
        self.packets.push(Packet::MidiShort(bytes, len));
    }

    pub fn push_cc(&mut self, channel: u8, cc: u8, value: u8) {
        self.push_midi([0xB0 | (channel & 0x0F), cc & 0x7F, value & 0x7F], 3);
    }

    pub fn push_note_on(&mut self, channel: u8, note: u8, velocity: u8) {
        self.push_midi([0x90 | (channel & 0x0F), note & 0x7F, velocity & 0x7F], 3);
    }

    pub fn push_note_off(&mut self, channel: u8, note: u8) {
        self.push_midi([0x80 | (channel & 0x0F), note & 0x7F, 0], 3);
    }

    pub fn push_pitch_bend(&mut self, channel: u8, val14: u16) {
        let v = val14.min(16383);
        let lsb = (v & 0x7F) as u8;
        let msb = ((v >> 7) & 0x7F) as u8;
        self.push_midi([0xE0 | (channel & 0x0F), lsb, msb], 3);
    }
}

/// Core seam for all Handy modes (Pocket Sonido, Bitwig MIDI, future Hothouse Link...).
pub trait AppMode {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn tick(&mut self, input: &InputFrame, dt: f32, out: &mut ModeOutputs);
    fn on_daw_meta(&mut self, meta: &DawMetaUpdate);
    /// Jump directly to a named sub-view if this mode owns it (used by the `START` drawer).
    fn select_subview(&mut self, _index: usize) {}
    /// Release every held pad/key (called before input is diverted, e.g. `START` drawer opens).
    fn release_inputs(&mut self, _out: &mut ModeOutputs) {}
    fn view_model(&self) -> UiSnapshot;
}

/// Global destinations offered in the `START` Mode Picker drawer.
const DRAWER_ITEMS: &[(&str, usize, usize)] = &[
    ("PLAY", 0, 0),
    ("SYNTH", 0, 1),
    ("FX RIG", 0, 2),
    ("ARP", 0, 3),
    ("BITWIG", 1, 0),
];

/// Top-level shell hosting Pocket Sonido + Bitwig MIDI Controller + global overlays.
pub struct AppShell {
    modes: Vec<Box<dyn AppMode>>,
    active: usize,
    ping_accum: f32,
    sync_sent: bool,
    last_pong_age: f32,
    pub rtt_ms: Option<f32>,
    pub brightness_pct: u8,
    pub audio_status: AudioStatus,
    drawer_open: bool,
    drawer_cursor: usize,
    fn_held_for_guide: bool,
}

impl AppShell {
    pub fn new(initial: Box<dyn AppMode>) -> Self {
        Self {
            modes: vec![initial],
            active: 0,
            ping_accum: 0.9,
            sync_sent: false,
            last_pong_age: 99.0,
            rtt_ms: None,
            brightness_pct: 80,
            audio_status: AudioStatus::default(),
            drawer_open: false,
            drawer_cursor: 0,
            fn_held_for_guide: false,
        }
    }

    pub fn register_mode(&mut self, mode: Box<dyn AppMode>) {
        self.modes.push(mode);
    }

    pub fn active_mode_index(&self) -> usize {
        self.active
    }

    pub fn set_active_mode(&mut self, index: usize) {
        if index < self.modes.len() {
            self.active = index;
            self.modes[self.active].select_subview(0);
            self.drawer_cursor = if self.active == 0 {
                0
            } else {
                DRAWER_ITEMS.len() - 1
            };
        }
    }

    pub fn set_audio_status(&mut self, status: AudioStatus) {
        self.audio_status = status;
    }

    pub fn tick(&mut self, input: &InputFrame, dt: f32, now_us: u64) -> ModeOutputs {
        let mut out = ModeOutputs::default();
        let fn_held = input.down(Button::Fn);
        self.fn_held_for_guide = fn_held && input.held_secs(Button::Fn) >= 0.14;

        // Global system shortcuts with FN held
        if fn_held {
            if input.pressed(Button::Start) {
                out.request_exit = true;
                return out;
            }
            if input.pressed(Button::DpadUp) {
                out.backlight_delta = 25;
                self.brightness_pct = (self.brightness_pct + 10).min(100);
            } else if input.pressed(Button::DpadDown) {
                out.backlight_delta = -25;
                self.brightness_pct = self.brightness_pct.saturating_sub(10).max(10);
            }
        }

        // Keepalive ping every 1.0 s + initial Bitwig state sync
        self.ping_accum += dt;
        self.last_pong_age += dt;
        if self.last_pong_age > 3.5 {
            self.rtt_ms = None;
        }
        if self.ping_accum >= 1.0 {
            self.ping_accum = 0.0;
            out.packets.push(Packet::Ping(now_us));
            if !self.sync_sent {
                out.packets.push(Packet::RequestSync);
                self.sync_sent = true;
            }
        }

        // Mode Picker Drawer (toggled with START when FN is not held)
        if !fn_held && input.pressed(Button::Start) && self.modes.len() > 1 {
            self.drawer_open = !self.drawer_open;
            if self.drawer_open {
                // Pads released while the drawer is open would never be seen: release now.
                self.modes[self.active].release_inputs(&mut out);
            }
            return out;
        }
        if self.drawer_open {
            if input.pressed(Button::DpadLeft) {
                self.drawer_cursor = (self.drawer_cursor + DRAWER_ITEMS.len() - 1) % DRAWER_ITEMS.len();
            } else if input.pressed(Button::DpadRight) {
                self.drawer_cursor = (self.drawer_cursor + 1) % DRAWER_ITEMS.len();
            } else if input.pressed(Button::EastA) || input.pressed(Button::Select) {
                let (_, mode_idx, sub_idx) = DRAWER_ITEMS[self.drawer_cursor];
                if mode_idx < self.modes.len() {
                    if self.active != mode_idx {
                        out.synth_actions.push(SynthAction::AllNotesOff);
                    }
                    self.active = mode_idx;
                    self.modes[self.active].select_subview(sub_idx);
                }
                self.drawer_open = false;
            } else if input.pressed(Button::SouthB) {
                self.drawer_open = false;
            }
            return out;
        }

        self.modes[self.active].tick(input, dt, &mut out);
        if out.cycle_app_mode && self.modes.len() > 1 {
            out.synth_actions.push(SynthAction::AllNotesOff);
            self.active = (self.active + 1) % self.modes.len();
            self.modes[self.active].select_subview(0);
            // Keep drawer highlight synced
            self.drawer_cursor = if self.active == 0 { 0 } else { DRAWER_ITEMS.len() - 1 };
        }
        out
    }

    pub fn on_incoming_packet(&mut self, pkt: &Packet, now_us: u64) -> Option<Packet> {
        match pkt {
            Packet::Ping(us) => {
                self.last_pong_age = 0.0;
                return Some(Packet::Pong(*us));
            }
            Packet::Pong(sent_us) => {
                let rtt_us = now_us.saturating_sub(*sent_us);
                let was_offline = self.rtt_ms.is_none();
                self.rtt_ms = Some(rtt_us as f32 / 1000.0);
                self.last_pong_age = 0.0;
                if was_offline {
                    return Some(Packet::RequestSync);
                }
            }
            Packet::DawMeta(meta) => {
                self.last_pong_age = 0.0;
                for m in &mut self.modes {
                    m.on_daw_meta(meta);
                }
            }
            _ => {}
        }
        None
    }

    pub fn view_model(&self) -> UiSnapshot {
        let mut snap = self.modes[self.active].view_model();
        snap.link_rtt_ms = self.rtt_ms;
        snap.brightness_pct = self.brightness_pct;
        snap.audio = self.audio_status.clone();
        if !self.fn_held_for_guide {
            snap.fn_guide.clear();
        }
        if self.drawer_open {
            snap.mode_drawer = Some((
                DRAWER_ITEMS.iter().map(|(l, _, _)| (*l).to_string()).collect(),
                self.drawer_cursor,
            ));
        }
        snap
    }
}
