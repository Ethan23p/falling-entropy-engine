//! The grid play field: the grid and sub-cell model (`v3::grid`) running one of its scenes
//! (`v3::scene`) on the CPU reference, drawn with shapes. Touching adds sand packets at rest where
//! the finger is; gravity takes them from there. With Debug on, a readout in the corner says
//! what's running and what was lost.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Phase, Pointer, Screen, Shapes, rgba};
use v3::Pos;
use v3::grid::{Grid, Packet};
use v3::scene::Scene;

use crate::overlay;
use crate::v3game::ENVIRONMENT;

/// The field's empty space, the lattice's dots, and boundary surfaces (cold to lit by the momentum they take).
const FIELD: u32 = 0x1e2028;
const DOT: u32 = 0x3a3e4c;
const SURFACE_COLD: u32 = 0x7a7f96;
const SURFACE_LIT: u32 = 0xffc23a;
const TEXT: u32 = 0xb8bcc8;
const LOUD: u32 = 0xe5484d;
/// Phases per second, and the most a frame runs (so a slow frame doesn't snowball).
const RATE: f32 = 30.0;
const MOST_PER_FRAME: u32 = 4;
/// Sand a held touch adds each phase, and how far it spreads, in cell spacings.
const ADD_PER_PHASE: u64 = 3;
const ADD_SPREAD: f32 = 0.7;

/// The collision knobs from the config: whether scatter is on, and disperse's share (0 = off),
/// curl (radians) and sensitivity.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Knobs {
    pub scatter: bool,
    pub disperse: f32,
    pub curl: f32,
    pub sensitivity: f32,
}

#[derive(Default)]
pub struct GridGame {
    scene: Option<Scene>,
    grid: Option<Grid>,
    /// Phases since the scene started.
    phase: u32,
    owed: f32,
    /// Touches held down, by pointer id: where they are on screen.
    held: HashMap<u64, Vec2>,
    /// How many brush packets so far: salt for where they land.
    added: usize,
    /// Where the field sits on screen: its origin and pixels per cell spacing.
    place: (Vec2, f32),
    knobs: Knobs,
}

impl GridGame {
    pub fn pointer(&mut self, p: Pointer) {
        match p.phase {
            Phase::Down => {
                self.held.insert(p.id, p.pos);
            }
            Phase::Move => {
                if let Some(h) = self.held.get_mut(&p.id) {
                    *h = p.pos;
                }
            }
            Phase::Up | Phase::Cancel => {
                self.held.remove(&p.id);
            }
        }
    }

    pub fn cancel(&mut self) {
        self.held.clear();
    }

    /// Starts `scene` over if it isn't the one running, then runs the phases `dt` owes.
    pub fn advance(&mut self, scene: Scene, matter: (f32, u32), knobs: Knobs, dt: f32) {
        if self.scene != Some(scene) || self.grid.is_none() {
            self.restart(scene);
        }
        self.knobs = knobs;
        self.owed = (self.owed + dt * RATE).min(MOST_PER_FRAME as f32);
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            if scene.rerun().is_some_and(|n| self.phase >= n) {
                self.restart(scene);
            }
            self.brush(matter);
            if let Some(g) = self.grid.as_mut() {
                // Scatter as the scene has it (Billiards has none), or off.
                g.physics.scatter = if knobs.scatter { scene.physics().scatter } else { 0.0 };
                (g.physics.disperse, g.physics.curl, g.physics.sensitivity) =
                    (knobs.disperse, knobs.curl, knobs.sensitivity);
                scene.feed(g, self.phase);
                g.pass(0);
            }
            self.phase += 1;
        }
    }

    fn restart(&mut self, scene: Scene) {
        self.scene = Some(scene);
        self.grid = Some(scene.grid());
        self.phase = 0;
        self.added = 0;
    }

    fn to_screen(&self, p: Pos) -> Vec2 {
        let (origin, scale) = self.place;
        origin + Vec2::new(p.x, p.y) * scale
    }

    /// The brush: each held touch drops a little sand at rest around it, wherever the cell holding
    /// that spot would keep it (inside the field and its hard surfaces) and there's room.
    fn brush(&mut self, (mass, colour): (f32, u32)) {
        let touches: Vec<Vec2> = self.held.values().copied().collect();
        let Some(g) = self.grid.as_mut() else { return };
        let mut stamped = false;
        for at in touches {
            let (origin, scale) = self.place;
            let q = (at - origin) / scale.max(1e-3);
            for _ in 0..ADD_PER_PHASE {
                let h = splitmix(0xb3a5_0000 ^ (self.added as u64) ^ ((self.phase as u64) << 32));
                self.added += 1;
                let a = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
                let r = ((h >> 16) & 0xffff) as f32 / 65536.0 * ADD_SPREAD;
                let p = Pos::new(q.x + a.cos() * r, q.y + a.sin() * r);
                // Only where there's room: never inside another packet.
                if !g.room_for(p, mass) {
                    continue;
                }
                let shade = (h >> 40) as u32 % 5;
                let sand = Packet::new(mass, p, Pos::new(0.0, 0.0), shade_of(colour, shade));
                if g.stamp(sand) {
                    stamped = true;
                } else {
                    g.destroyed += 1;
                }
            }
        }
        if stamped {
            g.give_feedback();
        }
    }

    /// Fits the field into the screen with a margin of environment around it.
    fn arrange(&mut self, s: Screen) {
        let Some(g) = self.grid.as_ref() else { return };
        let (lo, hi) = g.physics.boundary;
        let (lo, hi) = (Vec2::new(lo.x, lo.y), Vec2::new(hi.x, hi.y));
        let margin = s.em(1.2);
        let room = (s.size - Vec2::splat(2.0 * margin)).max(Vec2::ONE);
        let scale = (room.x / (hi.x - lo.x)).min(room.y / (hi.y - lo.y));
        let origin = s.size * 0.5 - (lo + hi) * 0.5 * scale;
        self.place = (origin, scale);
    }

    pub fn draw(&mut self, shapes: &mut Shapes, s: Screen, debug: bool, shade: bool) {
        self.arrange(s);
        shapes.rect(s.size * 0.5, s.size, rgba(ENVIRONMENT, 1.0));
        let Some(g) = self.grid.as_ref() else { return };
        let scale = self.place.1;
        let (lo, hi) = g.physics.boundary;
        let (a, b) = (self.to_screen(lo), self.to_screen(hi));
        shapes.rect((a + b) * 0.5, b - a, rgba(FIELD, 1.0));
        let most = g.cells.iter().map(|c| c.absorbed).fold(1e-6, f32::max);
        for c in &g.cells {
            shapes.circle(self.to_screen(c.position), (scale * 0.05).max(1.0), rgba(DOT, 1.0));
            if let Some(surface) = c.boundary {
                let along = Pos::new(-surface.normal.y, surface.normal.x) * 0.5;
                let lit = overlay::mix(SURFACE_COLD, SURFACE_LIT, (c.absorbed / most).sqrt());
                let (p, q) = (self.to_screen(surface.point - along), self.to_screen(surface.point + along));
                overlay::line(shapes, p, q, (scale * 0.08).max(1.5), rgba(lit, 1.0));
            }
        }
        let radius = (scale * 0.22).max(1.5);
        let packets = g.packets();
        let most = if shade { overlay::most_momentum(&packets) } else { 0.0 };
        for p in &packets {
            let colour = overlay::momentum_shade(p.colour, p.mass, p.velocity, most);
            shapes.circle(self.to_screen(p.position), radius, rgba(colour, 1.0));
        }
        if debug {
            let scene = self.scene.map_or("", |s| s.name());
            let text = format!(
                "v3.15 · grid · {scene} · {}×{} cells · {} packets · phase {} · surfaces took {:.1}",
                g.physics.columns,
                g.physics.rows,
                g.packets().len(),
                self.phase,
                g.absorbed()
            );
            line(shapes, s, 0, &text, TEXT);
            let l = g.ledger;
            let ledger = format!(
                "momentum: held {:.1} · granted {:.1} · burned {:.1} · surfaces took {:.1} · drift {:.3} · cancelled {:.1}/phase",
                g.momentum().length(),
                l.granted.length(),
                l.burned.length(),
                l.surfaces.length(),
                l.drift.length(),
                l.cancelled_last
            );
            line(shapes, s, 1, &ledger, TEXT);
            if g.destroyed > 0 {
                line(shapes, s, 2, &format!("{} packets destroyed: a cell overflowed", g.destroyed), LOUD);
            }
        }
    }
}

/// Writes one line of readout in the corner, the `row`th from the top.
fn line(shapes: &mut Shapes, s: Screen, row: usize, text: &str, color: u32) {
    let size = s.em(0.55);
    let w = shapes.text_width(size, text);
    shapes.text(Vec2::new(s.em(0.9) + w * 0.5, s.em(0.4 + 0.7 * row as f32)), size, text, rgba(color, 0.9));
}

/// A colour, a little lighter or darker by `k` (0..5).
fn shade_of(colour: u32, k: u32) -> u32 {
    let d = k as i32 * 10 - 20;
    let [_, r, g, b] = colour.to_be_bytes();
    let c = |x: u8| (x as i32 + d).clamp(0, 255) as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
