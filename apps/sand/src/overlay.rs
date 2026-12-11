//! Overlays: the small reusable pieces the v3 zoo draws data with, meant to return as targeted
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

/// A field's region: full colour at `center`, going transparent toward the edge `reach` away.
pub fn region(shapes: &mut Shapes, center: Vec2, reach: f32, color: u32, alpha: f32) {
    shapes.circle(center, reach * 0.5, rgba(color, alpha)).soft(reach);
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

/// A row of a details panel: a label and a row of chips, wrapping before `right`. Returns how many
/// rows it took. (The panel points at its subject with one line; see [`pointer`].)
pub fn tag(
    shapes: &mut Shapes,
    left: Vec2,
    right: f32,
    label: &str,
    items: &[String],
    size: f32,
    lit: Option<u32>,
) -> usize {
    let label_w = shapes.text_width(size * 0.8, label);
    let x0 = left.x + size * 0.3;
    shapes.text(Vec2::new(x0 + label_w * 0.5, left.y), size * 0.8, label, rgba(MUTED, 1.0));
    let start = x0 + label_w + size * 0.5;
    let (mut x, mut y, mut rows) = (start, left.y, 1);
    let empty = ["none".to_string()];
    let shown = if items.is_empty() { &empty[..] } else { items };
    for item in shown {
        let w = shapes.text_width(size, item) + size * 0.9;
        if x > start && x + w > right {
            x = start;
            y += size * 1.7;
            rows += 1;
        }
        let ink = if items.is_empty() { MUTED } else { INK };
        x += chip(shapes, Vec2::new(x, y), item, size, ink, lit) + size * 0.3;
    }
    rows
}

/// A details panel's one pointing line: from its subject at `at` to the nearest point of the
/// panel's edge (the rule from `a` to `b`), with that rule drawn along the edge.
pub fn pointer(shapes: &mut Shapes, at: Vec2, a: Vec2, b: Vec2, width: f32, color: [f32; 4]) {
    let d = b - a;
    let t = if d.length_squared() > 0.0 { ((at - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    line(shapes, at, a + d * t, width, color);
    line(shapes, a, b, width, color);
}

/// A field effect's pattern: dots drifting through the region along `push`, fading at its ends.
pub fn drift(shapes: &mut Shapes, center: Vec2, reach: f32, push: Vec2, time: f32, color: u32, dot: f32) {
    if push.length() < 1e-4 {
        return;
    }
    let dir = push.normalize();
    let perp = dir.perp();
    let speed = 0.25 + push.length() * 3.0;
    for k in 0..9 {
        let t = (time * speed + k as f32 / 9.0).fract();
        let lane = (k % 3) as f32 - 1.0;
        let p = center + dir * (t * 2.0 - 1.0) * reach * 0.75 + perp * lane * reach * 0.28;
        let fade = 1.0 - (t * 2.0 - 1.0).abs();
        shapes.circle(p, dot, rgba(color, 0.85 * fade));
    }
}
