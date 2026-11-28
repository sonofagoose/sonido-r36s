//! `handy-bridge`: Laptop daemon bridging Black R36S (UDP over USB-Ethernet)
//! to a native bidirectional virtual ALSA/PipeWire MIDI port (`"Handy MIDI"`).

use std::ffi::CString;
use std::net::{SocketAddr, UdpSocket};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use alsa::poll::Descriptors;
use alsa::seq::{EvCtrl, EvNote, Event, EventType, PortCap, PortType, Seq};
use alsa::Direction;
use handy_proto::{DEFAULT_PORT, Packet, bitwig_sync_sysex, parse_bitwig_sysex};

static STOP_FLAG: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sig(_sig: libc::c_int) {
    STOP_FLAG.store(true, Ordering::SeqCst);
}

struct Args {
    bind_port: u16,
    peer_addr: Option<SocketAddr>,
    auto_discover: bool,
    verbose: bool,
    port_name: String,
}

fn parse_args() -> Args {
    let mut unit: Option<u16> = None;
    let mut local = false;
    let mut explicit_peer: Option<String> = None;
    let mut bind_port = DEFAULT_PORT;
    let mut verbose = false;
    let mut port_name = "Handy MIDI".to_string();

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--unit" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    unit = Some(v);
                }
            }
            "--local" => local = true,
            "--peer" => {
                explicit_peer = it.next();
            }
            "--bind" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    bind_port = v;
                }
            }
            "--name" => {
                if let Some(v) = it.next() {
                    port_name = v;
                }
            }
            "-v" | "--verbose" => verbose = true,
            "-h" | "--help" => {
                eprintln!(
                    "handy-bridge [--unit N] [--local] [--peer IP:PORT] [--bind PORT] [--name 'Handy MIDI'] [-v]"
                );
                std::process::exit(0);
            }
            other => eprintln!("unknown option: {other}"),
        }
    }

    let (peer_addr, auto_discover) = if let Some(s) = explicit_peer {
        (s.parse().ok(), false)
    } else if local {
        (format!("127.0.0.1:{}", DEFAULT_PORT + 1).parse().ok(), false)
    } else if let Some(u) = unit {
        (format!("10.36.{u}.1:{DEFAULT_PORT}").parse().ok(), false)
    } else {
        (None, true)
    };

    Args {
        bind_port,
        peer_addr,
        auto_discover,
        verbose,
        port_name,
    }
}

/// Discover any connected R36S USB-Ethernet gadget units via laptop-side MAC `02:36:00:00:NN:02`.
fn discover_r36s_peers() -> Vec<SocketAddr> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/sys/class/net") else {
        return out;
    };
    for entry in rd.flatten() {
        let addr_path = entry.path().join("address");
        let Ok(mac) = std::fs::read_to_string(addr_path) else {
            continue;
        };
        let mac = mac.trim().to_ascii_lowercase();
        let parts: Vec<&str> = mac.split(':').collect();
        if parts.len() == 6
            && parts[0] == "02"
            && parts[1] == "36"
            && parts[2] == "00"
            && parts[3] == "00"
            && parts[5] == "02"
        {
            if let Ok(unit) = u8::from_str_radix(parts[4], 16) {
                if let Ok(sa) = format!("10.36.{unit}.1:{DEFAULT_PORT}").parse::<SocketAddr>() {
                    if !out.contains(&sa) {
                        out.push(sa);
                    }
                }
            }
        }
    }
    out
}

fn emit_midi_short(seq: &Seq, port: i32, bytes: [u8; 3], len: u8) {
    if len == 0 {
        return;
    }
    let status = bytes[0];
    let hi = status & 0xF0;
    let ch = status & 0x0F;

    let mut ev = match hi {
        0x80 if len >= 3 => Event::new(
            EventType::Noteoff,
            &EvNote {
                channel: ch,
                note: bytes[1] & 0x7F,
                velocity: bytes[2] & 0x7F,
                off_velocity: 0,
                duration: 0,
            },
        ),
        0x90 if len >= 3 => Event::new(
            EventType::Noteon,
            &EvNote {
                channel: ch,
                note: bytes[1] & 0x7F,
                velocity: bytes[2] & 0x7F,
                off_velocity: 0,
                duration: 0,
            },
        ),
        0xB0 if len >= 3 => Event::new(
            EventType::Controller,
            &EvCtrl {
                channel: ch,
                param: (bytes[1] & 0x7F) as u32,
                value: (bytes[2] & 0x7F) as i32,
            },
        ),
        0xC0 if len >= 2 => Event::new(
            EventType::Pgmchange,
            &EvCtrl {
                channel: ch,
                param: 0,
                value: (bytes[1] & 0x7F) as i32,
            },
        ),
        0xD0 if len >= 2 => Event::new(
            EventType::Chanpress,
            &EvCtrl {
                channel: ch,
                param: 0,
                value: (bytes[1] & 0x7F) as i32,
            },
        ),
        0xE0 if len >= 3 => {
            let v14 = ((bytes[1] & 0x7F) as i32) | (((bytes[2] & 0x7F) as i32) << 7);
            Event::new(
                EventType::Pitchbend,
                &EvCtrl {
                    channel: ch,
                    param: 0,
                    value: v14 - 8192,
                },
            )
        }
        0xF0 => match status {
            0xF8 => Event::new(EventType::Clock, &()),
            0xFA => Event::new(EventType::Start, &()),
            0xFB => Event::new(EventType::Continue, &()),
            0xFC => Event::new(EventType::Stop, &()),
            _ => return,
        },
        _ => return,
    };

    ev.set_source(port);
    ev.set_subs();
    ev.set_direct();
    let _ = seq.event_output_direct(&mut ev);
}

fn emit_sysex(seq: &Seq, port: i32, payload: &[u8]) {
    let mut framed = Vec::with_capacity(payload.len() + 2);
    if payload.first() != Some(&0xF0) {
        framed.push(0xF0);
    }
    framed.extend_from_slice(payload);
    if framed.last() != Some(&0xF7) {
        framed.push(0xF7);
    }
    let mut ev = Event::new_ext(EventType::Sysex, &framed[..]);
    ev.set_source(port);
    ev.set_subs();
    ev.set_direct();
    let _ = seq.event_output_direct(&mut ev);
}

fn main() {
    unsafe {
        libc::signal(libc::SIGINT, handle_sig as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_sig as *const () as libc::sighandler_t);
    }

    let args = parse_args();

    // Open virtual ALSA Sequencer client (automatically bridged into PipeWire -> Bitwig Studio)
    let seq = Seq::open(None, None, true).expect("failed to open ALSA sequencer (/dev/snd/seq)");
    let client_name = CString::new("Handy").unwrap();
    seq.set_client_name(&client_name)
        .expect("set_client_name failed");
    let port_cname = CString::new(args.port_name.as_str()).unwrap();
    let port = seq
        .create_simple_port(
            &port_cname,
            PortCap::READ | PortCap::SUBS_READ | PortCap::WRITE | PortCap::SUBS_WRITE,
            PortType::MIDI_GENERIC | PortType::APPLICATION,
        )
        .expect("create_simple_port failed");
    let client_id = seq.client_id().unwrap_or(-1);

    let sock = UdpSocket::bind(("0.0.0.0", args.bind_port))
        .unwrap_or_else(|e| panic!("failed to bind UDP :{}: {e}", args.bind_port));
    sock.set_nonblocking(true).expect("set_nonblocking");

    let mut peer = args.peer_addr;
    let mode_desc = if args.auto_discover {
        "auto-discover (R36S USB)".to_string()
    } else {
        format!("{peer:?}")
    };
    eprintln!(
        "[handy-bridge] ALSA port '{}:{port}' ('{}') ready | UDP :{} | peer={}",
        client_id, args.port_name, args.bind_port, mode_desc
    );

    let seq_fds = (&seq, Some(Direction::Capture))
        .get()
        .expect("alsa poll descriptors");
    let mut pollfds = Vec::with_capacity(1 + seq_fds.len());
    pollfds.push(libc::pollfd {
        fd: sock.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    });
    pollfds.extend_from_slice(&seq_fds);

    let mut rx_buf = [0u8; 1024];
    let mut sysex_acc: Vec<u8> = Vec::with_capacity(128);
    let mut tx_count: u64 = 0;
    let mut rx_meta_count: u64 = 0;
    let start = Instant::now();
    let mut last_stat = start;
    let mut last_punch = start - std::time::Duration::from_secs(5);
    let mut last_rx = start - std::time::Duration::from_secs(10);
    let mut linked = false;

    let mut input = seq.input();

    while !STOP_FLAG.load(Ordering::Relaxed) {
        // Drop link state if console was unplugged/swapped so auto-discovery finds the new unit
        if args.auto_discover && linked && last_rx.elapsed().as_secs() >= 4 {
            eprintln!("[handy-bridge] handheld timed out; scanning for connected R36S...");
            linked = false;
            peer = None;
        }

        // Send outbound UDP keepalive to connected R36S so Linux stateful firewall (conntrack)
        // automatically allows bidirectional UDP :36134 without firewall rules.
        let punch_interval_ms = if linked { 2000 } else { 400 };
        if last_punch.elapsed().as_millis() >= punch_interval_ms {
            last_punch = Instant::now();
            let ping = Packet::Ping(start.elapsed().as_micros() as u64).to_bytes();
            if let Some(dest) = peer {
                let _ = sock.send_to(&ping, dest);
            } else if args.auto_discover {
                for dest in discover_r36s_peers() {
                    let _ = sock.send_to(&ping, dest);
                }
            }
        }

        for pfd in &mut pollfds {
            pfd.revents = 0;
        }
        let rc = unsafe {
            libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 50)
        };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            eprintln!("[handy-bridge] poll error: {err}");
            break;
        }

        // 1. UDP -> ALSA MIDI (R36S -> Bitwig Studio)
        while let Ok((n, from)) = sock.recv_from(&mut rx_buf) {
            last_rx = Instant::now();
            if !linked || peer != Some(from) {
                eprintln!("[handy-bridge] linked to handheld at {from}");
                peer = Some(from);
                linked = true;
            }
            let Some(pkt) = Packet::decode(&rx_buf[..n]) else {
                continue;
            };
            match pkt {
                Packet::MidiShort(bytes, len) => {
                    emit_midi_short(&seq, port, bytes, len);
                    tx_count += 1;
                    if args.verbose {
                        eprintln!(
                            "[dev->daw] {:02X?}",
                            &bytes[..len.min(3) as usize]
                        );
                    }
                }
                Packet::MidiSysEx(payload) => {
                    emit_sysex(&seq, port, &payload);
                    tx_count += 1;
                    if args.verbose {
                        eprintln!("[dev->daw] SYSEX {}B", payload.len());
                    }
                }
                Packet::Ping(us) => {
                    let pong = Packet::Pong(us).to_bytes();
                    let _ = sock.send_to(&pong, from);
                }
                Packet::RequestSync => {
                    let req = bitwig_sync_sysex();
                    emit_sysex(&seq, port, &req);
                    if args.verbose {
                        eprintln!("[dev->daw] REQUEST_SYNC");
                    }
                }
                Packet::Pong(_) | Packet::DawMeta(_) => {}
            }
        }

        // 2. ALSA MIDI -> UDP (Bitwig Studio -> Black R36S screen feedback)
        loop {
            match input.event_input_pending(true) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let Ok(ev) = input.event_input() else {
                break;
            };
            match ev.get_type() {
                EventType::Sysex => {
                    if let Some(chunk) = ev.get_ext() {
                        if chunk.first() == Some(&0xF0) {
                            sysex_acc.clear();
                        }
                        sysex_acc.extend_from_slice(chunk);
                        if sysex_acc.last() == Some(&0xF7) {
                            if let Some(meta) = parse_bitwig_sysex(&sysex_acc) {
                                rx_meta_count += 1;
                                if args.verbose {
                                    eprintln!("[daw->dev] {meta:?}");
                                }
                                if let Some(dest) = peer {
                                    let frame = Packet::DawMeta(meta).to_bytes();
                                    let _ = sock.send_to(&frame, dest);
                                }
                            }
                            sysex_acc.clear();
                        }
                    }
                }
                EventType::Controller => {
                    if let Some(ctrl) = ev.get_data::<EvCtrl>() {
                        if let Some(dest) = peer {
                            let pkt = Packet::MidiShort(
                                [
                                    0xB0 | (ctrl.channel & 0x0F),
                                    (ctrl.param & 0x7F) as u8,
                                    (ctrl.value & 0x7F) as u8,
                                ],
                                3,
                            );
                            let _ = sock.send_to(&pkt.to_bytes(), dest);
                        }
                    }
                }
                _ => {}
            }
        }

        if args.verbose && last_stat.elapsed().as_secs() >= 10 {
            last_stat = Instant::now();
            eprintln!(
                "[handy-bridge] uptime={}s midi_out={tx_count} daw_meta={rx_meta_count}",
                start.elapsed().as_secs()
            );
        }
    }

    eprintln!("[handy-bridge] shutdown cleanly");
}
