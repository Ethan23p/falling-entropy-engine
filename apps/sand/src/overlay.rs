//! Overlays: the small reusable pieces the zoo draws data with, meant to return as targeted
//! overlays in the full engine. A visual tag is data pointing at something (a chip on a leader
//! line); a badge is data directly on something; a region is a field's soft extent.

use engine::glam::Vec2;
use engine::{Shapes, rgba};

pub const INK: u32 = 0xeeeef2;
pub const MUTED: u32 = 0x8a8f9c;
pub const SURFACE: u32 = 0x1b1f2a;
pub const PANEL: u32 = 0x11141b;
pub const NOTE_INK: u32 = 0x8fd3e6;
pub const BACKDROP: u32 = 0x08090c;

/// The highlight's colour at `time`: a pulse from yellow to orange and back.
pub fn pulse(time: f32) -> u32 {
    let t = (time * 3.0).sin() * 0.5 + 0.5;
    mix(0xffd23f, 0xff8a2a, t)
}

/// `a` toward `b` by `t`, as 0xRRGGBB.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s & 0xff) as f32 * (1.0 - t) + (b >> s & 0xff) as f32 * t) as u32;
    ch(a, 16) << 16 | ch(a, 8) << 8 | ch(a, 0)
}

/// A straight line from `a` to `b`.
pub fn line(shapes: &mut Shapes, a: Vec2, b: Vec2, width: f32, color: [f32; 4]) {
    let d = b - a;
    shapes.rounded_rect((a + b) * 0.5, Vec2::new(d.length(), width), width * 0.5, color).rotate(d.y.atan2(d.x));
}

/// An arrow from `from` to `to`, its head two strokes swept back from the tip.
pub fn arrow(shapes: &mut Shapes, from: Vec2, to: Vec2, width: f32, color: [f32; 4]) {
    let d = to - from;
    if d.length() < width {
        return;
    }
    let dir = d.normalize();
    let head = (d.length() * 0.35).min(width * 5.0);
    line(shapes, from, to - dir * width * 0.5, width, color);
    for side in [-1.0f32, 1.0] {
        let back = Vec2::from_angle(side * 2.6).rotate(dir);
        line(shapes, to, to + back * head, width, color);
    }
}

/// A badge: a tiny label sitting on something, as if part of it.
pub fn badge(shapes: &mut Shapes, center: Vec2, text: &str, size: f32, lit: Option<u32>) {
    let w = (shapes.text_width(size, text) + size * 0.6).max(size * 1.3);
    let chip = shapes.rounded_rect(center, Vec2::new(w, size * 1.3), size * 0.65, rgba(SURFACE, 0.95));
    match lit {
        Some(c) => chip.outline(size * 0.12, rgba(c, 1.0)),
        None => chip.outline(size * 0.06, rgba(INK, 0.5)),
    };
    shapes.text(center, size * 0.8, text, rgba(INK, 1.0));
}

/// A chip of text whose left edge's middle is `left`; returns its width.
pub fn chip(shapes: &mut Shapes, left: Vec2, text: &str, size: f32, ink: u32, lit: Option<u32>) -> f32 {
    let w = shapes.text_width(size, text) + size * 0.9;
    let h = size * 1.45;
    let c = left + Vec2::new(w * 0.5, 0.0);
    let r = shapes.rounded_rect(c, Vec2::new(w, h), size * 0.35, rgba(PANEL, 0.92));
    match lit {
        Some(l) => r.outline(size * 0.12, rgba(l, 1.0)),
        None => r.outline(size * 0.05, rgba(MUTED, 0.6)),
    };
    shapes.text(c, size, text, rgba(ink, 1.0));
    w
}

/// A hexagon's corner `k` around `c`; it is `scale` across its flat sides.
pub fn hex_corner(c: Vec2, scale: f32, k: usize) -> Vec2 {
    let angle = std::f32::consts::FRAC_PI_6 + k as f32 * std::f32::consts::FRAC_PI_3;
    c + Vec2::from_angle(angle) * (scale / 3f32.sqrt())
}

/// A filled hexagon: three opaque bands across it.
pub fn hex_fill(shapes: &mut Shapes, c: Vec2, scale: f32, color: u32) {
    let band = Vec2::new(scale, scale / 3f32.sqrt());
    for k in 0..3 {
        shapes.rect(c, band, rgba(color, 1.0)).rotate(k as f32 * std::f32::consts::FRAC_PI_3);
    }
}

pub fn hex_outline(shapes: &mut Shapes, c: Vec2, scale: f32, width: f32, color: [f32; 4]) {
    for k in 0..6 {
        line(shapes, hex_corner(c, scale, k), hex_corner(c, scale, k + 1), width, color);
    }
}

/// One of the six triangles a hexagon is made of: from its center to its side `k`, counting from the right.
/// It is built of bars along that side, each reaching from it to where the triangle is that wide.
pub fn sixth_fill(shapes: &mut Shapes, c: Vec2, scale: f32, k: usize, color: u32) {
    let angle = k as f32 * std::f32::consts::FRAC_PI_3;
    let (out, high) = (Vec2::from_angle(angle), scale * 0.5);
    let bars = high.ceil().clamp(4.0, 14.0);
    for n in 0..bars as usize {
        let near = high * (n as f32 + 0.5) / bars;
        let size = Vec2::new(high - near, near * 2.0 / 3f32.sqrt() + 0.7);
        shapes.rect(c + out * (near + high) * 0.5, size, rgba(color, 1.0)).rotate(angle);
    }
}
