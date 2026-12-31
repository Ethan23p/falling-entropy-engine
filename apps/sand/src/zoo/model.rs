//! Ethan's conceptual model as the menu's list, in his words and his order, and a still picture for the parts of it
//! that have one. The model itself is on his board; nothing of it is written out here.

use super::*;

/// A line of the list: how far in it is, its name, and its picture, if it has one.
pub type Line = (usize, &'static str, Option<Item>);

pub const MODEL: &[Line] = &[
    (0, "physics", None),
    (1, "space", None),
    (2, "lattice", None),
    (3, "aligned (square)", None),
    (3, "offset (triangular/hex)", None),
    (2, "shape (of playfield)", None),
    (1, "constants", None),
    (2, "gravity", None),
    (2, "burn", None),
    (3, "drag", None),
    (3, "friction", None),
    (2, "cell capacity", None),
    (2, "packet physical size", None),
    (2, "packet contentment level", None),
    (1, "vacuum", None),
    (0, "cell", None),
    (1, "position", None),
    (1, "live state", None),
    (2, "phase", None),
    (2, "fields", None),
    (2, "cached packets", None),
    (2, "published feedback", None),
    (3, "mask", Some(Item::OneMask)),
    (4, "hard constraints", None),
    (4, "impulses", None),
    (1, "check local phases", None),
    (1, "update", None),
    (2, "read published state of neighbors", None),
    (2, "update, publish, cache packets", None),
    (2, "publish new feedback", None),
    (2, "update fields", None),
    (0, "field", None),
    (1, "live state", None),
    (2, "value", None),
    (2, "slope", None),
    (2, "origin", None),
    (2, "mode", None),
    (3, "radial", None),
    (3, "linear", None),
    (3, "2d", None),
    (3, "uniform", None),
    (2, "type", None),
    (3, "boundary", None),
    (3, "position", None),
    (3, "gravity", None),
    (3, "local density", None),
    (0, "packet", None),
    (1, "live state", None),
    (2, "position", None),
    (2, "phase", None),
    (2, "momentum", None),
    (2, "velocity", None),
    (3, "magnitude", None),
    (3, "directionality", None),
    (2, "intention", None),
    (2, "energy (free-flowing)", None),
    (2, "color", None),
    (1, "matter", None),
    (2, "mass", None),
    (1, "potentiality cone", Some(Item::OneCone)),
    (1, "packet movement", Some(Item::OneMove)),
    (0, "view", None),
    (1, "brush", None),
    (1, "scene", None),
];

impl Zoo {
    /// The masks the outlined packet is given, over its cell and the places next to it: the fuller the denser, up to
    /// `least` where it is only close to something, and `solid` where nothing can be. It holds still, so it is worked
    /// out once.
    fn shade_mask(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, (least, solid): (f32, f32)) {
        self.keep_shade(shapes, a, |fresh| {
            let Some((u, i, spot, n)) = self.sight(w) else { return };
            let feedback = u.feedback_for(i, n);
            let laid = u.cells[i].cached[n].laid(&feedback, &u.physics.constants);
            let ways: Vec<Pos> = std::iter::once(Pos::default()).chain((0..6).map(way)).collect();
            let (from, to) = (self.stage.least, self.stage.most);
            let (middle, half) = ((from + to) * 0.5, (to - from) * 2.4);
            let half = Pos::new(half.x.min(1.9), half.y.min(1.9));
            let ink = |q: Pos| {
                let q = q + middle - spot;
                if !ways.iter().any(|c| inside(q - *c)) {
                    return None;
                }
                let much = laid.saturation(q);
                Some((INK, if much < 1.0 { least * (much + lower(q)).min(1.0) } else { solid }))
            };
            shade_in(a.px(middle + w.offset), a.scale, half, 900.0, ink, |c, size, ink| fresh.push((c, size, ink)));
        });
    }

    /// Draws what `shade` works out, and keeps it for as long as the picture is the same.
    fn keep_shade(&self, shapes: &mut Shapes, a: &Areas, shade: impl FnOnce(&mut Vec<(Vec2, Vec2, [f32; 4])>)) {
        let mut kept = self.shades.borrow_mut();
        let key = (self.selected, self.notch, a.origin, a.scale);
        if kept.0 != Some(key) {
            let mut fresh = Vec::new();
            shade(&mut fresh);
            *kept = (Some(key), fresh);
        }
        for (center, size, ink) in &kept.1 {
            shapes.rect(*center, *size, *ink);
        }
    }

    /// The places next to the outlined packet's cell, and that cell.
    fn outline_cells(&self, shapes: &mut Shapes, a: &Areas, spot: Pos) {
        let k = a.scale;
        for n in 0..6 {
            hex_outline(shapes, a.px(spot + way(n)), k, 1.5, rgba(MUTED, 0.8));
        }
        hex_outline(shapes, a.px(spot), k, 4.0, rgba(CELL, 1.0));
    }

    /// One cell's mask, and above it the gradients it is made of.
    pub(super) fn draw_mask(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let k = a.scale;
        // Where each is drawn, and how large.
        let small = |x: f32| (spot + Pos::new(x, -1.1), 0.55);
        let drawn =
            [("boundary", small(-0.68)), ("density", small(0.0)), ("gravity", small(0.68)), ("mask", (spot, 1.0))];
        self.keep_shade(shapes, a, |fresh| {
            let feedback = u.feedback_for(i, n);
            let laid = u.cells[i].cached[n].laid(&feedback, &u.physics.constants);
            let density = |q: Pos| (0..laid.cells().len()).map(|n| laid.cell(n, q)).sum::<f32>();
            for (name, (at, size)) in drawn {
                let ink = |q: Pos| {
                    let much = match name {
                        "boundary" => laid.still(q),
                        "density" => density(q),
                        "gravity" => lower(q),
                        _ => laid.saturation(q) + lower(q),
                    };
                    inside(q).then_some((INK, much.clamp(0.0, 1.0) * 0.9))
                };
                let half = Pos::new(0.6, 0.6);
                shade_in(a.px(at + w.offset), k * size, half, 500.0, ink, |c, size, ink| fresh.push((c, size, ink)));
            }
        });
        for (name, (at, size)) in drawn {
            let whole = name == "mask";
            let (center, k) = (a.px(at + w.offset), k * size);
            hex_outline(shapes, center, k, if whole { 4.0 } else { 1.5 }, rgba(if whole { CELL } else { MUTED }, 1.0));
            if whole || name == "density" {
                for q in &u.cells[i].cached {
                    self.draw_other(shapes, center + Vec2::new(q.position.x, q.position.y) * k, k * 0.035, q);
                }
            }
            let text = a.scale * 0.075;
            let wide = shapes.text_width(text, name);
            label(shapes, center + Vec2::new(-wide * 0.5, k * 0.58 + text * 0.8), text, name, INK);
        }
    }

    /// Three packets' cones with nothing around them, by how much energy each has.
    pub(super) fn draw_cones(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some(p) = &w.subject else { return };
        let (at, k) = (a.px(p.position + w.offset), a.scale);
        // The packets hardly move in a phase, next to a cell: this close, a cone fills the picture.
        let (scale, size) = (k * CLOSER, k * 0.16);
        let way = p.velocity();
        draw_fan(shapes, at, scale, way, p.colour, |_| f32::MAX);
        dashed(shapes, at, at + Vec2::new(way.x, way.y) * scale, size * 0.12, rgba(INK, 0.9));
        self.draw_outlined(shapes, at, k * 0.05, p);
    }

    /// One packet over one phase: its cone with the mask over it, where it is headed, what it encounters, and where that
    /// leaves it.
    pub(super) fn draw_move(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let (p, constants, k) = (u.cells[i].cached[n], &u.physics.constants, a.scale);
        let px = |q: Pos| a.px(q + spot + w.offset);
        self.shade_mask(shapes, a, w, (0.12, 0.3));
        self.outline_cells(shapes, a, spot);
        for q in u.packets().filter(|q| !is_subject(q)) {
            self.draw_other(shapes, a.px(q.position + w.offset), k * 0.018, &q);
        }
        let feedback = u.feedback_for(i, n);
        let laid = p.laid(&feedback, constants);
        let heading = p.cone_with(p.impulse, constants).0 - p.position;
        // Past the point where a way is blocked, nothing of the cone is left.
        let far = heading.length() * 1.5;
        let open = |way: Pos| laid.end(p.position + way * far).map_or(f32::MAX, |end| end.distance(p.position));
        draw_fan(shapes, px(p.position), k, heading, p.colour, open);
        self.draw_way(shapes, px(p.position), k, &p, &p.path(&feedback, constants), k * 0.026);
        self.draw_outlined(shapes, px(p.position), k * 0.018, &p);
        let path = p.path(&feedback, constants);
        let Some(next) = u.cells[i].cached.get(n).and(self.stage.panes[0].frames.get(1)) else { return };
        let Some(after) = next.packets().find(is_subject) else { return };
        let to = a.px(after.position + w.offset);
        let on = after.velocity();
        overlay::arrow(shapes, to, to + Vec2::new(on.x, on.y) * k, k * 0.007, rgba(VELOCITY, 1.0));
        shapes.circle(to, k * 0.012, rgba(p.colour, 1.0)).outline(k * 0.004, rgba(INK, 0.9));
        let size = k * 0.028;
        let mut say = |at: Vec2, text: &str| label(shapes, at + Vec2::new(size, 0.0), size, text, INK);
        say(px(path.picked) + Vec2::new(size, 0.0), "intends");
        if let Some(met) = path.stopped.first() {
            say(px(met.point) + Vec2::new(size * 0.6, 0.0), "encounters");
        }
        say(to + Vec2::new(on.x, on.y) * k, "deflects");
    }
}

/// How much closer than its cells the cones are drawn.
const CLOSER: f32 = 9.0;

/// A packet's cone, `scale` pixels to a cell: everywhere it could go with the energy it has, strongest straight ahead
/// along `way`, fading the more of a turn it is, however far, to nothing where it couldn't afford to go. Moving somewhere
/// and the change of velocity that takes are together all the energy it has. That is a circle from the packet to where
/// it is headed: with more energy it holds every place that it holds with less. In each direction it ends where it isn't
/// `open`.
fn draw_fan(shapes: &mut Shapes, at: Vec2, scale: f32, way: Pos, colour: u32, open: impl Fn(Pos) -> f32) {
    const WAYS: usize = 720;
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let (long, ahead) = (way.length(), way.y.atan2(way.x));
    let ends: Vec<f32> = (0..WAYS)
        .map(|n| {
            let off = TAU * n as f32 / WAYS as f32 - PI;
            let (sin, cos) = (ahead + off).sin_cos();
            (long * off.cos()).min(open(Pos::new(cos, sin)))
        })
        .collect();
    let ink = |q: Pos| {
        let off = (q.y.atan2(q.x) - ahead + PI).rem_euclid(TAU) - PI;
        let end = ends[((off + PI) / TAU * WAYS as f32) as usize % WAYS];
        (q.length() <= end).then_some((colour & 0xff_ffff, 0.95 * (1.0 - off.abs() / FRAC_PI_2)))
    };
    shade_in(at, scale, Pos::new(long, long), 600.0, ink, |c, size, ink| {
        shapes.rect(c, size, ink);
    });
}

/// Whether `q` is in the place around the middle.
fn inside(q: Pos) -> bool {
    (0..3).all(|k| q.dot(way(k)).abs() <= 0.5)
}

/// Gravity in the mask: a plain linear gradient over all of it, less the lower it is.
fn lower(q: Pos) -> f32 {
    (0.2 - 0.3 * q.y).max(0.0)
}

/// The way to the `n`th of the six places next to one.
fn way(n: usize) -> Pos {
    let (y, x) = (n as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
    Pos::new(x, y)
}
