//! Real-time Pocket Sonido audio engine:
//! `Arpeggiator -> MultiSynth<8> -> PatchPlayer (Sonido FX Rig) -> Auto HP/SPK Shaper -> Limiter`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sonido_core::TempoContext;
use sonido_patch::{Patch, PatchPlayer};
use sonido_registry::{EffectRegistry, effect_by_uid};
use sonido_rigs::factory_rigs;
use sonido_synth::{ArpDivision, ArpEvent, ArpPattern, Arpeggiator, FACTORY_PATCHES, MultiSynth};

use crate::alsa_out::{AlsaOut, elevate_realtime_thread};
use crate::jack::JackMonitor;

/// Number of samples published to the UI oscilloscope ring.
pub const SCOPE_LEN: usize = 128;

/// Immutable UI metadata for one loaded Sonido FX rig.
#[derive(Debug, Clone)]
pub struct RigMeta {
    pub name: String,
    pub is_dry: bool,
    pub effect_ids: Vec<String>,
    pub macro_names: [String; 6],
    pub toggle_names: [String; 2],
    pub toggle_labels: [[String; 3]; 2],
}

impl RigMeta {
    pub fn dry() -> Self {
        Self {
            name: "DRY (DIRECT)".into(),
            is_dry: true,
            effect_ids: Vec::new(),
            macro_names: [
                "INPUT".into(),
                "MORPH SPD".into(),
                "MASTER".into(),
                "---".into(),
                "---".into(),
                "---".into(),
            ],
            toggle_names: ["---".into(), "---".into()],
            toggle_labels: [
                ["-".into(), "-".into(), "-".into()],
                ["-".into(), "-".into(), "-".into()],
            ],
        }
    }

    pub fn from_patch(patch: &Patch) -> Self {
        let effect_ids = patch
            .nodes
            .iter()
            .filter_map(|n| effect_by_uid(n.effect_uid).map(|id| id.to_uppercase()))
            .collect();
        let macro_names = std::array::from_fn(|i| {
            let s = patch.macros[i].name.trim();
            if s.is_empty() {
                format!("K{}", i + 1)
            } else {
                s.to_uppercase()
            }
        });
        let toggle_names = std::array::from_fn(|t| {
            let s = patch.toggles[t].name.trim();
            if s.is_empty() {
                format!("T{}", if t == 0 { 1 } else { 3 })
            } else {
                s.to_uppercase()
            }
        });
        let toggle_labels = std::array::from_fn(|t| {
            std::array::from_fn(|p| {
                let s = patch.toggles[t].positions[p].trim();
                if s.is_empty() {
                    ["UP", "MID", "DN"][p].to_string()
                } else {
                    s.to_uppercase()
                }
            })
        });
        Self {
            name: patch.name.to_uppercase(),
            is_dry: false,
            effect_ids,
            macro_names,
            toggle_names,
            toggle_labels,
        }
    }
}

/// Real-time telemetry published from the audio thread for the 60 fps UI.
#[derive(Debug, Clone)]
pub struct AudioTelemetry {
    pub scope: [f32; SCOPE_LEN],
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
    pub device_name: String,
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self {
            scope: [0.0; SCOPE_LEN],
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
            device_name: "OFFLINE".into(),
        }
    }
}

/// Non-blocking commands sent from UI thread to audio thread.
pub enum AudioCmd {
    KeyDown(u8, u8),
    KeyUp(u8),
    AllNotesOff,
    SelectPatch(usize),
    SwapRigPlayer(Option<Box<PatchPlayer>>),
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
    SetArpPattern(ArpPattern),
    SetArpDivision(ArpDivision),
    SetBpm(f32),
    SetArpOctaves(u8),
    SetArpGate(f32),
    SetArpSwing(f32),
    SetMasterGain(f32),
    ClearClip,
}

/// Simple 2nd-order Butterworth high-pass filter (180 Hz) for Black's built-in mono speaker.
struct BiquadHp {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadHp {
    fn new(sr: f32, cutoff_hz: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * cutoff_hz / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / std::f32::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: (-(1.0 + cos_w0)) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// 1-pole DC blocking filter (`~22 Hz` @ 48 kHz) to prevent low-frequency offset buildup.
struct DcBlocker {
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    fn new() -> Self {
        Self { x1: 0.0, y1: 0.0 }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + 0.997 * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// Transparent stereo-linked envelope bus limiter so stacked chords & reverb swells
/// ride gain cleanly instead of harsh waveshaping distortion.
struct StereoBusLimiter {
    env: f32,
    attack_coeff: f32,
    release_coeff: f32,
}

impl StereoBusLimiter {
    fn new(sr: f32) -> Self {
        Self {
            env: 0.0,
            attack_coeff: 1.0 - (-1.0 / (0.0008 * sr.max(8000.0))).exp(),
            release_coeff: 1.0 - (-1.0 / (0.090 * sr.max(8000.0))).exp(),
        }
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        let coeff = if peak > self.env {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.env += (peak - self.env) * coeff;

        let thresh = 0.78;
        let gain = if self.env > thresh {
            thresh / self.env
        } else {
            1.0
        };
        (soft_limit(l * gain), soft_limit(r * gain))
    }
}

/// Core DSP state stepped on the audio thread (also directly unit-testable offline!).
pub struct PocketDsp {
    sample_rate: f32,
    pub synth: Box<MultiSynth<8>>,
    pub arp: Arpeggiator,
    player: Option<Box<PatchPlayer>>,
    tempo: TempoContext,
    rig_morph: f32,
    rig_macros: [f32; 6],
    rig_toggles: [u8; 2],
    rig_bypass: bool,
    master_gain: f32,
    controls_dirty: bool,
    fade_samples_left: usize,
    fade_total: usize,
    held_direct_notes: Vec<u8>,
    latch: bool,
    latch_replace_armed: bool,
    latched_direct: Vec<u8>,
    spk_hp_l: BiquadHp,
    spk_hp_r: BiquadHp,
    dc_l: DcBlocker,
    dc_r: DcBlocker,
    limiter: StereoBusLimiter,
}

impl PocketDsp {
    pub fn new(sample_rate: f32, initial_player: Option<Box<PatchPlayer>>) -> Self {
        let mut dsp = Self {
            sample_rate,
            synth: Box::new(MultiSynth::new(sample_rate)),
            arp: Arpeggiator::new(sample_rate),
            player: initial_player,
            tempo: TempoContext {
                bpm: 120.0,
                is_playing: true,
                beat_position: 0.0,
                sample_rate,
            },
            rig_morph: 0.25,
            rig_macros: [0.5; 6],
            rig_toggles: [1, 1],
            rig_bypass: false,
            master_gain: 0.9,
            controls_dirty: true,
            fade_samples_left: 0,
            fade_total: (sample_rate * 0.015) as usize,
            held_direct_notes: Vec::with_capacity(16),
            latch: false,
            latch_replace_armed: false,
            latched_direct: Vec::with_capacity(16),
            spk_hp_l: BiquadHp::new(sample_rate, 180.0),
            spk_hp_r: BiquadHp::new(sample_rate, 180.0),
            dc_l: DcBlocker::new(),
            dc_r: DcBlocker::new(),
            limiter: StereoBusLimiter::new(sample_rate),
        };
        dsp.apply_rig_controls(true);
        dsp
    }

    pub fn handle_cmd(&mut self, cmd: AudioCmd) {
        match cmd {
            AudioCmd::KeyDown(note, vel) => {
                self.arp.key_down(note, vel);
                if !self.arp.is_enabled() {
                    if self.latch && self.latch_replace_armed {
                        for n in self.latched_direct.drain(..) {
                            self.synth.note_off(n);
                        }
                        self.latch_replace_armed = false;
                    }
                    if !self.held_direct_notes.contains(&note) {
                        self.held_direct_notes.push(note);
                    }
                    if self.latch && !self.latched_direct.contains(&note) {
                        self.latched_direct.push(note);
                    }
                    self.synth.note_on(note, vel);
                }
            }
            AudioCmd::KeyUp(note) => {
                self.arp.key_up(note);
                self.held_direct_notes.retain(|&n| n != note);
                if !self.arp.is_enabled() {
                    if self.latch {
                        if self.held_direct_notes.is_empty() {
                            self.latch_replace_armed = true;
                        }
                    } else {
                        self.synth.note_off(note);
                    }
                }
            }
            AudioCmd::AllNotesOff => {
                let mut evs = [ArpEvent::NoteOff(0); 16];
                let _ = self.arp.clear_all(&mut evs);
                self.held_direct_notes.clear();
                self.latched_direct.clear();
                self.latch_replace_armed = false;
                self.synth.all_notes_off();
            }
            AudioCmd::SelectPatch(idx) => {
                if let Some(&patch) = FACTORY_PATCHES.get(idx) {
                    self.synth.load_patch(patch);
                }
            }
            AudioCmd::SwapRigPlayer(player) => {
                self.player = player;
                self.fade_samples_left = self.fade_total;
                self.apply_rig_controls(true);
            }
            AudioCmd::SetTimbre(v) => self.synth.set_timbre(v),
            AudioCmd::SetMotion(v) => self.synth.set_motion(v),
            AudioCmd::SetAttackMs(ms) => self.synth.set_attack_ms(ms),
            AudioCmd::SetReleaseMs(ms) => self.synth.set_release_ms(ms),
            AudioCmd::SetPitchBend(st) => self.synth.set_pitch_bend(st),
            AudioCmd::SetRigMorph(t) => {
                self.rig_morph = t.clamp(0.0, 1.0);
                self.controls_dirty = true;
            }
            AudioCmd::SetRigMacro(k, v) => {
                if k < 6 {
                    self.rig_macros[k] = v.clamp(0.0, 1.0);
                    self.controls_dirty = true;
                }
            }
            AudioCmd::SetRigToggle(t, pos) => {
                if t < 2 {
                    self.rig_toggles[t] = pos.min(2);
                    self.controls_dirty = true;
                }
            }
            AudioCmd::SetRigBypass(b) => {
                self.rig_bypass = b;
                self.controls_dirty = true;
            }
            AudioCmd::SetArpEnabled(on) => {
                if on && !self.arp.is_enabled() {
                    // Silence sustained direct voices cleanly before arp takes over.
                    self.synth.all_notes_off();
                } else if !on && self.arp.is_enabled() {
                    let mut evs = [ArpEvent::NoteOff(0); 16];
                    let n = self.arp.flush_sounding(&mut evs);
                    for ev in &evs[..n] {
                        if let ArpEvent::NoteOff(note) = *ev {
                            self.synth.note_off(note);
                        }
                    }
                }
                self.arp.set_enabled(on);
            }
            AudioCmd::SetLatch(on) => {
                self.latch = on;
                self.arp.set_latch(on);
                if on {
                    self.latched_direct = self.held_direct_notes.clone();
                    self.latch_replace_armed = self.held_direct_notes.is_empty();
                } else {
                    for n in self.latched_direct.drain(..) {
                        if !self.held_direct_notes.contains(&n) {
                            self.synth.note_off(n);
                        }
                    }
                    self.latch_replace_armed = false;
                }
            }
            AudioCmd::SetArpPattern(p) => self.arp.set_pattern(p),
            AudioCmd::SetArpDivision(d) => self.arp.set_division(d),
            AudioCmd::SetBpm(bpm) => {
                let bpm = bpm.clamp(40.0, 240.0);
                self.arp.set_bpm(bpm);
                self.tempo.bpm = bpm;
                if let Some(ref mut p) = self.player {
                    p.set_tempo_context(&self.tempo);
                }
            }
            AudioCmd::SetArpOctaves(o) => self.arp.set_octave_span(o),
            AudioCmd::SetArpGate(g) => self.arp.set_gate(g),
            AudioCmd::SetArpSwing(s) => self.arp.set_swing(s),
            AudioCmd::SetMasterGain(g) => self.master_gain = g.clamp(0.0, 1.5),
            AudioCmd::ClearClip => {}
        }
    }

    fn apply_rig_controls(&mut self, immediate: bool) {
        if let Some(ref mut p) = self.player {
            p.set_morph_position(self.rig_morph);
            p.set_bypassed(self.rig_bypass);
            for k in 0..6 {
                p.set_macro(k, self.rig_macros[k]);
            }
            for t in 0..2 {
                p.set_toggle(t, self.rig_toggles[t]);
            }
            p.set_tempo_context(&self.tempo);
            if immediate {
                p.apply_controls_now();
            } else {
                p.apply_controls();
            }
        }
        self.controls_dirty = false;
    }

    /// Render one stereo block in place (`left.len() == right.len()`).
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32], is_speaker: bool) {
        let frames = left.len().min(right.len());

        // 1. Advance arpeggiator & tempo beat clock
        let mut arp_evs = [ArpEvent::NoteOff(0); 16];
        let n_evs = self.arp.advance_block(frames, &mut arp_evs);
        for ev in &arp_evs[..n_evs] {
            match *ev {
                ArpEvent::NoteOn(note, vel) => self.synth.note_on(note, vel),
                ArpEvent::NoteOff(note) => self.synth.note_off(note),
            }
        }
        self.tempo.beat_position += (frames as f32 / self.sample_rate) * (self.tempo.bpm / 60.0);

        // 2. Render polyphonic MultiSynth
        for i in 0..frames {
            let (sl, sr) = self.synth.process_stereo();
            left[i] = sl;
            right[i] = sr;
        }

        // 3. Process through active Sonido PatchPlayer rig
        if self.controls_dirty {
            self.apply_rig_controls(false);
        }
        if let Some(ref mut player) = self.player {
            player.process_block_stereo(&mut left[..frames], &mut right[..frames]);
        }

        // 4. De-click fade-in on rig switch, auto speaker shaping, and soft safety limiter
        for i in 0..frames {
            let mut l = left[i] * self.master_gain;
            let mut r = right[i] * self.master_gain;
            if self.fade_samples_left > 0 {
                let prog = 1.0 - (self.fade_samples_left as f32 / self.fade_total.max(1) as f32);
                l *= prog;
                r *= prog;
                self.fade_samples_left -= 1;
            }
            if is_speaker {
                l = self.spk_hp_l.process(l);
                r = self.spk_hp_r.process(r);
            }
            l = self.dc_l.process(l);
            r = self.dc_r.process(r);
            let (out_l, out_r) = self.limiter.process(l, r);
            left[i] = out_l;
            right[i] = out_r;
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.85 {
        x
    } else {
        let sign = x.signum();
        let excess = x.abs() - 0.85;
        sign * (0.85 + 0.145 * (excess / 0.145).tanh())
    }
}

/// High-level handle owned by `handy-device` managing the background RT audio thread
/// and off-thread `PatchPlayer` rig construction.
pub struct PocketAudioHost {
    tx: mpsc::Sender<AudioCmd>,
    telemetry: Arc<Mutex<AudioTelemetry>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    registry: EffectRegistry,
    patches: Vec<Option<Patch>>, // index 0..6 factory rigs, custom JSON, plus final Dry (None)
    pub rig_metas: Vec<RigMeta>,
    sample_rate: f32,
    block_size: usize,
}

impl PocketAudioHost {
    /// Load factory rigs + optional custom JSON patches and start the RT audio thread.
    pub fn start(enable_audio: bool) -> Self {
        let registry = EffectRegistry::new();
        let mut patches: Vec<Option<Patch>> = factory_rigs().into_iter().map(Some).collect();

        // Scan for user-exported JSON rigs from sonido-gui / ampactor.dev/sonido
        for dir in custom_patch_dirs() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut paths: Vec<_> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
                    .collect();
                paths.sort();
                for path in paths {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Ok(p) = serde_json::from_str::<Patch>(&text) {
                            patches.push(Some(p));
                        }
                    }
                }
            }
        }
        // Final entry: Dry (direct synth)
        patches.push(None);

        let rig_metas: Vec<RigMeta> = patches
            .iter()
            .map(|p| match p {
                Some(patch) => RigMeta::from_patch(patch),
                None => RigMeta::dry(),
            })
            .collect();

        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let telemetry = Arc::new(Mutex::new(AudioTelemetry::default()));
        let stop = Arc::new(AtomicBool::new(false));

        let preferred_sr = 48_000u32;
        // 256 frames = 5.33 ms period (3 periods = 16 ms hw ring on R36S):
        // imperceptible latency with double the burst headroom for 8-voice chords + FX rigs.
        let preferred_period = 256;

        let mut actual_sr = preferred_sr as f32;
        let mut actual_period = preferred_period;

        let handle = if enable_audio {
            match AlsaOut::open(preferred_sr, preferred_period) {
                Ok(mut alsa_out) => {
                    actual_sr = alsa_out.sample_rate as f32;
                    actual_period = alsa_out.period_frames;
                    let dev_name = alsa_out.device_name.clone();
                    eprintln!(
                        "[handy-audio] opened '{}' @ {} Hz, {} frames ({:.2} ms)",
                        dev_name,
                        alsa_out.sample_rate,
                        alsa_out.period_frames,
                        alsa_out.period_frames as f32 * 1000.0 / alsa_out.sample_rate as f32
                    );

                    // Pre-build rig 0 (Shimmer Cathedral) off-thread before entering RT loop.
                    let init_player = patches
                        .first()
                        .and_then(|p| p.as_ref())
                        .and_then(|p| build_player(&registry, p, actual_sr, actual_period));

                    if let Ok(mut t) = telemetry.lock() {
                        t.audio_ready = true;
                        t.device_name = dev_name;
                    }

                    let tel_bg = Arc::clone(&telemetry);
                    let stop_bg = Arc::clone(&stop);

                    thread::Builder::new()
                        .name("handy-audio".into())
                        .stack_size(4 * 1024 * 1024)
                        .spawn(move || {
                        elevate_realtime_thread(30);
                        let jack = JackMonitor::open();
                        let mut is_speaker = jack.is_speaker();
                        let mut last_jack = Instant::now();

                        let mut dsp = PocketDsp::new(actual_sr, init_player);
                        let mut left = vec![0.0f32; actual_period];
                        let mut right = vec![0.0f32; actual_period];
                        let mut scope_ring = [0.0f32; SCOPE_LEN];
                        let mut scope_pos = 0usize;
                        let mut clip_latch = false;
                        let budget_us =
                            (actual_period as f32 / actual_sr) * 1_000_000.0;

                        while !stop_bg.load(Ordering::Relaxed) {
                            while let Ok(cmd) = rx.try_recv() {
                                if matches!(cmd, AudioCmd::ClearClip) {
                                    clip_latch = false;
                                } else {
                                    dsp.handle_cmd(cmd);
                                }
                            }
                            if last_jack.elapsed() >= Duration::from_secs(1) {
                                is_speaker = jack.is_speaker();
                                last_jack = Instant::now();
                            }

                            let t0 = Instant::now();
                            dsp.process_block(&mut left, &mut right, is_speaker);
                            let render_us = t0.elapsed().as_micros() as f32;

                            // Compute live peak/RMS & fill scope ring
                            let mut pk_l = 0.0f32;
                            let mut pk_r = 0.0f32;
                            let mut sq_l = 0.0f32;
                            let mut sq_r = 0.0f32;
                            let stride = (actual_period / 32).max(1);
                            for i in 0..actual_period {
                                let l = left[i];
                                let r = right[i];
                                pk_l = pk_l.max(l.abs());
                                pk_r = pk_r.max(r.abs());
                                sq_l += l * l;
                                sq_r += r * r;
                                if i % stride == 0 {
                                    scope_ring[scope_pos] = (l + r) * 0.5;
                                    scope_pos = (scope_pos + 1) % SCOPE_LEN;
                                }
                            }
                            if pk_l >= 0.985 || pk_r >= 0.985 {
                                clip_latch = true;
                            }
                            let rms_l = (sq_l / actual_period as f32).sqrt();
                            let rms_r = (sq_r / actual_period as f32).sqrt();

                            if let Ok(mut tel) = tel_bg.try_lock() {
                                // Unwrap ring in chronological order for crisp scope trace
                                let tail = SCOPE_LEN - scope_pos;
                                tel.scope[..tail].copy_from_slice(&scope_ring[scope_pos..]);
                                tel.scope[tail..].copy_from_slice(&scope_ring[..scope_pos]);
                                tel.peak_l = pk_l;
                                tel.peak_r = pk_r;
                                tel.rms_l = rms_l;
                                tel.rms_r = rms_r;
                                tel.clipped = clip_latch;
                                tel.active_voices = dsp.synth.active_voice_count() as u8;
                                tel.cpu_pct = (render_us / budget_us * 100.0).clamp(0.0, 99.9);
                                tel.arp_step = dsp.arp.current_step();
                                tel.is_speaker = is_speaker;
                            }

                            if let Err(e) = alsa_out.write_stereo(&left, &right) {
                                eprintln!("[handy-audio] write error: {e}");
                                thread::sleep(Duration::from_millis(10));
                            }
                        }
                    })
                    .ok()
                }
                Err(e) => {
                    eprintln!("[handy-audio] ALSA unavailable ({e}); running silent");
                    None
                }
            }
        } else {
            None
        };

        Self {
            tx,
            telemetry,
            stop,
            handle,
            registry,
            patches,
            rig_metas,
            sample_rate: actual_sr,
            block_size: actual_period,
        }
    }

    /// Send a non-blocking control command to the RT audio thread.
    pub fn send(&self, cmd: AudioCmd) {
        let _ = self.tx.send(cmd);
    }

    /// Build a new `PatchPlayer` on the calling (UI) thread and hot-swap it onto the RT thread.
    pub fn select_rig(&self, idx: usize) {
        let built = self
            .patches
            .get(idx)
            .and_then(|opt| opt.as_ref())
            .and_then(|p| build_player(&self.registry, p, self.sample_rate, self.block_size));
        let _ = self.tx.send(AudioCmd::SwapRigPlayer(built));
    }

    /// Read the latest non-blocking scope & meter snapshot.
    pub fn telemetry(&self) -> AudioTelemetry {
        self.telemetry
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default()
    }
}

impl Drop for PocketAudioHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn build_player(
    registry: &EffectRegistry,
    patch: &Patch,
    sample_rate: f32,
    block_size: usize,
) -> Option<Box<PatchPlayer>> {
    PatchPlayer::from_patch(patch, sample_rate, block_size, |uid, sr| {
        let id = effect_by_uid(uid)?;
        Some((registry.create(id, sr)?, id))
    })
    .ok()
    .map(Box::new)
}

/// Offline real-time CPU & gain-staging benchmark for on-device profiling (`--bench-audio`).
pub fn run_hardware_benchmark() {
    let registry = EffectRegistry::new();
    let rigs = factory_rigs();
    let block = 256usize;
    let blocks = 188usize; // ~1.0 s @ 48 kHz
    let audio_ms = (block * blocks) as f64 * 1000.0 / 48_000.0;
    let mut left = vec![0.0f32; block];
    let mut right = vec![0.0f32; block];

    let combos: &[(usize, usize)] = &[
        (0, 0), // Juno Warm + Shimmer Cathedral (boot default)
        (2, 0), // Supersaw (4x unison!) + Shimmer Cathedral (worst-case synth!)
        (2, 1), // Supersaw + Fuzz Lab
        (4, 2), // DX Glass EP + Space Echo
        (2, 3), // Supersaw + Granular Drift (heaviest rig + heaviest synth!)
        (8, 4), // Crystal Bowl + Harmonic Habitat
        (10, 5), // Vocal Morph + Amp Stack
        (11, 0), // Silk Harp + Shimmer Cathedral
    ];

    for &(pi, ri) in combos {
        let rig = &rigs[ri];
        let player = build_player(&registry, rig, 48_000.0, block);
        let mut dsp = PocketDsp::new(48_000.0, player);
        dsp.handle_cmd(AudioCmd::SelectPatch(pi));
        dsp.handle_cmd(AudioCmd::SetRigMorph(0.5));
        // Hold a huge 6-voice chord (two stacked triads!)
        for &note in &[48u8, 55, 60, 63, 67, 72] {
            dsp.handle_cmd(AudioCmd::KeyDown(note, 112));
        }
        let t0 = Instant::now();
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            dsp.process_block(&mut left, &mut right, false);
            for (&l, &r) in left.iter().zip(right.iter()) {
                peak = peak.max(l.abs()).max(r.abs());
            }
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let cpu_pct = elapsed_ms / audio_ms * 100.0;
        println!(
            "BENCH 6v {:<14} + {:<18} => CPU {:5.1}%  peak={:.3}",
            FACTORY_PATCHES[pi].name, rig.name, cpu_pct, peak
        );
    }
}

fn custom_patch_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    let r36s_dir = Path::new("/roms/ports/handy/patches");
    if r36s_dir.is_dir() {
        dirs.push(r36s_dir.to_path_buf());
    }
    if let Ok(home) = std::env::var("HOME") {
        let desktop_dir = Path::new(&home).join(".local/share/sonido/patches");
        if desktop_dir.is_dir() {
            dirs.push(desktop_dir);
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_render_every_factory_rig_and_synth_patch() {
        let registry = EffectRegistry::new();
        let rigs = factory_rigs();
        assert_eq!(rigs.len(), 6);

        let mut left = [0.0f32; 128];
        let mut right = [0.0f32; 128];

        for (ri, patch) in rigs.iter().enumerate() {
            let player = build_player(&registry, patch, 48_000.0, 128)
                .unwrap_or_else(|| panic!("failed to build factory rig {}", patch.name));
            let mut dsp = PocketDsp::new(48_000.0, Some(player));
            // Pair each rig with a different synth patch across the 5 engines
            dsp.handle_cmd(AudioCmd::SelectPatch((ri * 2) % FACTORY_PATCHES.len()));
            dsp.handle_cmd(AudioCmd::SetRigMorph(0.5));
            dsp.handle_cmd(AudioCmd::KeyDown(60, 110));
            dsp.handle_cmd(AudioCmd::KeyDown(63, 110));
            dsp.handle_cmd(AudioCmd::KeyDown(67, 110));

            let mut peak = 0.0f32;
            for _ in 0..160 {
                dsp.process_block(&mut left, &mut right, false);
                for (&l, &r) in left.iter().zip(right.iter()) {
                    assert!(l.is_finite() && r.is_finite(), "NaN in rig {}", patch.name);
                    assert!(l.abs() <= 1.05 && r.abs() <= 1.05, "clipping in {}", patch.name);
                    peak = peak.max(l.abs()).max(r.abs());
                }
            }
            eprintln!("rig {:<20} patch {:<14} peak={peak:.3}", patch.name, FACTORY_PATCHES[(ri * 2) % FACTORY_PATCHES.len()].name);
            assert!(
                peak > 0.02,
                "rig {} produced near-silent output ({peak})",
                patch.name
            );
        }
    }
}
