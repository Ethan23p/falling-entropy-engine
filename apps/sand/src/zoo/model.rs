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
    /// The mask the outlined packet is given, over its cell and the places next to it: the fuller the denser, up to
    /// `least` where it is only close to something, and `solid` where nothing can be. Gravity lies over all of it, a
    /// little denser the higher up. It holds still, so it is worked out once.
    fn shade_mask(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, (least, solid): (f32, f32)) {
        let mut kept = self.shades.borrow_mut();
        let key = (self.selected, self.notch, a.origin, a.scale);
        if kept.0 != Some(key) {
            let Some((u, i, spot, n)) = self.sight(w) else { return };
            let p = u.cells[i].cached[n];
            let feedback = u.feedback_for(i, n);
            let laid = p.laid(&feedback, &u.physics.constants);
            let ways: Vec<Pos> = std::iter::once(Pos::default()).chain((0..6).map(way)).collect();
            let (from, to) = (self.stage.least, self.stage.most);
            let (middle, half) = ((from + to) * 0.5, (to - from) * 2.4);
            let half = Pos::new(half.x.min(1.9), half.y.min(1.9));
            let ink = |q: Pos| {
                let q = q + middle - spot;
                if !ways.iter().any(|c| (0..3).all(|k| (q - *c).dot(way(k)).abs() <= 0.5)) {
                    return None;
                }
                let (value, lifted) = (laid.saturation(q), 0.05 * (1.0 - q.y));
                Some((INK, if value < 1.0 { (least * value + lifted).min(least) } else { solid }))
            };
            let mut fresh = Vec::new();
            shade_in(a.px(middle + w.offset), a.scale, half, 900.0, ink, |c, size, ink| fresh.push((c, size, ink)));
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

    /// One cell's mask.
    pub(super) fn draw_mask(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let (p, k) = (u.cells[i].cached[n], a.scale);
        let at = a.px(p.position + spot + w.offset);
        self.shade_mask(shapes, a, w, (0.45, 0.85));
        self.outline_cells(shapes, a, spot);
        for q in u.packets().filter(|q| !is_subject(q)) {
            self.draw_other(shapes, a.px(q.position + w.offset), k * 0.06, &q);
        }
        self.draw_outlined(shapes, at, k * 0.06, &p);
    }

    /// Three packets' cones with nothing around them, from slow to fast.
    pub(super) fn draw_cones(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some(p) = &w.subject else { return };
        let (constants, k) = (&w.u.physics.constants, a.scale);
        let at = a.px(p.position + w.offset);
        // The packets hardly move in a phase, next to a cell: this close, a cone fills the picture.
        let (scale, size) = (k * CLOSER, k * 0.16);
        draw_cone(shapes, (at, scale, size), p, Pos::default(), constants, None);
        let way = p.cone(constants).0 - p.position;
        dashed(shapes, at, at + Vec2::new(way.x, way.y) * scale, size * 0.12, rgba(INK, 0.9));
        self.draw_outlined(shapes, at, k * 0.07, p);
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
        self.draw_choice(shapes, px(p.position), k, w, k * 0.026, true);
        self.draw_outlined(shapes, px(p.position), k * 0.018, &p);
        let path = p.path(&u.feedback_for(i, n), constants);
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

/// The way to the `n`th of the six places next to one.
fn way(n: usize) -> Pos {
    let (y, x) = (n as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
    Pos::new(x, y)
}
