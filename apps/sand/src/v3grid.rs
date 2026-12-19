//! The play field: the grid and sub-cell model (`v3::grid`) on the CPU reference, drawn with shapes.
//! It starts as an empty sandbox; the player menu loads a scene (`v3::scene`, the troubleshooting
//! scenes the strips show) or a saved one, which runs on from there, or loops as its strip does.
//! Held touches paint the brush's matter at rest. With Debug on, a readout in the corner says
//! what's running and what was lost.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Phase, Pointer, Screen, Shapes, rgba};
use v3::Pos;
use v3::grid::{FlowKind, Grid, Packet, Physics, is_static};
use v3::scene::Scene;

use crate::overlay;
use crate::snapshot::Snapshot;
use crate::view::Rect;

/// The environment around the field, the field's empty space, the lattice's dots, and boundary
/// surfaces (cold to lit by the momentum they absorb).
pub const ENVIRONMENT: u32 = 0x2a303d;
const FIELD: u32 = 0x1e2028;
const DOT: u32 = 0x3a3e4c;
const SURFACE_COLD: u32 = 0x7a7f96;
const SURFACE_LIT: u32 = 0xffc23a;
const TEXT: u32 = 0xb8bcc8;
const LOUD: u32 = 0xe5484d;
/// The motion look: speed as heat, from dim at rest through red and amber to white.
const REST: u32 = 0x3c4150;
const VELOCITY: u32 = 0x9fd8ff;
/// The flow layer: what carried each transfer.
const COLLISION: u32 = 0x4fd1e6;
const EXCHANGE: u32 = 0xd86ad8;
const PRESS: u32 = 0xffa23a;
const BURN: u32 = 0xe5484d;

/// How the Motion and Flow views draw (the config's "Momentum view" group).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Motion: the speed drawn white (max speed is 1 cell spacing a phase).
    pub white_at: f32,
    /// Motion: velocity lines, and how many phases ahead they reach.
    pub velocity_lines: bool,
    pub velocity_reach: f32,
    /// Flow: which transfers to draw.
    pub collisions: bool,
    pub exchanges: bool,
    pub surfaces: bool,
    pub burn: bool,
    /// Flow: arrow length per unit of momentum (cell spacings), the most momentum an arrow shows,
    /// the least worth drawing, the arrows' width (cell spacings) and opacity, and burn dots' size.
    pub scale: f32,
    pub most: f32,
    pub least: f32,
    pub width: f32,
    pub opacity: f32,
    pub burn_size: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            white_at: 1.0,
            velocity_lines: true,
            velocity_reach: 1.0,
            collisions: true,
            exchanges: true,
            surfaces: true,
            burn: true,
            scale: 1.0,
            most: 2.0,
            least: 0.01,
            width: 0.07,
            opacity: 0.9,
            burn_size: 0.25,
        }
    }
}
/// The sandbox: an empty landscape field, 4:3 (32.5 wide by 24.4 high).
pub const SANDBOX: (u32, u32) = (32, 28);
/// The speeds the player can pick, as multiples of the phase rate.
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// How often a loaded scene that never starts over of its own loops, in phases.
const LOOP_SAVED: u32 = 450;

/// What the play field is running.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Sandbox,
    Scene(Scene),
    Saved(Snapshot),
}

impl Source {
    pub fn name(&self) -> String {
        match self {
            Source::Sandbox => "Sandbox".into(),
            Source::Scene(s) => s.name().into(),
            Source::Saved(s) => s.name.clone(),
        }
    }

    /// The field at the start.
    fn grid(&self) -> Grid {
        match self {
            Source::Sandbox => {
                let mut g = Grid::new(Physics::new(SANDBOX.0, SANDBOX.1));
                g.give_feedback();
                g
            }
            Source::Scene(s) => s.grid(),
            Source::Saved(s) => s.grid(),
        }
    }

    /// When a loop starts over.
    fn rerun(&self) -> u32 {
        match self {
            Source::Scene(s) => s.rerun().unwrap_or(LOOP_SAVED),
            _ => LOOP_SAVED,
        }
    }
}

/// The dev-side values from the config: physics, and how the play field runs.
#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    /// Physics as the config sets it. Where a scene sets a value of its own (Billiards has no
    /// gravity), the scene's wins.
    pub physics: Physics,
    /// Phases a second at 1×.
    pub rate: f32,
    /// Packets a held touch adds each phase, and how far they spread (cell spacings).
    pub brush_rate: u32,
    pub brush_spread: f32,
}

pub struct GridGame {
    pub source: Source,
    grid: Option<Grid>,
    /// The physics the source set itself, to tell its own values from shipped ones.
    own: Physics,
    /// Phases since the source started.
    phase: u32,
    owed: f32,
    /// Phases owed the brush while paused.
    brush_owed: f32,
    pub paused: bool,
    /// One phase asked for while paused (the menu's Step).
    pub step: bool,
    pub looping: bool,
    /// How packets are drawn: their own colours, or their motion (speed as heat, velocity as a line).
    pub motion: bool,
    /// Whether the last phase's transfers of momentum are drawn as arrows.
    pub flow: bool,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    /// Touches held down, by pointer id: where they are on screen.
    held: HashMap<u64, Vec2>,
    /// How many brush packets so far: salt for where they land.
    added: usize,
    /// Where the field sits on screen: its origin and pixels per cell spacing.
    place: (Vec2, f32),
}

impl Default for GridGame {
    fn default() -> Self {
        Self {
            source: Source::Sandbox,
            grid: None,
            own: Physics::new(SANDBOX.0, SANDBOX.1),
            phase: 0,
            owed: 0.0,
            brush_owed: 0.0,
            paused: false,
            step: false,
            looping: false,
            motion: false,
            flow: false,
            speed: 2,
            held: HashMap::new(),
            added: 0,
            place: (Vec2::ZERO, 1.0),
        }
    }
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

    /// Runs `source` from its start.
    pub fn load(&mut self, source: Source) {
        self.source = source;
        self.restart();
    }

    /// Starts the source over.
    pub fn restart(&mut self) {
        let g = self.source.grid();
        self.own = g.physics;
        self.grid = Some(g);
        self.phase = 0;
        self.added = 0;
    }

    /// What's on the field now, as a scene.
    pub fn snapshot(&self) -> Option<Snapshot> {
        self.grid.as_ref().map(|g| Snapshot::of(&self.source.name(), g))
    }

    /// Runs the phases `dt` owes at the chosen speed (none while paused; the brush still paints).
    pub fn advance(&mut self, matter: (f32, u32), settings: Settings, dt: f32) {
        if self.grid.is_none() {
            self.restart();
        }
        if let Some(g) = self.grid.as_mut() {
            apply(&mut g.physics, &self.own, &settings.physics);
        }
        if self.paused {
            if std::mem::take(&mut self.step) {
                self.one_phase(matter, settings);
                return;
            }
            self.brush_owed = (self.brush_owed + dt * settings.rate).min(4.0);
            while self.brush_owed >= 1.0 {
                self.brush_owed -= 1.0;
                self.brush(matter, settings);
            }
            return;
        }
        self.step = false;
        let speed = SPEEDS[self.speed.min(SPEEDS.len() - 1)];
        let most = (4.0 * speed).max(1.0);
        self.owed = (self.owed + dt * settings.rate * speed).min(most);
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            self.one_phase(matter, settings);
        }
    }

    /// One phase: start over first if looping and done, paint, pour, pass.
    fn one_phase(&mut self, matter: (f32, u32), settings: Settings) {
        if self.looping && self.phase >= self.source.rerun() {
            self.restart();
            if let Some(g) = self.grid.as_mut() {
                apply(&mut g.physics, &self.own, &settings.physics);
            }
        }
        self.brush(matter, settings);
        if let Some(g) = self.grid.as_mut() {
            if let Source::Scene(scene) = self.source {
                scene.feed(g, self.phase);
            }
            g.pass(0);
        }
        self.phase += 1;
    }

    fn to_screen(&self, p: Pos) -> Vec2 {
        let (origin, scale) = self.place;
        origin + Vec2::new(p.x, p.y) * scale
    }

    /// The brush: each held touch drops a little matter at rest around it, wherever the cell holding
    /// that spot would keep it (inside the field and its hard surfaces) and there's room.
    fn brush(&mut self, (mass, colour): (f32, u32), settings: Settings) {
        let touches: Vec<Vec2> = self.held.values().copied().collect();
        let Some(g) = self.grid.as_mut() else { return };
        let mut stamped = false;
        for at in touches {
            let (origin, scale) = self.place;
            let q = (at - origin) / scale.max(1e-3);
            for _ in 0..settings.brush_rate {
                let h = v3::lattice::splitmix(0xb3a5_0000 ^ (self.added as u64) ^ ((self.phase as u64) << 32));
                self.added += 1;
                let a = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
                let r = ((h >> 16) & 0xffff) as f32 / 65536.0 * settings.brush_spread;
                let p = Pos::new(q.x + a.cos() * r, q.y + a.sin() * r);
                // Only where there's room: never inside another packet.
                if !g.room_for(p, mass) {
                    continue;
                }
                let shade = (h >> 40) as u32 % 5;
                let packet = Packet::new(mass, p, Pos::new(0.0, 0.0), shade_of(colour, shade));
                if g.stamp(packet) {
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

    /// Fits the field into `area` with a margin of environment around it.
    fn arrange(&mut self, area: Rect, s: Screen) {
        let Some(g) = self.grid.as_ref() else { return };
        let (lo, hi) = g.physics.boundary;
        let (lo, hi) = (Vec2::new(lo.x, lo.y), Vec2::new(hi.x, hi.y));
        let margin = s.em(0.8);
        let room = (area.size - Vec2::splat(2.0 * margin)).max(Vec2::ONE);
        let scale = (room.x / (hi.x - lo.x)).min(room.y / (hi.y - lo.y));
        let origin = area.center() - (lo + hi) * 0.5 * scale;
        self.place = (origin, scale);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, shapes: &mut Shapes, area: Rect, s: Screen, debug: bool, shade: bool, look: Look) {
        self.arrange(area, s);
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
        if self.motion {
            // As the strips' motion panel: speed as heat on a fixed scale (dim at rest, white at
            // max speed, one cell spacing a phase), and the velocity as a line to where the packet
            // means to be next phase. Slate keeps its colour.
            let width = (scale * 0.05).max(1.0);
            for p in &packets {
                let at = self.to_screen(p.position);
                if is_static(p.mass) {
                    shapes.circle(at, radius, rgba(p.colour, 1.0));
                    continue;
                }
                let speed = p.velocity.length();
                shapes.circle(at, radius * 0.8, rgba(heat(speed / look.white_at.max(1e-3)), 1.0));
                if look.velocity_lines && speed > 0.02 {
                    let to = self.to_screen(p.position + p.velocity * look.velocity_reach);
                    overlay::line(shapes, at, to, width, rgba(VELOCITY, 0.8));
                }
            }
        } else {
            let most = if shade { overlay::most_momentum(&packets) } else { 0.0 };
            for p in &packets {
                let colour = overlay::momentum_shade(p.colour, p.mass, p.velocity, most);
                shapes.circle(self.to_screen(p.position), radius, rgba(colour, 1.0));
            }
        }
        if self.flow {
            // The last phase's transfers, on a fixed scale (one cell spacing per unit of momentum,
            // at most two): collision impulses taken up, exchanges after stepping, presses into
            // surfaces (pointing into them), and burn (a dot, by how much).
            let width = (scale * look.width).max(1.0);
            for f in &g.flows {
                let m = f.momentum.length();
                let shown = match f.kind {
                    FlowKind::Collision => look.collisions,
                    FlowKind::Exchange => look.exchanges,
                    FlowKind::Surface => look.surfaces,
                    FlowKind::Burn => look.burn,
                };
                if !shown || m < look.least.max(1e-6) {
                    continue;
                }
                let at = self.to_screen(f.at);
                if f.kind == FlowKind::Burn {
                    let r = (scale * look.burn_size * m.sqrt()).clamp(1.0, radius);
                    shapes.circle(at, r, rgba(BURN, 0.6 * look.opacity));
                    continue;
                }
                let colour = match f.kind {
                    FlowKind::Collision => COLLISION,
                    FlowKind::Exchange => EXCHANGE,
                    _ => PRESS,
                };
                let to = f.at + f.momentum * (m.min(look.most) / m * look.scale);
                overlay::arrow(shapes, at, self.to_screen(to), width, rgba(colour, look.opacity));
            }
        }
        if debug {
            let text = format!(
                "v3.18 · {} · {}×{} cells · {} packets · phase {} · surfaces absorbed {:.1}",
                self.source.name(),
                g.physics.columns,
                g.physics.rows,
                packets.len(),
                self.phase,
                g.absorbed()
            );
            line(shapes, s, 0, &text, TEXT);
            let l = g.ledger;
            let ledger = format!(
                "momentum: held {:.1} · granted {:.1} · burned {:.1} · surfaces absorbed {:.1} · drift {:.3} · cancelled {:.1}/phase",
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

/// Sets `physics` from the config's values, except where the source set a value of its own (one
/// that differs from the shipped physics for its lattice).
fn apply(physics: &mut Physics, own: &Physics, config: &Physics) {
    let shipped = Physics::new(own.columns, own.rows);
    let pick = |o: f32, s: f32, c: f32| if o != s { o } else { c };
    physics.gravity = pick(own.gravity, shipped.gravity, config.gravity);
    physics.burn = pick(own.burn, shipped.burn, config.burn);
    physics.still = pick(own.still, shipped.still, config.still);
    physics.still_most = pick(own.still_most, shipped.still_most, config.still_most);
    physics.scatter = pick(own.scatter, shipped.scatter, config.scatter);
    physics.scatter_at = pick(own.scatter_at, shipped.scatter_at, config.scatter_at);
    physics.disperse = pick(own.disperse, shipped.disperse, config.disperse);
    physics.curl = pick(own.curl, shipped.curl, config.curl);
    physics.sensitivity = pick(own.sensitivity, shipped.sensitivity, config.sensitivity);
    physics.rounds = if own.rounds != shipped.rounds { own.rounds } else { config.rounds };
    physics.surface_keep = pick(own.surface_keep, shipped.surface_keep, config.surface_keep);
    physics.equal_keep = pick(own.equal_keep, shipped.equal_keep, config.equal_keep);
    physics.unequal_keep = pick(own.unequal_keep, shipped.unequal_keep, config.unequal_keep);
    physics.redirect_surfaces = if own.redirect_surfaces != shipped.redirect_surfaces {
        own.redirect_surfaces
    } else {
        config.redirect_surfaces
    };
    physics.redirect_exchanges = if own.redirect_exchanges != shipped.redirect_exchanges {
        own.redirect_exchanges
    } else {
        config.redirect_exchanges
    };
    physics.bets = if own.bets != shipped.bets { own.bets } else { config.bets };
    physics.capacity = if own.capacity != shipped.capacity { own.capacity } else { config.capacity };
}

/// Speed as heat on a fixed scale: dim at rest, red, amber, white at max speed (1).
fn heat(speed: f32) -> u32 {
    let t = speed.clamp(0.0, 1.0) * 3.0;
    if t < 1.0 {
        overlay::mix(REST, 0xd0402a, t)
    } else if t < 2.0 {
        overlay::mix(0xd0402a, 0xffc23a, t - 1.0)
    } else {
        overlay::mix(0xffc23a, 0xffffff, t - 2.0)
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
