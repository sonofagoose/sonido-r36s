//! Shared wire protocol between `handy-device` (R36S) and `handy-bridge` (laptop).
//!
//! Packets ride over the USB-C CDC-ECM Ethernet link (~0.47 ms RTT) via UDP.
//! This crate has zero external dependencies so it compiles fast everywhere.

/// Default UDP port for both device and bridge.
pub const DEFAULT_PORT: u16 = 36134;

/// 4-byte packet magic header.
pub const MAGIC: [u8; 4] = *b"HNDY";

/// Protocol version.
pub const VERSION: u8 = 1;

/// SysEx prefix (after F0, before kind byte):
/// `0x7D` = educational/development manufacturer ID, followed by `"HN"`.
pub const SYSEX_PREFIX: [u8; 3] = [0x7D, 0x48, 0x4E];

/// SysEx kind IDs exchanged with `Handy.control.js`.
pub mod sysex_kind {
    pub const TRACK_NAME: u8 = 0x01;
    pub const DEVICE_NAME: u8 = 0x02;
    pub const PAGE_INFO: u8 = 0x03;
    pub const PARAM_INFO: u8 = 0x04;
    pub const TRANSPORT: u8 = 0x05;
    pub const REQUEST_SYNC: u8 = 0x06;
}

/// Structured Bitwig DAW feedback decoded from Bitwig SysEx.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DawMetaUpdate {
    TrackName(String),
    DeviceName(String),
    PageInfo {
        index: u8,
        count: u8,
        name: String,
    },
    ParamInfo {
        slot: u8,
        value: u8,
        name: String,
        display: String,
    },
    Transport {
        playing: bool,
        bpm_x10: u16,
    },
}

/// Top-level UDP frame exchanged between device and bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    /// Short MIDI message (1..=3 bytes: status, data1, data2).
    MidiShort([u8; 3], u8),
    /// Raw SysEx payload (excluding leading 0xF0 and trailing 0xF7).
    MidiSysEx(Vec<u8>),
    /// Latency / keepalive ping carrying sender's monotonic microseconds.
    Ping(u64),
    /// Echo of a `Ping` timestamp.
    Pong(u64),
    /// Request DAW controller script to resend all metadata.
    RequestSync,
    /// Decoded Bitwig DAW metadata update.
    DawMeta(DawMetaUpdate),
}

const TAG_MIDI_SHORT: u8 = 1;
const TAG_MIDI_SYSEX: u8 = 2;
const TAG_PING: u8 = 3;
const TAG_PONG: u8 = 4;
const TAG_REQUEST_SYNC: u8 = 5;
const TAG_DAW_META: u8 = 6;

/// Expected byte length for a standard MIDI status byte (1..=3), or 0 if unsupported/SysEx.
pub fn midi_short_len(status: u8) -> u8 {
    match status & 0xF0 {
        0x80 | 0x90 | 0xA0 | 0xB0 | 0xE0 => 3,
        0xC0 | 0xD0 => 2,
        0xF0 => match status {
            0xF1 | 0xF3 => 2,
            0xF2 => 3,
            0xF6 | 0xF8 | 0xFA | 0xFB | 0xFC | 0xFE | 0xFF => 1,
            _ => 0,
        },
        _ => 0,
    }
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(255);
    out.push(len as u8);
    out.extend_from_slice(&bytes[..len]);
}

fn read_str<'a>(buf: &'a [u8], pos: &mut usize) -> Option<String> {
    let len = *buf.get(*pos)? as usize;
    *pos += 1;
    let slice = buf.get(*pos..*pos + len)?;
    *pos += len;
    Some(String::from_utf8_lossy(slice).into_owned())
}

impl Packet {
    /// Encode packet into `out` (appends).
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        match self {
            Packet::MidiShort(bytes, len) => {
                out.push(TAG_MIDI_SHORT);
                let n = (*len).min(3);
                out.push(n);
                out.extend_from_slice(&bytes[..n as usize]);
            }
            Packet::MidiSysEx(payload) => {
                out.push(TAG_MIDI_SYSEX);
                let len = payload.len().min(512) as u16;
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&payload[..len as usize]);
            }
            Packet::Ping(us) => {
                out.push(TAG_PING);
                out.extend_from_slice(&us.to_le_bytes());
            }
            Packet::Pong(us) => {
                out.push(TAG_PONG);
                out.extend_from_slice(&us.to_le_bytes());
            }
            Packet::RequestSync => {
                out.push(TAG_REQUEST_SYNC);
            }
            Packet::DawMeta(meta) => {
                out.push(TAG_DAW_META);
                match meta {
                    DawMetaUpdate::TrackName(s) => {
                        out.push(sysex_kind::TRACK_NAME);
                        push_str(out, s);
                    }
                    DawMetaUpdate::DeviceName(s) => {
                        out.push(sysex_kind::DEVICE_NAME);
                        push_str(out, s);
                    }
                    DawMetaUpdate::PageInfo { index, count, name } => {
                        out.push(sysex_kind::PAGE_INFO);
                        out.push(*index);
                        out.push(*count);
                        push_str(out, name);
                    }
                    DawMetaUpdate::ParamInfo {
                        slot,
                        value,
                        name,
                        display,
                    } => {
                        out.push(sysex_kind::PARAM_INFO);
                        out.push(*slot);
                        out.push(*value);
                        push_str(out, name);
                        push_str(out, display);
                    }
                    DawMetaUpdate::Transport { playing, bpm_x10 } => {
                        out.push(sysex_kind::TRANSPORT);
                        out.push(u8::from(*playing));
                        out.extend_from_slice(&bpm_x10.to_le_bytes());
                    }
                }
            }
        }
    }

    /// Convenience helper returning a freshly allocated encoded frame.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(32);
        self.encode(&mut buf);
        buf
    }

    /// Decode a packet from raw UDP bytes.
    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 6 || buf[0..4] != MAGIC || buf[4] != VERSION {
            return None;
        }
        let tag = buf[5];
        let mut pos = 6;
        match tag {
            TAG_MIDI_SHORT => {
                let n = *buf.get(pos)?;
                pos += 1;
                if n == 0 || n > 3 || buf.len() < pos + n as usize {
                    return None;
                }
                let mut bytes = [0u8; 3];
                bytes[..n as usize].copy_from_slice(&buf[pos..pos + n as usize]);
                Some(Packet::MidiShort(bytes, n))
            }
            TAG_MIDI_SYSEX => {
                let lo = *buf.get(pos)?;
                let hi = *buf.get(pos + 1)?;
                pos += 2;
                let len = u16::from_le_bytes([lo, hi]) as usize;
                let payload = buf.get(pos..pos + len)?;
                Some(Packet::MidiSysEx(payload.to_vec()))
            }
            TAG_PING => {
                let raw: [u8; 8] = buf.get(pos..pos + 8)?.try_into().ok()?;
                Some(Packet::Ping(u64::from_le_bytes(raw)))
            }
            TAG_PONG => {
                let raw: [u8; 8] = buf.get(pos..pos + 8)?.try_into().ok()?;
                Some(Packet::Pong(u64::from_le_bytes(raw)))
            }
            TAG_REQUEST_SYNC => Some(Packet::RequestSync),
            TAG_DAW_META => {
                let kind = *buf.get(pos)?;
                pos += 1;
                let meta = match kind {
                    sysex_kind::TRACK_NAME => DawMetaUpdate::TrackName(read_str(buf, &mut pos)?),
                    sysex_kind::DEVICE_NAME => DawMetaUpdate::DeviceName(read_str(buf, &mut pos)?),
                    sysex_kind::PAGE_INFO => {
                        let index = *buf.get(pos)?;
                        let count = *buf.get(pos + 1)?;
                        pos += 2;
                        let name = read_str(buf, &mut pos)?;
                        DawMetaUpdate::PageInfo { index, count, name }
                    }
                    sysex_kind::PARAM_INFO => {
                        let slot = *buf.get(pos)?;
                        let value = *buf.get(pos + 1)?;
                        pos += 2;
                        let name = read_str(buf, &mut pos)?;
                        let display = read_str(buf, &mut pos)?;
                        DawMetaUpdate::ParamInfo {
                            slot,
                            value,
                            name,
                            display,
                        }
                    }
                    sysex_kind::TRANSPORT => {
                        let playing = *buf.get(pos)? != 0;
                        let lo = *buf.get(pos + 1)?;
                        let hi = *buf.get(pos + 2)?;
                        DawMetaUpdate::Transport {
                            playing,
                            bpm_x10: u16::from_le_bytes([lo, hi]),
                        }
                    }
                    _ => return None,
                };
                Some(Packet::DawMeta(meta))
            }
            _ => None,
        }
    }
}

/// Build the raw framed SysEx message (`F0 7D 48 4E 06 F7`) asking Bitwig to dump its current state.
pub fn bitwig_sync_sysex() -> [u8; 6] {
    [
        0xF0,
        SYSEX_PREFIX[0],
        SYSEX_PREFIX[1],
        SYSEX_PREFIX[2],
        sysex_kind::REQUEST_SYNC,
        0xF7,
    ]
}

fn clean_ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            let c = b & 0x7F;
            if (0x20..=0x7E).contains(&c) {
                c as char
            } else {
                ' '
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Parse a Bitwig Handy SysEx message (either framed `F0 ... F7` or unframed payload).
///
/// Format:
/// - Track:     `7D 48 4E 01 <ascii...>`
/// - Device:    `7D 48 4E 02 <ascii...>`
/// - Page:      `7D 48 4E 03 <idx:7b> <cnt:7b> <ascii...>`
/// - Param:     `7D 48 4E 04 <slot:7b> <val:7b> <name ascii> 0x00 <display ascii>`
/// - Transport: `7D 48 4E 05 <playing:0/1> <bpm_hi:7b> <bpm_lo:7b>` (14-bit `bpm_x10`)
pub fn parse_bitwig_sysex(raw: &[u8]) -> Option<DawMetaUpdate> {
    let mut body = raw;
    if body.first() == Some(&0xF0) {
        body = &body[1..];
    }
    if body.last() == Some(&0xF7) {
        body = &body[..body.len() - 1];
    }
    if body.len() < 4 || body[0..3] != SYSEX_PREFIX {
        return None;
    }
    let kind = body[3];
    let rest = &body[4..];
    match kind {
        sysex_kind::TRACK_NAME => Some(DawMetaUpdate::TrackName(clean_ascii(rest))),
        sysex_kind::DEVICE_NAME => Some(DawMetaUpdate::DeviceName(clean_ascii(rest))),
        sysex_kind::PAGE_INFO => {
            if rest.len() < 2 {
                return None;
            }
            Some(DawMetaUpdate::PageInfo {
                index: rest[0] & 0x7F,
                count: rest[1] & 0x7F,
                name: clean_ascii(&rest[2..]),
            })
        }
        sysex_kind::PARAM_INFO => {
            if rest.len() < 2 {
                return None;
            }
            let slot = rest[0] & 0x7F;
            let value = rest[1] & 0x7F;
            let text = &rest[2..];
            let (name_b, disp_b) = match text.iter().position(|&b| b == 0x00) {
                Some(sep) => (&text[..sep], &text[sep + 1..]),
                None => (text, &[][..]),
            };
            Some(DawMetaUpdate::ParamInfo {
                slot,
                value,
                name: clean_ascii(name_b),
                display: clean_ascii(disp_b),
            })
        }
        sysex_kind::TRANSPORT => {
            if rest.len() < 3 {
                return None;
            }
            let playing = (rest[0] & 0x01) != 0;
            let bpm_x10 = (((rest[1] & 0x7F) as u16) << 7) | ((rest[2] & 0x7F) as u16);
            Some(DawMetaUpdate::Transport { playing, bpm_x10 })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_packets() {
        let cases = vec![
            Packet::MidiShort([0xB0, 74, 100], 3),
            Packet::MidiShort([0xC0, 5, 0], 2),
            Packet::MidiShort([0xF8, 0, 0], 1),
            Packet::MidiSysEx(vec![0x7D, 0x48, 0x4E, 0x06]),
            Packet::Ping(123_456_789),
            Packet::Pong(987_654_321),
            Packet::RequestSync,
            Packet::DawMeta(DawMetaUpdate::TrackName("Lead Synth".into())),
            Packet::DawMeta(DawMetaUpdate::DeviceName("Sonido Graph Player".into())),
            Packet::DawMeta(DawMetaUpdate::PageInfo {
                index: 1,
                count: 4,
                name: "Macros".into(),
            }),
            Packet::DawMeta(DawMetaUpdate::ParamInfo {
                slot: 3,
                value: 92,
                name: "Shimmer".into(),
                display: "72%".into(),
            }),
            Packet::DawMeta(DawMetaUpdate::Transport {
                playing: true,
                bpm_x10: 1245,
            }),
        ];
        for pkt in cases {
            let bytes = pkt.to_bytes();
            let decoded = Packet::decode(&bytes).expect("decode failed");
            assert_eq!(decoded, pkt);
        }
    }

    #[test]
    fn malformed_packets_rejected() {
        assert_eq!(Packet::decode(&[]), None);
        assert_eq!(Packet::decode(b"BAD!"), None);
        assert_eq!(Packet::decode(b"HNDY\x02\x05"), None); // wrong version
        assert_eq!(Packet::decode(b"HNDY\x01\x01\x04\x90\x3C\x7F"), None); // bad midi len
        assert_eq!(Packet::decode(b"HNDY\x01\x03\x01\x02"), None); // truncated ping
    }

    #[test]
    fn parse_bitwig_sysex_messages() {
        let mut param = vec![0xF0, 0x7D, 0x48, 0x4E, sysex_kind::PARAM_INFO, 2, 64];
        param.extend_from_slice(b"Cutoff");
        param.push(0x00);
        param.extend_from_slice(b"1.8 kHz");
        param.push(0xF7);
        assert_eq!(
            parse_bitwig_sysex(&param),
            Some(DawMetaUpdate::ParamInfo {
                slot: 2,
                value: 64,
                name: "Cutoff".into(),
                display: "1.8 kHz".into(),
            })
        );

        // 128.5 BPM -> 1285 = (10 << 7) | 5
        let tr = [0xF0, 0x7D, 0x48, 0x4E, sysex_kind::TRANSPORT, 1, 10, 5, 0xF7];
        assert_eq!(
            parse_bitwig_sysex(&tr),
            Some(DawMetaUpdate::Transport {
                playing: true,
                bpm_x10: 1285,
            })
        );
    }
}
