//! `handy-device`: R36S handheld Pocket Sonido Synth + Bitwig Companion
//! (also runs windowed with live laptop audio or headless smoke tests).

mod evdev_input;

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use handy_audio::{ArpDivision, ArpPattern, AudioCmd, PocketAudioHost};
use handy_core::mode::{ArpPatternSpec, AudioStatus, RigDescriptor, SynthAction};
use handy_core::{AppShell, Button, InputTracker, MidiControllerMode, PocketSonidoMode, RawInput};
use handy_gfx::{Canvas, DisplayWindow, WindowConfig, render_ui};
use handy_proto::{DEFAULT_PORT, Packet};

use evdev_input::EvdevGamepad;

static STOP_FLAG: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sig(_sig: libc::c_int) {
    STOP_FLAG.store(true, Ordering::SeqCst);
}

struct Args {
    windowed: bool,
    scale: u32,
    headless: bool,
    smoke_test: bool,
    bench_audio: bool,
    no_audio: bool,
    start_bitwig: bool,
    bind_port: u16,
    peer_addr: String,
}

fn parse_args() -> Args {
    let default_windowed = !cfg!(target_arch = "aarch64");
    let mut args = Args {
        windowed: default_windowed,
        scale: if default_windowed { 2 } else { 1 },
        headless: false,
        smoke_test: false,
        bench_audio: false,
        no_audio: false,
        start_bitwig: false,
        bind_port: if cfg!(target_arch = "aarch64") {
            DEFAULT_PORT
        } else {
            DEFAULT_PORT + 1
        },
        peer_addr: if cfg!(target_arch = "aarch64") {
            format!("10.36.134.2:{DEFAULT_PORT}")
        } else {
            format!("127.0.0.1:{DEFAULT_PORT}")
        },
    };

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--windowed" => args.windowed = true,
            "--fullscreen" => args.windowed = false,
            "--headless" => args.headless = true,
            "--no-audio" => args.no_audio = true,
            "--bitwig" => args.start_bitwig = true,
            "--smoke-test" => {
                args.headless = true;
                args.smoke_test = true;
                args.no_audio = true;
                args.start_bitwig = true;
            }
            "--bench-audio" => {
                args.headless = true;
                args.bench_audio = true;
                args.no_audio = true;
            }
            "--scale" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.scale = v;
                }
            }
            "--bind" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.bind_port = v;
                }
            }
            "--peer" => {
                if let Some(v) = it.next() {
                    args.peer_addr = v;
                }
            }
            "-h" | "--help" => {
                eprintln!(
                    "handy-device [--windowed|--fullscreen] [--scale N] [--no-audio] [--bitwig] [--peer IP:PORT] [--bind PORT] [--smoke-test]"
                );
                std::process::exit(0);
            }
            other => {
                eprintln!("unknown option: {other}");
            }
        }
    }
    args
}

const BACKLIGHT_PATH: &str = "/sys/class/backlight/backlight/brightness";

fn read_backlight() -> Option<i32> {
    std::fs::read_to_string(BACKLIGHT_PATH)
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn adjust_backlight(delta: i16) -> Option<u8> {
    let cur = read_backlight()?;
    let next = (cur + delta as i32).clamp(20, 255);
    std::fs::write(BACKLIGHT_PATH, format!("{next}\n")).ok()?;
    Some(((next as f32 / 255.0) * 100.0).round() as u8)
}

fn dispatch_synth_action(audio: &PocketAudioHost, action: SynthAction) {
    match action {
        SynthAction::KeyDown(n, v) => audio.send(AudioCmd::KeyDown(n, v)),
        SynthAction::KeyUp(n) => audio.send(AudioCmd::KeyUp(n)),
        SynthAction::AllNotesOff => audio.send(AudioCmd::AllNotesOff),
        SynthAction::SelectPatch(idx) => audio.send(AudioCmd::SelectPatch(idx)),
        SynthAction::SelectRig(idx) => audio.select_rig(idx),
        SynthAction::SetTimbre(v) => audio.send(AudioCmd::SetTimbre(v)),
        SynthAction::SetMotion(v) => audio.send(AudioCmd::SetMotion(v)),
        SynthAction::SetAttackMs(ms) => audio.send(AudioCmd::SetAttackMs(ms)),
        SynthAction::SetReleaseMs(ms) => audio.send(AudioCmd::SetReleaseMs(ms)),
        SynthAction::SetPitchBend(st) => audio.send(AudioCmd::SetPitchBend(st)),
        SynthAction::SetRigMorph(t) => audio.send(AudioCmd::SetRigMorph(t)),
        SynthAction::SetRigMacro(k, v) => audio.send(AudioCmd::SetRigMacro(k, v)),
        SynthAction::SetRigToggle(t, pos) => audio.send(AudioCmd::SetRigToggle(t, pos)),
        SynthAction::SetRigBypass(b) => audio.send(AudioCmd::SetRigBypass(b)),
        SynthAction::SetArpEnabled(on) => audio.send(AudioCmd::SetArpEnabled(on)),
        SynthAction::SetLatch(on) => audio.send(AudioCmd::SetLatch(on)),
        SynthAction::SetArpPattern(spec) => {
            let pat = match spec {
                ArpPatternSpec::Up => ArpPattern::Up,
                ArpPatternSpec::Down => ArpPattern::Down,
                ArpPatternSpec::UpDown => ArpPattern::UpDown,
                ArpPatternSpec::Random => ArpPattern::Random,
                ArpPatternSpec::ChordPulse => ArpPattern::ChordPulse,
                ArpPatternSpec::Euclidean { hits, steps } => ArpPattern::Euclidean { hits, steps },
            };
            audio.send(AudioCmd::SetArpPattern(pat));
        }
        SynthAction::SetArpDivision(d) => {
            let div = match d {
                0 => ArpDivision::Quarter,
                1 => ArpDivision::Eighth,
                2 => ArpDivision::EighthTriplet,
                _ => ArpDivision::Sixteenth,
            };
            audio.send(AudioCmd::SetArpDivision(div));
        }
        SynthAction::SetBpm(bpm) => audio.send(AudioCmd::SetBpm(bpm)),
        SynthAction::SetArpOctaves(o) => audio.send(AudioCmd::SetArpOctaves(o)),
        SynthAction::SetArpGate(g) => audio.send(AudioCmd::SetArpGate(g)),
        SynthAction::SetArpSwing(s) => audio.send(AudioCmd::SetArpSwing(s)),
        SynthAction::ClearClip => audio.send(AudioCmd::ClearClip),
    }
}

fn main() {
    unsafe {
        libc::signal(libc::SIGINT, handle_sig as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_sig as *const () as libc::sighandler_t);
        // Keep the 60 fps UI / input thread on cores 0-1 so core 2 belongs exclusively to `handy-audio`.
        #[cfg(target_arch = "aarch64")]
        {
            let mut set: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_ZERO(&mut set);
            libc::CPU_SET(0, &mut set);
            libc::CPU_SET(1, &mut set);
            let _ = libc::pthread_setaffinity_np(
                libc::pthread_self(),
                std::mem::size_of::<libc::cpu_set_t>(),
                &set,
            );
        }
    }

    let args = parse_args();

    if args.bench_audio {
        handy_audio::engine::run_hardware_benchmark();
        return;
    }

    let sock = UdpSocket::bind(("0.0.0.0", args.bind_port))
        .unwrap_or_else(|e| panic!("failed to bind UDP :{}: {e}", args.bind_port));
    sock.set_nonblocking(true).expect("set_nonblocking");
    let mut peer: SocketAddr = args
        .peer_addr
        .parse()
        .unwrap_or_else(|e| panic!("invalid --peer {}: {e}", args.peer_addr));

    // Start Pocket Sonido real-time audio engine (unless --no-audio or --smoke-test)
    let audio = PocketAudioHost::start(!args.no_audio && !args.smoke_test);
    let rig_descriptors: Vec<RigDescriptor> = audio
        .rig_metas
        .iter()
        .map(|m| RigDescriptor {
            name: m.name.clone(),
            is_dry: m.is_dry,
            effect_ids: m.effect_ids.clone(),
            macro_names: m.macro_names.clone(),
            toggle_names: m.toggle_names.clone(),
            toggle_labels: m.toggle_labels.clone(),
        })
        .collect();

    // Boot into standalone Pocket Sonido (mode 0) with Bitwig Companion registered as mode 1
    let mut shell = AppShell::new(Box::new(PocketSonidoMode::new(rig_descriptors)));
    shell.register_mode(Box::new(MidiControllerMode::new()));
    if args.start_bitwig {
        shell.set_active_mode(1);
    }

    if let Some(bl) = read_backlight() {
        shell.brightness_pct = ((bl as f32 / 255.0) * 100.0).round().clamp(1.0, 100.0) as u8;
    }
    let mut tracker = InputTracker::new();
    let mut tx_buf = Vec::with_capacity(64);
    let mut rx_buf = [0u8; 1024];

    if args.smoke_test {
        run_smoke_test(&sock, peer, &mut shell, &mut tracker);
        return;
    }

    let mut gamepad = EvdevGamepad::open_auto();
    if let Some(ref gp) = gamepad {
        eprintln!("[handy-device] evdev gamepad: {}", gp.name);
    } else {
        eprintln!("[handy-device] no evdev gamepad found; using keyboard preview");
    }

    let mut window = if args.headless {
        None
    } else {
        let cfg = WindowConfig {
            title: "HANDY // POCKET SONIDO & BITWIG".into(),
            windowed: args.windowed,
            scale: args.scale,
        };
        match DisplayWindow::open(&cfg) {
            Ok(w) => Some(w),
            Err(e) => {
                eprintln!("[handy-device] display error: {e}");
                std::process::exit(1);
            }
        }
    };

    let mut canvas = Canvas::new();
    let start = Instant::now();
    let mut prev = start;

    eprintln!(
        "[handy-device] running (rigs={}, udp :{} -> peer {})",
        audio.rig_metas.len(),
        args.bind_port,
        peer
    );

    // Send initial ping + sync right away
    let init_ping = Packet::Ping(0).to_bytes();
    let _ = sock.send_to(&init_ping, peer);
    let init_sync = Packet::RequestSync.to_bytes();
    let _ = sock.send_to(&init_sync, peer);

    while !STOP_FLAG.load(Ordering::Relaxed) {
        let now = Instant::now();
        let dt = (now - prev).as_secs_f32().clamp(0.001, 0.05);
        prev = now;
        let now_us = (now - start).as_micros() as u64;

        // 1. Drain incoming packets from handy-bridge (Pong, Bitwig DawMeta)
        while let Ok((n, from)) = sock.recv_from(&mut rx_buf) {
            if let Some(pkt) = Packet::decode(&rx_buf[..n]) {
                peer = from;
                if let Some(reply) = shell.on_incoming_packet(&pkt, now_us) {
                    tx_buf.clear();
                    reply.encode(&mut tx_buf);
                    let _ = sock.send_to(&tx_buf, peer);
                }
            }
        }

        // 2. Poll controls (evdev on R36S, merged with keyboard in desktop preview)
        let mut raw = RawInput::default();
        if let Some(ref mut w) = window {
            raw = w.poll_keyboard_input();
            if w.quit_requested {
                break;
            }
        }
        if let Some(ref mut gp) = gamepad {
            let g = gp.poll();
            raw.buttons.0 |= g.buttons.0;
            if g.left_x.abs() > raw.left_x.abs() {
                raw.left_x = g.left_x;
            }
            if g.left_y.abs() > raw.left_y.abs() {
                raw.left_y = g.left_y;
            }
            if g.right_x.abs() > raw.right_x.abs() {
                raw.right_x = g.right_x;
            }
            if g.right_y.abs() > raw.right_y.abs() {
                raw.right_y = g.right_y;
            }
        }

        // 3. Feed live audio telemetry into UI shell & step core mode engine
        let tel = audio.telemetry();
        shell.set_audio_status(AudioStatus {
            scope: tel.scope,
            peak_l: tel.peak_l,
            peak_r: tel.peak_r,
            rms_l: tel.rms_l,
            rms_r: tel.rms_r,
            clipped: tel.clipped,
            active_voices: tel.active_voices,
            cpu_pct: tel.cpu_pct,
            arp_step: tel.arp_step,
            is_speaker: tel.is_speaker,
            audio_ready: tel.audio_ready,
        });

        let frame = tracker.step(raw, dt);
        let out = shell.tick(&frame, dt, now_us);
        if out.request_exit {
            break;
        }
        if out.backlight_delta != 0 {
            if let Some(pct) = adjust_backlight(out.backlight_delta) {
                shell.brightness_pct = pct;
            }
        }
        for action in out.synth_actions {
            dispatch_synth_action(&audio, action);
        }
        for pkt in &out.packets {
            tx_buf.clear();
            pkt.encode(&mut tx_buf);
            let _ = sock.send_to(&tx_buf, peer);
        }

        // 4. Render 60 fps Sonido Night UI
        if let Some(ref mut w) = window {
            let snap = shell.view_model();
            render_ui(&mut canvas, &snap, (now - start).as_secs_f32());
            w.present(&canvas);
        } else {
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    eprintln!("[handy-device] clean exit");
}

/// Deterministic headless end-to-end verification against `handy-bridge`.
fn run_smoke_test(
    sock: &UdpSocket,
    peer: SocketAddr,
    shell: &mut AppShell,
    tracker: &mut InputTracker,
) {
    let start = Instant::now();
    let mut tx_buf = Vec::with_capacity(64);
    let mut rx_buf = [0u8; 1024];
    let mut midi_sent = 0usize;
    let mut pongs = 0usize;

    let _ = sock.send_to(&Packet::Ping(0).to_bytes(), peer);

    for step in 0..24 {
        let now_us = start.elapsed().as_micros() as u64;
        let mut raw = RawInput::default();
        if (2..10).contains(&step) {
            raw.left_x = 1.0;
            raw.right_y = -0.8;
        }
        if step == 12 {
            raw.buttons.set(Button::Select, true);
        }
        if step == 14 {
            raw.buttons.set(Button::DpadLeft, true);
        }
        let frame = tracker.step(raw, 1.0 / 60.0);
        let out = shell.tick(&frame, 1.0 / 60.0, now_us);
        for pkt in &out.packets {
            if matches!(pkt, Packet::MidiShort(..)) {
                midi_sent += 1;
            }
            tx_buf.clear();
            pkt.encode(&mut tx_buf);
            let _ = sock.send_to(&tx_buf, peer);
        }
        std::thread::sleep(Duration::from_millis(20));
        while let Ok((n, _)) = sock.recv_from(&mut rx_buf) {
            if let Some(pkt) = Packet::decode(&rx_buf[..n]) {
                if matches!(pkt, Packet::Pong(_)) {
                    pongs += 1;
                }
                let _ = shell.on_incoming_packet(&pkt, start.elapsed().as_micros() as u64);
            }
        }
    }
    println!(
        "SMOKE_OK midi_sent={midi_sent} pongs={pongs} rtt_ms={:?}",
        shell.rtt_ms
    );
}
