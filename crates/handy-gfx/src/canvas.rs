//! Batched 2D vector + chamfered-panel + neon-glow canvas in logical 640×480 coordinates.

use crate::font;

pub const LOGICAL_W: f32 = 640.0;
pub const LOGICAL_H: f32 = 480.0;

/// Linear/sRGB RGBA color in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Blend toward pure white (`t = 0.55` matches Sonido's `hot_core` beam).
    pub fn hot_core(self, t: f32) -> Self {
        Self {
            r: self.r + (1.0 - self.r) * t,
            g: self.g + (1.0 - self.g) * t,
            b: self.b + (1.0 - self.b) * t,
            a: self.a,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
}

/// Packed vertex `(x, y, r, g, b, a)` uploaded in a single buffer per frame.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub struct Canvas {
    verts: Vec<Vertex>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            verts: Vec::with_capacity(16_384),
        }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
    }

    pub fn vertices(&self) -> &[Vertex] {
        &self.verts
    }

    #[inline]
    fn push(&mut self, x: f32, y: f32, c: Color) {
        self.verts.push(Vertex {
            x,
            y,
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        });
    }

    #[inline]
    pub fn tri(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), col: Color) {
        self.push(a.0, a.1, col);
        self.push(b.0, b.1, col);
        self.push(c.0, c.1, col);
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        if w <= 0.0 || h <= 0.0 || col.a <= 0.001 {
            return;
        }
        let x1 = x + w;
        let y1 = y + h;
        self.tri((x, y), (x1, y), (x1, y1), col);
        self.tri((x, y), (x1, y1), (x, y1), col);
    }

    pub fn fill_rect_grad_h(&mut self, x: f32, y: f32, w: f32, h: f32, left: Color, right: Color) {
        let x1 = x + w;
        let y1 = y + h;
        self.push(x, y, left);
        self.push(x1, y, right);
        self.push(x1, y1, right);
        self.push(x, y, left);
        self.push(x1, y1, right);
        self.push(x, y1, left);
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, col: Color) {
        self.fill_rect(x, y, w, t, col);
        self.fill_rect(x, y + h - t, w, t, col);
        self.fill_rect(x, y + t, t, h - 2.0 * t, col);
        self.fill_rect(x + w - t, y + t, t, h - 2.0 * t, col);
    }

    /// Fill an octagon panel with 45° chamfered corners (Sonido design language).
    pub fn fill_chamfer(&mut self, x: f32, y: f32, w: f32, h: f32, ch: f32, col: Color) {
        let c = ch.min(w * 0.4).min(h * 0.4);
        let pts = [
            (x + c, y),
            (x + w - c, y),
            (x + w, y + c),
            (x + w, y + h - c),
            (x + w - c, y + h),
            (x + c, y + h),
            (x, y + h - c),
            (x, y + c),
        ];
        let center = (x + w * 0.5, y + h * 0.5);
        for i in 0..8 {
            self.tri(center, pts[i], pts[(i + 1) % 8], col);
        }
    }

    /// Stroke a 45° chamfered panel border.
    pub fn stroke_chamfer(&mut self, x: f32, y: f32, w: f32, h: f32, ch: f32, t: f32, col: Color) {
        let c = ch.min(w * 0.4).min(h * 0.4);
        let pts = [
            (x + c, y),
            (x + w - c, y),
            (x + w, y + c),
            (x + w, y + h - c),
            (x + w - c, y + h),
            (x + c, y + h),
            (x, y + h - c),
            (x, y + c),
            (x + c, y),
        ];
        self.polyline(&pts, t, col);
    }

    /// Draw a solid line segment of width `thickness` pixels.
    pub fn line(&mut self, p0: (f32, f32), p1: (f32, f32), thickness: f32, col: Color) {
        let dx = p1.0 - p0.0;
        let dy = p1.1 - p0.1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.001 {
            let h = thickness * 0.5;
            self.fill_rect(p0.0 - h, p0.1 - h, thickness, thickness, col);
            return;
        }
        let nx = -dy / len * (thickness * 0.5);
        let ny = dx / len * (thickness * 0.5);
        let a = (p0.0 + nx, p0.1 + ny);
        let b = (p0.0 - nx, p0.1 - ny);
        let c = (p1.0 - nx, p1.1 - ny);
        let d = (p1.0 + nx, p1.1 + ny);
        self.tri(a, b, c, col);
        self.tri(a, c, d, col);
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], thickness: f32, col: Color) {
        for pair in pts.windows(2) {
            self.line(pair[0], pair[1], thickness, col);
        }
    }

    /// Three-pass Sonido neon beam: soft colored halo -> main accent -> white-hot core.
    pub fn neon_line(&mut self, p0: (f32, f32), p1: (f32, f32), thickness: f32, col: Color) {
        self.line(p0, p1, thickness * 3.4, col.with_alpha(col.a * 0.16));
        self.line(p0, p1, thickness * 1.45, col.with_alpha(col.a * 0.85));
        self.line(p0, p1, thickness * 0.65, col.hot_core(0.60));
    }

    pub fn neon_polyline(&mut self, pts: &[(f32, f32)], thickness: f32, col: Color) {
        for pair in pts.windows(2) {
            self.line(pair[0], pair[1], thickness * 3.2, col.with_alpha(col.a * 0.14));
        }
        for pair in pts.windows(2) {
            self.line(pair[0], pair[1], thickness * 1.35, col.with_alpha(col.a * 0.85));
        }
        for pair in pts.windows(2) {
            self.line(pair[0], pair[1], thickness * 0.60, col.hot_core(0.58));
        }
    }

    pub fn fill_diamond(&mut self, cx: f32, cy: f32, r: f32, col: Color) {
        let t = (cx, cy - r);
        let ri = (cx + r, cy);
        let b = (cx, cy + r);
        let l = (cx - r, cy);
        self.tri(t, ri, b, col);
        self.tri(t, b, l, col);
    }

    pub fn neon_diamond(&mut self, cx: f32, cy: f32, r: f32, col: Color) {
        self.fill_diamond(cx, cy, r * 2.1, col.with_alpha(col.a * 0.18));
        self.fill_diamond(cx, cy, r * 1.25, col.with_alpha(col.a * 0.90));
        self.fill_diamond(cx, cy, r * 0.6, col.hot_core(0.75));
    }

    pub fn circle_outline(&mut self, cx: f32, cy: f32, r: f32, segs: usize, t: f32, col: Color) {
        let n = segs.max(8);
        let mut prev = (cx + r, cy);
        for i in 1..=n {
            let ang = (i as f32 / n as f32) * std::f32::consts::TAU;
            let cur = (cx + ang.cos() * r, cy + ang.sin() * r);
            self.line(prev, cur, t, col);
            prev = cur;
        }
    }

    /// Draw slanted Sonido Vector stroke text (titles & marquee).
    pub fn vector_text(
        &mut self,
        x: f32,
        y: f32,
        height: f32,
        slant: f32,
        thickness: f32,
        text: &str,
        col: Color,
    ) {
        let scale = height / 6.0;
        let adv = 6.0 * scale;
        let mut cx = x;
        for ch in text.chars() {
            if let Some(strokes) = font::vector_glyph(ch) {
                for stroke in strokes {
                    for pair in stroke.windows(2) {
                        let p0 = (
                            cx + pair[0].0 * scale + (6.0 - pair[0].1) * scale * slant,
                            y + pair[0].1 * scale,
                        );
                        let p1 = (
                            cx + pair[1].0 * scale + (6.0 - pair[1].1) * scale * slant,
                            y + pair[1].1 * scale,
                        );
                        self.neon_line(p0, p1, thickness, col);
                    }
                }
            }
            cx += adv;
        }
    }

    /// Draw crisp 5×7 pixel-grid monospace text (`scale = 1.0` -> 5×7 px, `2.0` -> 10×14 px).
    pub fn mono_text(&mut self, x: f32, y: f32, scale: f32, text: &str, col: Color) {
        let step = 6.0 * scale;
        let mut cx = x;
        for ch in text.chars() {
            let rows = font::mono_glyph(ch);
            for (ry, &bits) in rows.iter().enumerate() {
                if bits == 0 {
                    continue;
                }
                for rx in 0..5 {
                    if (bits & (1 << (4 - rx))) != 0 {
                        self.fill_rect(
                            cx + rx as f32 * scale,
                            y + ry as f32 * scale,
                            scale,
                            scale,
                            col,
                        );
                    }
                }
            }
            cx += step;
        }
    }

    pub fn mono_width(text: &str, scale: f32) -> f32 {
        if text.is_empty() {
            0.0
        } else {
            (text.chars().count() as f32 * 6.0 - 1.0) * scale
        }
    }

    pub fn mono_text_centered(&mut self, cx: f32, y: f32, scale: f32, text: &str, col: Color) {
        let w = Self::mono_width(text, scale);
        self.mono_text((cx - w * 0.5).round(), y, scale, text, col);
    }

    pub fn mono_text_right(&mut self, rx: f32, y: f32, scale: f32, text: &str, col: Color) {
        let w = Self::mono_width(text, scale);
        self.mono_text((rx - w).round(), y, scale, text, col);
    }
}
