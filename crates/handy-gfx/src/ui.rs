//! Sonido Night vector-arcade UI layout at 640×480.
//!
//! Tokens match `sonido/docs/DESIGN_SYSTEM.md`:
//! - void `#07060E`, panel `#100E21`, panel_hi `#1B1836`, line `#2E2952`, dim `#242042`
//! - text_primary `#F2EEFF`, text_secondary `#ABA5CF`, text_dim `#7A74A3`
//! - signal green `#3DFF9A`, yellow `#FFE14D`, red `#FF2D55`

use std::f32::consts::{FRAC_PI_2, TAU};

use handy_core::mode::{ArpVisual, AudioStatus, GuideEntry, StageLayout, ToggleBadge};
use handy_core::{AccentFamily, PadTile, ParamBar, StickBaseMode, StickState, StickView, UiSnapshot};

use crate::canvas::{Canvas, Color, LOGICAL_H, LOGICAL_W};

// Sonido Night surfaces & text
const VOID: Color = Color::hex(0x07060E);
const PANEL: Color = Color::hex(0x100E21);
const PANEL_HI: Color = Color::hex(0x1B1836);
const LINE: Color = Color::hex(0x2E2952);
const DIM: Color = Color::hex(0x242042);
const TEXT_PRIMARY: Color = Color::hex(0xF2EEFF);
const TEXT_SECONDARY: Color = Color::hex(0xABA5CF);
const TEXT_DIM: Color = Color::hex(0x7A74A3);

// Signal colors
const SIG_GREEN: Color = Color::hex(0x3DFF9A);
const SIG_YELLOW: Color = Color::hex(0xFFE14D);
const SIG_RED: Color = Color::hex(0xFF2D55);
const SIG_CYAN: Color = Color::hex(0x36E2FF);

fn family_colors(f: AccentFamily) -> (Color, Color) {
    match f {
        AccentFamily::Heat => (Color::hex(0xFF6A2B), Color::hex(0xFF2E88)),
        AccentFamily::Volt => (Color::hex(0xFFC53D), Color::hex(0xFF6A2B)),
        AccentFamily::Flux => (Color::hex(0xFF4FD8), Color::hex(0x7B5CFF)),
        AccentFamily::Echo => (Color::hex(0xA27BFF), Color::hex(0x36E2FF)),
        AccentFamily::Wave => (Color::hex(0x36E2FF), Color::hex(0x7B5CFF)),
        AccentFamily::Line => (Color::hex(0x8CFF5A), Color::hex(0x36E2FF)),
        AccentFamily::Rig => (Color::hex(0xE2D9FF), Color::hex(0xFF4FD8)),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "."
    }
}

/// Convert linear amplitude `0..1` to normalized dBFS meter fraction over `-54..0 dB`.
fn linear_to_meter(v: f32) -> f32 {
    if v <= 0.002 {
        return 0.0;
    }
    let db = 20.0 * v.log10();
    ((db + 54.0) / 54.0).clamp(0.0, 1.0)
}

/// Render a complete 640×480 Sonido Night frame from `UiSnapshot`.
pub fn render_ui(c: &mut Canvas, snap: &UiSnapshot, time_s: f32) {
    c.clear();
    let (accent, partner) = family_colors(snap.accent);

    // -----------------------------------------------------------------------
    // 1. MARQUEE HEADER (y = 0..46)
    // -----------------------------------------------------------------------
    c.fill_rect(0.0, 0.0, LOGICAL_W, 46.0, PANEL);
    c.fill_rect_grad_h(0.0, 44.0, LOGICAL_W, 2.0, partner, accent);

    // Slanted Sonido Vector wordmark
    c.vector_text(12.0, 8.0, 14.0, 0.18, 1.6, &snap.header_tag, accent);
    c.mono_text(14.0, 30.0, 1.0, &truncate(&snap.page_title, 26), TEXT_PRIMARY);

    // Center: active Patch / Rig (or Bitwig Track / Device) + badge
    let dev_label = truncate(&snap.device_name, 20);
    c.mono_text_centered(332.0, 8.0, 1.5, &dev_label, TEXT_PRIMARY);
    let sub = format!(
        "{}  |  {}",
        truncate(&snap.track_name, 14),
        truncate(&snap.page_badge, 12)
    );
    c.mono_text_centered(332.0, 28.0, 1.0, &sub, TEXT_SECONDARY);

    // Right status cluster (y = 6..40, x = 472..632)
    let bpm_str = format!("{}.{} BPM", snap.bpm_x10 / 10, snap.bpm_x10 % 10);
    if snap.is_standalone_audio {
        // Top row: ARP/LIVE pill + BPM
        let (play_txt, play_col) = if snap.playing {
            ("ARP", SIG_GREEN)
        } else {
            ("LIVE", accent)
        };
        c.fill_chamfer(478.0, 6.0, 46.0, 15.0, 3.0, play_col.with_alpha(0.16));
        c.stroke_chamfer(478.0, 6.0, 46.0, 15.0, 3.0, 1.0, play_col);
        c.mono_text_centered(501.0, 10.0, 1.0, play_txt, play_col);
        c.mono_text_right(630.0, 10.0, 1.0, &bpm_str, TEXT_PRIMARY);

        // Bottom row: Output jack (HP/SPK/OFF) + Voices (V#) + CPU %
        let (out_txt, out_col) = if !snap.audio.audio_ready {
            ("OFF", TEXT_DIM)
        } else if snap.audio.is_speaker {
            ("SPK", SIG_YELLOW)
        } else {
            ("HP", SIG_CYAN)
        };
        c.fill_chamfer(478.0, 25.0, 34.0, 15.0, 3.0, out_col.with_alpha(0.16));
        c.stroke_chamfer(478.0, 25.0, 34.0, 15.0, 3.0, 1.0, out_col);
        c.mono_text_centered(495.0, 29.0, 1.0, out_txt, out_col);

        let v_txt = format!("V{}", snap.audio.active_voices);
        let v_col = if snap.audio.active_voices > 0 {
            SIG_GREEN
        } else {
            TEXT_DIM
        };
        c.fill_chamfer(516.0, 25.0, 32.0, 15.0, 3.0, v_col.with_alpha(0.14));
        c.stroke_chamfer(516.0, 25.0, 32.0, 15.0, 3.0, 1.0, v_col);
        c.mono_text_centered(532.0, 29.0, 1.0, &v_txt, v_col);

        let cpu = snap.audio.cpu_pct;
        let cpu_col = if cpu >= 80.0 {
            SIG_RED
        } else if cpu >= 50.0 {
            SIG_YELLOW
        } else {
            SIG_GREEN
        };
        let cpu_txt = format!("CPU {:2.0}%", cpu);
        c.fill_chamfer(552.0, 25.0, 78.0, 15.0, 3.0, cpu_col.with_alpha(0.14));
        c.stroke_chamfer(552.0, 25.0, 78.0, 15.0, 3.0, 1.0, cpu_col);
        c.mono_text_centered(591.0, 29.0, 1.0, &cpu_txt, cpu_col);
    } else {
        let play_col = if snap.playing { SIG_GREEN } else { TEXT_DIM };
        c.fill_chamfer(500.0, 6.0, 56.0, 15.0, 3.0, play_col.with_alpha(0.16));
        c.stroke_chamfer(500.0, 6.0, 56.0, 15.0, 3.0, 1.0, play_col);
        c.mono_text_centered(528.0, 10.0, 1.0, if snap.playing { "PLAY" } else { "STOP" }, play_col);
        c.mono_text_right(630.0, 10.0, 1.0, &bpm_str, TEXT_PRIMARY);

        let (rtt_txt, rtt_col) = match snap.link_rtt_ms {
            Some(ms) => (format!("USB {ms:.1}MS"), SIG_GREEN),
            None => ("OPEN BITWIG".to_string(), SIG_YELLOW),
        };
        c.fill_chamfer(518.0, 25.0, 112.0, 15.0, 3.0, rtt_col.with_alpha(0.14));
        c.stroke_chamfer(518.0, 25.0, 112.0, 15.0, 3.0, 1.0, rtt_col);
        c.mono_text_centered(574.0, 29.0, 1.0, &rtt_txt, rtt_col);
    }

    // -----------------------------------------------------------------------
    // 2. MAIN STAGE (y = 52..426)
    // -----------------------------------------------------------------------
    match snap.layout {
        StageLayout::SonidoPlay => {
            draw_scope_card(
                c,
                12.0,
                52.0,
                516.0,
                96.0,
                &snap.audio.scope,
                accent,
                &format!("SCOPE // {}", truncate(&snap.track_name, 16)),
                if snap.rig_bypassed {
                    Some(("BYPASS", SIG_RED))
                } else {
                    Some(("SONIDO DSP", partner))
                },
            );
            draw_led_meters(c, 536.0, 52.0, 92.0, 96.0, &snap.audio);
            draw_pad_grid_4x2(c, 12.0, 156.0, 616.0, 142.0, &snap.tiles);
            draw_xy_pad_compact(c, 12.0, 306.0, 304.0, 118.0, &snap.left_stick, time_s);
            draw_xy_pad_compact(c, 324.0, 306.0, 304.0, 118.0, &snap.right_stick, time_s);
        }
        StageLayout::SonidoSynth => {
            draw_param_list_panel(
                c,
                12.0,
                52.0,
                310.0,
                372.0,
                "SYNTH ENGINE",
                &snap.params,
                snap.selected_param_idx,
                accent,
            );
            draw_scope_card(
                c,
                332.0,
                52.0,
                214.0,
                118.0,
                &snap.audio.scope,
                accent,
                "WAVEFORM",
                None,
            );
            draw_led_meters(c, 554.0, 52.0, 74.0, 118.0, &snap.audio);
            draw_xy_pad_compact(c, 332.0, 178.0, 296.0, 120.0, &snap.left_stick, time_s);
            draw_xy_pad_compact(c, 332.0, 306.0, 296.0, 118.0, &snap.right_stick, time_s);
        }
        StageLayout::SonidoFxRig => {
            draw_rig_header_card(
                c,
                12.0,
                52.0,
                616.0,
                76.0,
                &snap.rig_chain,
                snap.rig_morph,
                snap.rig_bypassed,
                accent,
                partner,
            );
            draw_macro_strip(c, 12.0, 136.0, 446.0, 170.0, &snap.params);
            for (idx, tog) in snap.rig_toggles.iter().take(2).enumerate() {
                let ty = 136.0 + idx as f32 * 89.0;
                let selected = snap.selected_param_idx == 6 + idx;
                draw_toggle_card(c, 466.0, ty, 162.0, 81.0, idx, tog, selected, accent);
            }
            draw_scope_card(
                c,
                12.0,
                314.0,
                516.0,
                110.0,
                &snap.audio.scope,
                accent,
                &format!("FX OUT // {}", truncate(&snap.device_name, 18)),
                if snap.rig_bypassed {
                    Some(("BYPASSED", SIG_RED))
                } else {
                    Some(("WET ACTIVE", SIG_GREEN))
                },
            );
            draw_led_meters(c, 536.0, 314.0, 92.0, 110.0, &snap.audio);
        }
        StageLayout::SonidoArp => {
            if let Some(ref arp) = snap.arp_visual {
                draw_euclidean_ring_card(
                    c,
                    12.0,
                    52.0,
                    276.0,
                    372.0,
                    arp,
                    &snap.audio,
                    accent,
                    partner,
                    time_s,
                );
                let arp_rows = build_arp_param_bars(arp);
                draw_param_list_panel(
                    c,
                    298.0,
                    52.0,
                    330.0,
                    246.0,
                    "ARP & EUCLIDEAN",
                    &arp_rows,
                    arp.selected_row,
                    accent,
                );
            }
            draw_xy_pad_mini(c, 298.0, 306.0, 161.0, 118.0, &snap.left_stick, time_s);
            draw_xy_pad_mini(c, 467.0, 306.0, 161.0, 118.0, &snap.right_stick, time_s);
        }
        StageLayout::DualXyMacros => {
            draw_xy_pad(c, 12.0, 54.0, 302.0, 254.0, &snap.left_stick, time_s);
            draw_xy_pad(c, 326.0, 54.0, 302.0, 254.0, &snap.right_stick, time_s);
            draw_macro_strip(c, 12.0, 316.0, 616.0, 108.0, &snap.params);
        }
        StageLayout::ChordPads => {
            draw_pad_grid_4x2(c, 12.0, 54.0, 386.0, 370.0, &snap.tiles);
            draw_xy_pad(c, 408.0, 54.0, 220.0, 180.0, &snap.left_stick, time_s);
            draw_xy_pad(c, 408.0, 244.0, 220.0, 180.0, &snap.right_stick, time_s);
        }
        StageLayout::PerformFx => {
            draw_xy_pad(c, 12.0, 54.0, 302.0, 210.0, &snap.left_stick, time_s);
            draw_xy_pad(c, 326.0, 54.0, 302.0, 210.0, &snap.right_stick, time_s);
            draw_pad_grid_4x2(c, 12.0, 272.0, 616.0, 152.0, &snap.tiles);
        }
    }

    // -----------------------------------------------------------------------
    // 3. FOOTER STATUS BAR (y = 432..480)
    // -----------------------------------------------------------------------
    c.fill_rect(0.0, 432.0, LOGICAL_W, 48.0, PANEL);
    c.fill_rect(0.0, 432.0, LOGICAL_W, 1.0, LINE);
    c.mono_text(12.0, 440.0, 1.5, &truncate(&snap.status_left, 28), accent);
    c.mono_text_right(628.0, 443.0, 1.0, &truncate(&snap.status_right, 44), TEXT_SECONDARY);
    c.mono_text(12.0, 462.0, 1.0, &truncate(&snap.hints, 86), TEXT_DIM);
    let bl = format!("BL {}%", snap.brightness_pct);
    c.mono_text_right(628.0, 462.0, 1.0, &bl, TEXT_DIM);

    // -----------------------------------------------------------------------
    // 4. TOP-LAYER OVERLAYS (Hold-FN Guide & START Mode Picker Drawer)
    // -----------------------------------------------------------------------
    if !snap.fn_guide.is_empty() {
        draw_fn_guide_overlay(c, &snap.page_title, &snap.fn_guide, accent);
    }
    if let Some((ref labels, cursor)) = snap.mode_drawer {
        draw_mode_drawer_overlay(c, labels, cursor, accent);
    }
}

// ===========================================================================
// Pocket Sonido Widgets: Oscilloscope, LED Meters, Rig Header, Toggles, Ring
// ===========================================================================

#[allow(clippy::too_many_arguments)]
fn draw_scope_card(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    samples: &[f32; 128],
    accent: Color,
    title: &str,
    badge: Option<(&str, Color)>,
) {
    c.fill_chamfer(x, y, w, h, 7.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 7.0, 1.2, accent.with_alpha(0.65));

    c.mono_text(x + 10.0, y + 6.0, 1.0, title, TEXT_SECONDARY);
    if let Some((txt, col)) = badge {
        let bw = (Canvas::mono_width(txt, 1.0) + 12.0).max(50.0);
        let bx = x + w - bw - 8.0;
        c.fill_chamfer(bx, y + 4.0, bw, 13.0, 3.0, col.with_alpha(0.18));
        c.stroke_chamfer(bx, y + 4.0, bw, 13.0, 3.0, 1.0, col);
        c.mono_text_centered(bx + bw * 0.5, y + 7.0, 1.0, txt, col);
    }

    let gx = x + 8.0;
    let gy = y + 20.0;
    let gw = w - 16.0;
    let gh = h - 27.0;
    c.fill_rect(gx, gy, gw, gh, VOID);
    c.stroke_rect(gx, gy, gw, gh, 1.0, LINE);

    // Subtle oscilloscope graticule + center zero line
    let mid_y = gy + gh * 0.5;
    c.line((gx, mid_y), (gx + gw, mid_y), 1.0, LINE);
    c.line((gx, gy + gh * 0.25), (gx + gw, gy + gh * 0.25), 1.0, DIM.with_alpha(0.55));
    c.line((gx, gy + gh * 0.75), (gx + gw, gy + gh * 0.75), 1.0, DIM.with_alpha(0.55));
    for i in 1..4 {
        let vx = gx + gw * (i as f32 / 4.0);
        c.line((vx, gy), (vx, gy + gh), 1.0, DIM.with_alpha(0.5));
    }

    // Trigger-stabilized zero-crossing start for steady periodic waveforms
    let mut start_idx = 0usize;
    for i in 1..64 {
        if samples[i - 1] <= 0.0 && samples[i] > 0.0 {
            start_idx = i;
            break;
        }
    }
    let count = 64usize;
    let amp_h = gh * 0.44;
    let mut pts = Vec::with_capacity(count);
    for i in 0..count {
        let s = samples[(start_idx + i).min(samples.len() - 1)].clamp(-1.0, 1.0);
        let px = gx + 3.0 + (i as f32 / (count - 1) as f32) * (gw - 6.0);
        let py = mid_y - s * amp_h;
        pts.push((px, py));
    }
    c.neon_polyline(&pts, 1.5, accent);
}

fn draw_led_meters(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, audio: &AudioStatus) {
    c.fill_chamfer(x, y, w, h, 7.0, PANEL);
    let border = if audio.clipped { SIG_RED } else { LINE };
    c.stroke_chamfer(x, y, w, h, 7.0, if audio.clipped { 1.6 } else { 1.1 }, border);

    // Top CLIP pill or OUT label
    if audio.clipped {
        c.fill_chamfer(x + 8.0, y + 4.0, w - 16.0, 13.0, 3.0, SIG_RED.with_alpha(0.30));
        c.stroke_chamfer(x + 8.0, y + 4.0, w - 16.0, 13.0, 3.0, 1.0, SIG_RED);
        c.mono_text_centered(x + w * 0.5, y + 7.0, 1.0, "CLIP", SIG_RED);
    } else {
        c.mono_text_centered(x + w * 0.5, y + 6.0, 1.0, "OUT dB", TEXT_DIM);
    }

    let segs = 14usize;
    let bar_top = y + 20.0;
    let bar_h = h - 34.0;
    let gap = 1.5;
    let seg_h = ((bar_h - (segs as f32 - 1.0) * gap) / segs as f32).max(1.5);

    let bar_w = ((w - 28.0) * 0.5).max(12.0);
    let lx = x + 10.0;
    let rx = x + w - 10.0 - bar_w;

    let channels = [
        (lx, linear_to_meter(audio.rms_l), linear_to_meter(audio.peak_l), "L"),
        (rx, linear_to_meter(audio.rms_r), linear_to_meter(audio.peak_r), "R"),
    ];

    for (bx, rms_n, pk_n, lbl) in channels {
        let lit_rms = (rms_n * segs as f32).round() as usize;
        let pk_seg = (pk_n * segs as f32).ceil() as usize;
        for s in 0..segs {
            let frac = (s + 1) as f32 / segs as f32;
            let base_col = if frac > 0.88 {
                SIG_RED
            } else if frac > 0.68 {
                SIG_YELLOW
            } else {
                SIG_GREEN
            };
            let sy = bar_top + bar_h - (s as f32 + 1.0) * seg_h - s as f32 * gap;
            let col = if s < lit_rms {
                base_col
            } else if pk_seg > 0 && s + 1 == pk_seg {
                base_col.hot_core(0.55)
            } else {
                DIM
            };
            c.fill_rect(bx, sy, bar_w, seg_h, col);
        }
        c.mono_text_centered(bx + bar_w * 0.5, y + h - 11.0, 1.0, lbl, TEXT_SECONDARY);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_param_list_panel(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    params: &[ParamBar],
    selected_idx: usize,
    accent: Color,
) {
    c.fill_chamfer(x, y, w, h, 8.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 8.0, 1.2, accent.with_alpha(0.65));
    c.mono_text(x + 12.0, y + 8.0, 1.0, title, TEXT_PRIMARY);
    c.mono_text_right(x + w - 10.0, y + 8.0, 1.0, "DPAD:EDIT", TEXT_DIM);

    if params.is_empty() {
        return;
    }
    let count = params.len().min(6);
    let top = y + 24.0;
    let avail_h = h - 32.0;
    let gap = 5.0;
    let row_h = (avail_h - gap * (count as f32 - 1.0)) / count as f32;

    for (i, p) in params.iter().take(count).enumerate() {
        let ry = top + i as f32 * (row_h + gap);
        let sel = p.active || i == selected_idx;
        let (acc, _) = family_colors(p.accent);
        c.fill_chamfer(x + 8.0, ry, w - 16.0, row_h, 5.0, if sel { PANEL_HI } else { VOID });
        c.stroke_chamfer(
            x + 8.0,
            ry,
            w - 16.0,
            row_h,
            5.0,
            if sel { 1.8 } else { 1.0 },
            if sel { acc } else { LINE },
        );

        let label = if sel {
            format!("> {}", p.label)
        } else {
            format!("  {}", p.label)
        };
        c.mono_text(x + 14.0, ry + 6.0, 1.0, &truncate(&label, 14), if sel { acc } else { TEXT_SECONDARY });
        c.mono_text_right(
            x + w - 16.0,
            ry + 6.0,
            1.0,
            &truncate(&p.display, 18),
            if sel { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );

        // Horizontal 20-segment LED progress bar
        let segs = 20usize;
        let bx = x + 16.0;
        let bw = w - 32.0;
        let by = ry + row_h - 11.0;
        let bh = 5.0;
        let seg_gap = 2.0;
        let seg_w = (bw - (segs as f32 - 1.0) * seg_gap) / segs as f32;
        let lit = (p.value.clamp(0.0, 1.0) * segs as f32).round() as usize;
        for s in 0..segs {
            let sx = bx + s as f32 * (seg_w + seg_gap);
            let col = if s < lit {
                if sel { acc } else { acc.with_alpha(0.55) }
            } else {
                DIM
            };
            c.fill_rect(sx, by, seg_w, bh, col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rig_header_card(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    chain: &[String],
    morph: f32,
    bypassed: bool,
    accent: Color,
    partner: Color,
) {
    c.fill_chamfer(x, y, w, h, 8.0, PANEL);
    c.stroke_chamfer(
        x,
        y,
        w,
        h,
        8.0,
        1.4,
        if bypassed { SIG_RED } else { accent.with_alpha(0.75) },
    );

    // Top row: FX Signal Flow Chips
    let mut cx = x + 12.0;
    let cy = y + 9.0;
    c.mono_text(cx, cy + 4.0, 1.0, "SYNTH ->", TEXT_DIM);
    cx += 54.0;
    if chain.is_empty() {
        c.fill_chamfer(cx, cy, 130.0, 16.0, 3.0, SIG_GREEN.with_alpha(0.14));
        c.stroke_chamfer(cx, cy, 130.0, 16.0, 3.0, 1.0, SIG_GREEN);
        c.mono_text_centered(cx + 65.0, cy + 4.0, 1.0, "DRY DIRECT", SIG_GREEN);
    } else {
        for (i, fx) in chain.iter().take(6).enumerate() {
            let lbl = truncate(fx, 10);
            let pw = (Canvas::mono_width(&lbl, 1.0) + 14.0).max(46.0);
            if cx + pw > x + w - 90.0 {
                break;
            }
            let chip_col = if bypassed { TEXT_DIM } else if i % 2 == 0 { accent } else { partner };
            c.fill_chamfer(cx, cy, pw, 16.0, 3.0, chip_col.with_alpha(0.16));
            c.stroke_chamfer(cx, cy, pw, 16.0, 3.0, 1.0, chip_col);
            c.mono_text_centered(cx + pw * 0.5, cy + 4.0, 1.0, &lbl, if bypassed { TEXT_DIM } else { TEXT_PRIMARY });
            cx += pw + 4.0;
            if i + 1 < chain.len() && cx + 16.0 < x + w - 90.0 {
                c.mono_text(cx, cy + 4.0, 1.0, "->", TEXT_DIM);
                cx += 16.0;
            }
        }
    }

    // Top-right bypass status badge
    let (b_txt, b_col) = if bypassed {
        ("BYPASSED", SIG_RED)
    } else {
        ("FX ON", SIG_GREEN)
    };
    c.fill_chamfer(x + w - 76.0, cy, 66.0, 16.0, 3.0, b_col.with_alpha(0.18));
    c.stroke_chamfer(x + w - 76.0, cy, 66.0, 16.0, 3.0, 1.0, b_col);
    c.mono_text_centered(x + w - 43.0, cy + 4.0, 1.0, b_txt, b_col);

    // Bottom row: A <-> B Morph horizontal slider
    let my = y + 36.0;
    c.mono_text(x + 12.0, my + 2.0, 1.0, "SCENE A", partner);
    c.mono_text_right(x + w - 12.0, my + 2.0, 1.0, "SCENE B", accent);
    let m_pct = format!("MORPH {:3.0}%", morph.clamp(0.0, 1.0) * 100.0);
    c.mono_text_centered(x + w * 0.5, my + 2.0, 1.0, &m_pct, TEXT_PRIMARY);

    let track_x = x + 12.0;
    let track_y = y + 52.0;
    let track_w = w - 24.0;
    let track_h = 12.0;
    c.fill_rect(track_x, track_y, track_w, track_h, VOID);
    c.stroke_rect(track_x, track_y, track_w, track_h, 1.0, LINE);
    let fill_w = (track_w - 4.0) * morph.clamp(0.0, 1.0);
    if fill_w > 1.0 {
        c.fill_rect_grad_h(track_x + 2.0, track_y + 2.0, fill_w, track_h - 4.0, partner, accent);
    }
    let puck_x = track_x + 2.0 + fill_w;
    c.neon_diamond(puck_x, track_y + track_h * 0.5, 5.5, accent);
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_card(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    idx: usize,
    tog: &ToggleBadge,
    selected: bool,
    accent: Color,
) {
    c.fill_chamfer(x, y, w, h, 6.0, if selected { PANEL_HI } else { PANEL });
    c.stroke_chamfer(
        x,
        y,
        w,
        h,
        6.0,
        if selected { 1.8 } else { 1.0 },
        if selected { accent } else { LINE },
    );

    let btn_hint = if idx == 0 { "Y / T1" } else { "X / T3" };
    c.mono_text(x + 8.0, y + 7.0, 1.0, btn_hint, if selected { accent } else { TEXT_DIM });
    c.mono_text_right(x + w - 8.0, y + 7.0, 1.0, &truncate(&tog.name, 14), TEXT_PRIMARY);

    let gap = 5.0;
    let pw = (w - 16.0 - gap * 2.0) / 3.0;
    let py = y + 26.0;
    let ph = h - 35.0;
    for (p, lbl) in tog.labels.iter().enumerate() {
        let px = x + 8.0 + p as f32 * (pw + gap);
        let active = usize::from(tog.position) == p;
        let col = if active { accent } else { LINE };
        c.fill_chamfer(
            px,
            py,
            pw,
            ph,
            4.0,
            if active { accent.with_alpha(0.24) } else { VOID },
        );
        c.stroke_chamfer(px, py, pw, ph, 4.0, if active { 1.6 } else { 1.0 }, col);
        c.mono_text_centered(
            px + pw * 0.5,
            py + ph * 0.5 - 3.5,
            1.0,
            &truncate(lbl, 7),
            if active { TEXT_PRIMARY } else { TEXT_DIM },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_euclidean_ring_card(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    arp: &ArpVisual,
    audio: &AudioStatus,
    accent: Color,
    partner: Color,
    time_s: f32,
) {
    c.fill_chamfer(x, y, w, h, 8.0, PANEL);
    let border = if arp.enabled { SIG_GREEN } else { accent.with_alpha(0.65) };
    c.stroke_chamfer(x, y, w, h, 8.0, if arp.enabled { 1.8 } else { 1.2 }, border);

    c.mono_text(x + 12.0, y + 8.0, 1.0, "EUCLIDEAN RING", TEXT_PRIMARY);
    let st_txt = if arp.enabled { "RUNNING" } else { "STANDBY" };
    let st_col = if arp.enabled { SIG_GREEN } else { TEXT_DIM };
    c.mono_text_right(x + w - 12.0, y + 8.0, 1.0, st_txt, st_col);

    let cx = x + w * 0.5;
    let cy = y + 148.0;
    let radius = 92.0;

    // Concentric subtle radar rings
    c.circle_outline(cx, cy, radius, 48, 1.1, LINE);
    c.circle_outline(cx, cy, radius * 0.56, 36, 1.0, DIM.with_alpha(0.65));

    let steps = usize::from(arp.steps.max(2));
    let live_step = audio.arp_step % steps;

    // Gather Euclidean hit positions to connect rhythmic polygon
    let mut hit_pts: Vec<(f32, f32)> = Vec::new();
    for s in 0..steps {
        let ang = -FRAC_PI_2 + (s as f32 / steps as f32) * TAU;
        let pt = (cx + ang.cos() * radius, cy + ang.sin() * radius);
        if arp.step_pulses.get(s).copied().unwrap_or(true) {
            hit_pts.push(pt);
        }
    }
    if hit_pts.len() >= 2 {
        hit_pts.push(hit_pts[0]);
        c.polyline(&hit_pts, 1.3, partner.with_alpha(if arp.enabled { 0.55 } else { 0.25 }));
    }

    // Draw step nodes around circle
    for s in 0..steps {
        let ang = -FRAC_PI_2 + (s as f32 / steps as f32) * TAU;
        let px = cx + ang.cos() * radius;
        let py = cy + ang.sin() * radius;
        let is_hit = arp.step_pulses.get(s).copied().unwrap_or(true);
        let is_cur = arp.enabled && s == live_step;

        if is_cur {
            c.neon_line((cx, cy), (px, py), 1.4, SIG_GREEN);
            c.neon_diamond(px, py, 7.5, SIG_GREEN);
        } else if is_hit {
            c.neon_diamond(px, py, 4.8, accent);
        } else {
            c.fill_diamond(px, py, 3.0, DIM);
        }
    }

    // Center hub telemetry
    let pulse = if arp.enabled {
        0.7 + 0.3 * (time_s * 6.0).sin()
    } else {
        1.0
    };
    let hub_txt = if arp.enabled { "ARP ON" } else { "L2:ARP" };
    c.mono_text_centered(cx, cy - 18.0, 1.5, hub_txt, if arp.enabled { SIG_GREEN.with_alpha(pulse) } else { TEXT_DIM });
    c.mono_text_centered(cx, cy + 2.0, 1.0, &truncate(&arp.pattern_name, 14), TEXT_PRIMARY);
    let div_bpm = format!("{} @ {:.0} BPM", arp.division_label, arp.bpm);
    c.mono_text_centered(cx, cy + 16.0, 1.0, &div_bpm, TEXT_SECONDARY);

    if arp.latched {
        c.fill_chamfer(cx - 42.0, cy + 30.0, 84.0, 15.0, 3.0, SIG_YELLOW.with_alpha(0.22));
        c.stroke_chamfer(cx - 42.0, cy + 30.0, 84.0, 15.0, 3.0, 1.0, SIG_YELLOW);
        c.mono_text_centered(cx, cy + 34.0, 1.0, "CHORD HOLD", SIG_YELLOW);
    }

    // Bottom live mini-oscilloscope inside ring card
    draw_scope_card(
        c,
        x + 10.0,
        y + h - 84.0,
        w - 20.0,
        74.0,
        &audio.scope,
        accent,
        "ARP OUTPUT",
        None,
    );
}

fn build_arp_param_bars(arp: &ArpVisual) -> Vec<ParamBar> {
    let pat_frac = match arp.pattern_name.as_str() {
        "UP" => 1.0 / 6.0,
        "DOWN" => 2.0 / 6.0,
        "UP-DOWN" => 3.0 / 6.0,
        "RANDOM" => 4.0 / 6.0,
        "CHORD PULSE" => 5.0 / 6.0,
        _ => 1.0,
    };
    let div_frac = match arp.division_label.as_str() {
        "1/4" => 0.25,
        "1/8" => 0.50,
        "1/8T" => 0.75,
        _ => 1.0,
    };
    vec![
        ParamBar {
            label: "PATTERN".into(),
            value: pat_frac,
            display: arp.pattern_name.clone(),
            active: arp.selected_row == 0,
            accent: AccentFamily::Volt,
        },
        ParamBar {
            label: "EUCLID HITS".into(),
            value: f32::from(arp.hits) / f32::from(arp.steps.max(1)),
            display: format!("{} PULSES", arp.hits),
            active: arp.selected_row == 1,
            accent: AccentFamily::Heat,
        },
        ParamBar {
            label: "EUCLID STEPS".into(),
            value: f32::from(arp.steps) / 16.0,
            display: format!("{} STEPS", arp.steps),
            active: arp.selected_row == 2,
            accent: AccentFamily::Echo,
        },
        ParamBar {
            label: "TEMPO BPM".into(),
            value: ((arp.bpm - 45.0) / 175.0).clamp(0.0, 1.0),
            display: format!("{:.0} BPM", arp.bpm),
            active: arp.selected_row == 3,
            accent: AccentFamily::Line,
        },
        ParamBar {
            label: "DIVISION".into(),
            value: div_frac,
            display: arp.division_label.clone(),
            active: arp.selected_row == 4,
            accent: AccentFamily::Wave,
        },
        ParamBar {
            label: "OCTAVES".into(),
            value: f32::from(arp.octave_span) / 3.0,
            display: format!("{} OCT", arp.octave_span),
            active: arp.selected_row == 5,
            accent: AccentFamily::Flux,
        },
    ]
}

// ===========================================================================
// Overlays: Hold-FN Visual Button Guide & START Mode Picker Drawer
// ===========================================================================

fn draw_fn_guide_overlay(c: &mut Canvas, title: &str, entries: &[GuideEntry], accent: Color) {
    c.fill_rect(0.0, 0.0, LOGICAL_W, LOGICAL_H, VOID.with_alpha(0.88));
    let x = 36.0;
    let y = 52.0;
    let w = LOGICAL_W - 72.0;
    let h = LOGICAL_H - 104.0;
    c.fill_chamfer(x, y, w, h, 10.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 10.0, 2.0, accent);

    c.vector_text(x + 16.0, y + 12.0, 13.0, 0.16, 1.5, "BUTTON GUIDE", accent);
    c.mono_text_right(x + w - 16.0, y + 16.0, 1.0, &truncate(title, 26), TEXT_SECONDARY);
    c.fill_rect(x + 12.0, y + 34.0, w - 24.0, 1.0, LINE);

    let mut ry = y + 44.0;
    let row_step = ((h - 76.0) / entries.len().max(1) as f32).min(30.0);
    for entry in entries.iter().take(11) {
        c.fill_chamfer(x + 16.0, ry, 146.0, 20.0, 4.0, accent.with_alpha(0.16));
        c.stroke_chamfer(x + 16.0, ry, 146.0, 20.0, 4.0, 1.0, accent.with_alpha(0.8));
        c.mono_text_centered(x + 89.0, ry + 6.5, 1.0, &truncate(&entry.control, 20), TEXT_PRIMARY);
        c.mono_text(x + 174.0, ry + 6.5, 1.0, &truncate(&entry.action, 56), TEXT_PRIMARY);
        ry += row_step;
    }

    c.mono_text_centered(
        LOGICAL_W * 0.5,
        y + h - 18.0,
        1.0,
        "RELEASE FN TO RETURN  |  FN+UP/DOWN: BRIGHTNESS  |  FN+START: EXIT",
        TEXT_DIM,
    );
}

fn draw_mode_drawer_overlay(c: &mut Canvas, labels: &[String], cursor: usize, accent: Color) {
    c.fill_rect(0.0, 0.0, LOGICAL_W, LOGICAL_H, VOID.with_alpha(0.76));
    let x = 22.0;
    let y = 160.0;
    let w = LOGICAL_W - 44.0;
    let h = 156.0;
    c.fill_chamfer(x, y, w, h, 10.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 10.0, 2.0, accent);

    c.mono_text_centered(LOGICAL_W * 0.5, y + 14.0, 1.5, "JUMP TO MODE", accent);

    let n = labels.len().max(1);
    let gap = 8.0;
    let cw = (w - 28.0 - gap * (n as f32 - 1.0)) / n as f32;
    let cy = y + 42.0;
    let ch = 76.0;

    for (i, lbl) in labels.iter().enumerate() {
        let cx = x + 14.0 + i as f32 * (cw + gap);
        let sel = i == cursor;
        let col = if i == labels.len().saturating_sub(1) {
            SIG_CYAN
        } else {
            accent
        };
        c.fill_chamfer(cx, cy, cw, ch, 7.0, if sel { col.with_alpha(0.28) } else { VOID });
        c.stroke_chamfer(
            cx,
            cy,
            cw,
            ch,
            7.0,
            if sel { 2.2 } else { 1.1 },
            if sel { col.hot_core(0.45) } else { LINE },
        );
        c.mono_text_centered(
            cx + cw * 0.5,
            cy + ch * 0.5 - 6.0,
            1.5,
            &truncate(lbl, 8),
            if sel { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        let sub = if i + 1 == labels.len() { "USB DAW" } else { "SONIDO" };
        c.mono_text_centered(cx + cw * 0.5, cy + ch - 15.0, 1.0, sub, if sel { col } else { TEXT_DIM });
    }

    c.mono_text_centered(
        LOGICAL_W * 0.5,
        y + h - 20.0,
        1.0,
        "DPAD LEFT/RIGHT: PICK    A / SELECT: GO    B / START: CANCEL",
        TEXT_SECONDARY,
    );
}

// ===========================================================================
// XY Pads (Full, Compact Wide, Mini Square), Macro Strip & Pad Grid
// ===========================================================================

fn draw_xy_glass_contents(
    c: &mut Canvas,
    gx: f32,
    gy: f32,
    gw: f32,
    gh: f32,
    st: &StickView,
    state_col: Color,
    partner: Color,
) {
    c.fill_rect(gx, gy, gw, gh, VOID);
    c.stroke_rect(gx, gy, gw, gh, 1.0, LINE);

    for i in 1..4 {
        let f = i as f32 / 4.0;
        let col = if i == 2 { LINE } else { DIM.with_alpha(0.6) };
        c.line((gx + gw * f, gy), (gx + gw * f, gy + gh), 1.0, col);
        c.line((gx, gy + gh * f), (gx + gw, gy + gh * f), 1.0, col);
    }

    let map_pt = |nx: f32, ny: f32| -> (f32, f32) {
        (
            gx + 5.0 + nx.clamp(0.0, 1.0) * (gw - 10.0),
            gy + 5.0 + (1.0 - ny.clamp(0.0, 1.0)) * (gh - 10.0),
        )
    };

    if st.loop_orbit.len() >= 2 {
        let pts: Vec<(f32, f32)> = st.loop_orbit.iter().map(|&(px, py)| map_pt(px, py)).collect();
        let orbit_col = if st.state == StickState::Recording {
            SIG_RED
        } else {
            partner
        };
        c.neon_polyline(&pts, 1.2, orbit_col.with_alpha(0.75));
        if st.state == StickState::Looping {
            c.line(*pts.last().unwrap(), pts[0], 1.1, orbit_col.with_alpha(0.45));
        }
    }

    if st.trail.len() >= 2 {
        let n = st.trail.len();
        for i in 1..n {
            let frac = i as f32 / n as f32;
            let p0 = map_pt(st.trail[i - 1].0, st.trail[i - 1].1);
            let p1 = map_pt(st.trail[i].0, st.trail[i].1);
            let a = frac * frac * 0.85;
            c.line(p0, p1, 1.0 + 2.2 * frac, state_col.with_alpha(a * 0.35));
            c.line(p0, p1, 0.8 + 0.8 * frac, state_col.hot_core(0.45).with_alpha(a));
        }
    }

    let (px, py) = map_pt(st.x, st.y);
    c.line((gx, py), (gx + gw, py), 1.0, state_col.with_alpha(0.28));
    c.line((px, gy), (px, gy + gh), 1.0, state_col.with_alpha(0.28));
    if st.state == StickState::Latched {
        c.circle_outline(px, py, 10.0, 16, 1.4, SIG_YELLOW);
    } else if st.state == StickState::Looping {
        c.circle_outline(px, py, 9.0, 16, 1.4, SIG_GREEN);
    }
    c.neon_diamond(px, py, 4.8, state_col);
}

fn stick_state_color(st: &StickView, accent: Color) -> Color {
    match st.state {
        StickState::Recording => SIG_RED,
        StickState::Looping => SIG_GREEN,
        StickState::Latched => SIG_YELLOW,
        StickState::Active => accent,
    }
}

fn stick_badge_text(st: &StickView) -> String {
    match st.state {
        StickState::Recording => "REC LOOP".to_string(),
        StickState::Looping => format!("LOOP {:.1}X", st.loop_speed),
        StickState::Latched => "LATCHED".to_string(),
        StickState::Active => match st.base_mode {
            StickBaseMode::Nudge => "NUDGE".to_string(),
            StickBaseMode::Pad => "PAD".to_string(),
        },
    }
}

/// Wide horizontal compact XY pad (`~300×118`): square CRT glass on left, clean readouts on right.
fn draw_xy_pad_compact(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, st: &StickView, time_s: f32) {
    let (accent, partner) = family_colors(st.accent);
    let state_col = stick_state_color(st, accent);

    c.fill_chamfer(x, y, w, h, 7.0, PANEL);
    c.stroke_chamfer(
        x,
        y,
        w,
        h,
        7.0,
        if st.state != StickState::Active { 1.8 } else { 1.2 },
        state_col.with_alpha(if st.state == StickState::Active { 0.65 } else { 0.95 }),
    );

    let glass_s = (h - 16.0).min(110.0);
    draw_xy_glass_contents(c, x + 8.0, y + 8.0, glass_s, glass_s, st, state_col, partner);

    let rx = x + glass_s + 16.0;
    let rw = w - glass_s - 24.0;
    c.mono_text(rx, y + 10.0, 1.0, &truncate(&st.title, 20), TEXT_PRIMARY);

    let badge = stick_badge_text(st);
    let bw = (Canvas::mono_width(&badge, 1.0) + 10.0).max(44.0).min(rw);
    let pulse = if st.state == StickState::Recording {
        0.5 + 0.5 * (time_s * 10.0).sin()
    } else {
        1.0
    };
    c.fill_chamfer(rx, y + 24.0, bw, 14.0, 3.0, state_col.with_alpha(0.18 * pulse));
    c.stroke_chamfer(rx, y + 24.0, bw, 14.0, 3.0, 1.0, state_col.with_alpha(0.85 * pulse));
    c.mono_text_centered(rx + bw * 0.5, y + 28.0, 1.0, &badge, state_col);

    // X & Y readouts + mini bars
    let x_row = y + 48.0;
    c.mono_text(rx, x_row, 1.0, &format!("X {}", truncate(&st.x_label, 12)), TEXT_SECONDARY);
    c.mono_text_right(x + w - 10.0, x_row, 1.0, &truncate(&st.x_display, 8), TEXT_PRIMARY);
    c.fill_rect(rx, x_row + 11.0, rw, 5.0, VOID);
    c.fill_rect(rx, x_row + 11.0, rw * st.x.clamp(0.0, 1.0), 5.0, accent);

    let y_row = y + 76.0;
    c.mono_text(rx, y_row, 1.0, &format!("Y {}", truncate(&st.y_label, 12)), TEXT_SECONDARY);
    c.mono_text_right(x + w - 10.0, y_row, 1.0, &truncate(&st.y_display, 8), TEXT_PRIMARY);
    c.fill_rect(rx, y_row + 11.0, rw, 5.0, VOID);
    c.fill_rect(rx, y_row + 11.0, rw * st.y.clamp(0.0, 1.0), 5.0, partner);
}

/// Ultra-compact XY pad (`~161×118`) used in the Arp bottom-right row.
fn draw_xy_pad_mini(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, st: &StickView, _time_s: f32) {
    let (accent, partner) = family_colors(st.accent);
    let state_col = stick_state_color(st, accent);

    c.fill_chamfer(x, y, w, h, 6.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 6.0, 1.2, state_col.with_alpha(0.65));
    c.mono_text(x + 8.0, y + 6.0, 1.0, &truncate(&st.title, 18), TEXT_PRIMARY);

    let gx = x + 8.0;
    let gy = y + 18.0;
    let gw = w - 16.0;
    let gh = h - 42.0;
    draw_xy_glass_contents(c, gx, gy, gw, gh, st, state_col, partner);

    let rx = x + 8.0;
    let x_txt = format!("{}:{}", truncate(&st.x_label, 6), truncate(&st.x_display, 5));
    let y_txt = format!("{}:{}", truncate(&st.y_label, 6), truncate(&st.y_display, 5));
    c.mono_text(rx, y + h - 20.0, 1.0, &x_txt, TEXT_PRIMARY);
    c.mono_text(rx, y + h - 10.0, 1.0, &y_txt, TEXT_SECONDARY);
}

fn draw_xy_pad(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, st: &StickView, time_s: f32) {
    let (accent, partner) = family_colors(st.accent);
    let state_col = stick_state_color(st, accent);

    c.fill_chamfer(x, y, w, h, 8.0, PANEL);
    c.stroke_chamfer(
        x,
        y,
        w,
        h,
        8.0,
        if st.shifted || st.state != StickState::Active { 2.0 } else { 1.2 },
        state_col.with_alpha(if st.state == StickState::Active { 0.65 } else { 0.95 }),
    );

    c.mono_text(x + 10.0, y + 8.0, 1.0, &truncate(&st.title, 14), TEXT_PRIMARY);

    let badge = stick_badge_text(st);
    let bw = (Canvas::mono_width(&badge, 1.0) + 12.0).max(46.0);
    let bx = x + w - bw - 8.0;
    let pulse = if st.state == StickState::Recording {
        0.5 + 0.5 * (time_s * 10.0).sin()
    } else {
        1.0
    };
    c.fill_chamfer(bx, y + 5.0, bw, 14.0, 3.0, state_col.with_alpha(0.18 * pulse));
    c.stroke_chamfer(bx, y + 5.0, bw, 14.0, 3.0, 1.0, state_col.with_alpha(0.85 * pulse));
    c.mono_text_centered(bx + bw * 0.5, y + 9.0, 1.0, &badge, state_col);

    draw_xy_glass_contents(
        c,
        x + 10.0,
        y + 24.0,
        w - 20.0,
        h - 52.0,
        st,
        state_col,
        partner,
    );

    let ry = y + h - 22.0;
    let x_txt = format!("X:{} {}", truncate(&st.x_label, 10), truncate(&st.x_display, 7));
    let y_txt = format!("Y:{} {}", truncate(&st.y_label, 10), truncate(&st.y_display, 7));
    c.mono_text(x + 10.0, ry, 1.0, &x_txt, TEXT_PRIMARY);
    c.mono_text(x + 10.0, ry + 11.0, 1.0, &y_txt, TEXT_SECONDARY);
}

fn draw_macro_strip(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, params: &[ParamBar]) {
    c.fill_chamfer(x, y, w, h, 6.0, PANEL);
    c.stroke_chamfer(x, y, w, h, 6.0, 1.0, LINE);
    if params.is_empty() {
        return;
    }
    let cols = params.len().min(8);
    let gap = 6.0;
    let cell_w = (w - 16.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let segs = 12;

    for (i, p) in params.iter().take(8).enumerate() {
        let cx = x + 8.0 + i as f32 * (cell_w + gap);
        let cy = y + 7.0;
        let ch = h - 14.0;
        let (acc, _) = family_colors(p.accent);
        let border = if p.active { acc } else { LINE };
        c.fill_chamfer(cx, cy, cell_w, ch, 4.0, if p.active { PANEL_HI } else { VOID });
        c.stroke_chamfer(cx, cy, cell_w, ch, 4.0, if p.active { 1.6 } else { 1.0 }, border);

        let num = format!("K{}", i + 1);
        c.mono_text(cx + 4.0, cy + 4.0, 1.0, &num, if p.active { acc } else { TEXT_DIM });
        c.mono_text_centered(
            cx + cell_w * 0.5,
            cy + 15.0,
            1.0,
            &truncate(&p.label, 9),
            if p.active { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );

        let bar_x = cx + 6.0;
        let bar_w = cell_w - 12.0;
        let bar_y = cy + 29.0;
        let bar_h = ch - 46.0;
        let seg_h = (bar_h - (segs as f32 - 1.0) * 1.5) / segs as f32;
        let lit = (p.value.clamp(0.0, 1.0) * segs as f32).round() as usize;
        for s in 0..segs {
            let sy = bar_y + bar_h - (s as f32 + 1.0) * seg_h - s as f32 * 1.5;
            let col = if s < lit {
                if p.active { acc } else { acc.with_alpha(0.6) }
            } else {
                DIM
            };
            c.fill_rect(bar_x, sy, bar_w, seg_h.max(1.5), col);
        }

        c.mono_text_centered(
            cx + cell_w * 0.5,
            cy + ch - 12.0,
            1.0,
            &truncate(&p.display, 9),
            TEXT_PRIMARY,
        );
    }
}

fn draw_pad_grid_4x2(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, tiles: &[PadTile]) {
    let cols = 4;
    let rows = 2;
    let gap = 8.0;
    let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let ch = (h - gap * (rows as f32 - 1.0)) / rows as f32;

    for (i, t) in tiles.iter().take(8).enumerate() {
        let col_i = i % cols;
        let row_i = i / cols;
        let tx = x + col_i as f32 * (cw + gap);
        let ty = y + row_i as f32 * (ch + gap);
        let (acc, _) = family_colors(t.accent);

        let bg = if t.active {
            acc.with_alpha(0.28)
        } else {
            PANEL
        };
        let border = if t.latched {
            SIG_YELLOW
        } else if t.active {
            acc.hot_core(0.45)
        } else {
            acc.with_alpha(0.45)
        };
        c.fill_chamfer(tx, ty, cw, ch, 7.0, bg);
        c.stroke_chamfer(tx, ty, cw, ch, 7.0, if t.active { 2.2 } else { 1.1 }, border);

        c.fill_rect(tx + 8.0, ty + 6.0, 22.0, 12.0, VOID);
        c.mono_text_centered(tx + 19.0, ty + 9.0, 1.0, &t.button_hint, TEXT_SECONDARY);

        if t.latched {
            c.mono_text_right(tx + cw - 8.0, ty + 9.0, 1.0, "HOLD", SIG_YELLOW);
        }

        let scale = if ch > 90.0 { 2.0 } else { 1.5 };
        c.mono_text_centered(
            tx + cw * 0.5,
            ty + ch * 0.5 - 5.0,
            scale,
            &truncate(&t.label, 8),
            if t.active { TEXT_PRIMARY } else { acc },
        );
        c.mono_text_centered(
            tx + cw * 0.5,
            ty + ch - 13.0,
            1.0,
            &truncate(&t.sublabel, 10),
            TEXT_DIM,
        );
    }
}
