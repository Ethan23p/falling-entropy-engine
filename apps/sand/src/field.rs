//! The play field: v4's universe, drawn with shapes and played with. It starts as an empty sandbox; the
//! player menu loads a scene (`scene`, what the strips show) or a saved one, which runs on from there, or
//! loops as its strip does. Held touches pour the brush's matter, build walls or erase. With Debug on, a
//! readout in the corner says what is running and where the energy went.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Phase, Pointer, Screen, Shapes, rgba};
use v4::{Constants, Packet, Physics, Pos, Solid, Universe};

use crate::look::{Inks, Look, Picture, SlateMask};
use crate::matter;
use crate::overlay;
use crate::scene::{self, Run, Sandbox, Scene, Start};
use crate::view::Rect;

/// The environment around the field, its cells, their centers, the walls, and the field's edge.
const ENVIRONMENT: u32 = 0x12151c;
const CELL: u32 = 0x1e212b;
const DOT: u32 = 0x363b49;
const WALL: u32 = 0x5b6472;
/// Slate, dense and static, a shade off the walls.
pub const SLATE: u32 = 0x6b7a8f;
const EDGE: u32 = 0x7a8296;
const TEXT: u32 = 0xb8bcc8;
/// Momentum that cells passed on.
const PASSED: u32 = 0x4fbf7a;
/// The motion look: speed as heat, from dim at rest through red and amber to white.
const REST: u32 = 0x3c4150;

/// The speeds the player can pick, as multiples of the phase rate.
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// How often a sandbox or a saved scene loops, in phases.
const LOOP_SAVED: u32 = 960;

/// What a touch does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// Pours packets of this mass.
    Matter(f32),
    Wall,
    /// Paints slate along the touch: static packets, in rows that follow it, so that its sides are smooth.
    Slate,
    /// Lays one straight slab of slate from where a touch starts to where it is.
    Slab,
    Erase,
}

/// What the play field is running.
#[derive(Clone)]
pub enum Source {
    Sandbox,
    Scene(&'static Scene),
    Saved(Box<Start>),
}

impl Source {
    pub fn name(&self) -> &str {
        match self {
            Source::Sandbox => "Sandbox",
            Source::Scene(s) => s.name,
            Source::Saved(s) => &s.name,
        }
    }

    pub fn is(&self, other: &Source) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other) && self.name() == other.name()
    }

    /// The constants it sets itself, and it at its start.
    fn run(&self, tuned: &Constants, sandbox: Sandbox) -> (Constants, Run) {
        let (start, settle) = match self {
            Source::Sandbox => (scene::sandbox_of(sandbox), 0),
            Source::Scene(s) => (s.start(), s.settle),
            Source::Saved(s) => ((**s).clone(), 0),
        };
        let own = start.physics.constants;
        let mut run =
            Run::new(&Start { physics: Physics { constants: chosen(&own, tuned), ..start.physics }, ..start });
        if settle > 0 {
            run.settle(settle);
        }
        (own, run)
    }

    /// When a loop starts over.
    fn ends(&self) -> u32 {
        match self {
            Source::Scene(s) => s.ends(),
            _ => LOOP_SAVED,
        }
    }
}

/// The dev-side values from the config.
#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    /// Where a scene sets a value of its own (Billiards has no gravity), the scene's wins.
    pub constants: Constants,
    /// Phases a second at 1×.
    pub rate: f32,
    /// Packets a held touch pours a second, and how far they spread, in cells.
    pub brush_rate: f32,
    pub brush_spread: f32,
    /// The speed drawn white in the Motion view, in cells per phase.
    pub white_at: f32,
    pub debug: bool,
    pub look: Look,
    /// Draw packets by how fast they are, and the momentum that cells passed on lately.
    pub motion: bool,
    pub flow: bool,
    /// The sandbox's size and shape. It takes them on when it starts, or while it is empty.
    pub sandbox: Sandbox,
    /// How thick a slab is laid, how wide slate is painted and how far apart its packets are, in cells.
    pub slab: f32,
    pub slate: f32,
    pub grain: f32,
    /// How strong the light of what cells passed on is, and the share of it left a phase later.
    pub glow: f32,
    pub fades: f32,
}

/// A touch bringing slate: where it started, and how far it has painted, which trails a little behind the touch so
/// that the rows it lays follow its way, not its trembling.
struct Laying {
    start: Pos,
    last: Pos,
    laid: Option<Solid>,
}

/// How far that is, in cells.
const TRAILS: f32 = 0.35;

pub struct Field {
    pub source: Source,
    run: Option<Run>,
    /// The constants the source came with.
    own: Constants,
    owed: f32,
    pub paused: bool,
    /// One phase asked for while paused (the menu's Step).
    pub step: bool,
    pub looping: bool,
    /// How packets are drawn: their own colours, or their speed as heat.
    /// Whether the momentum that cells pass on is drawn.
    /// What each cell passed on lately: how much, and which way.
    passed: Vec<(f32, Pos)>,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    /// Touches held down, by pointer id: where they are on screen, and where the brush last was.
    held: HashMap<u64, (Vec2, Vec2)>,
    /// Touches let go since the brush last worked: it still takes them where they ended, however quick a tap.
    let_go: Vec<u64>,
    /// What each touch that brings slate is on.
    laying: HashMap<u64, Laying>,
    /// The sandbox as last laid out.
    sandbox: Sandbox,
    /// How much of the brush's next packet is due, and how many there have been.
    due: f32,
    added: u32,
    /// Where the field sits on screen: its origin, and pixels per cell.
    place: (Vec2, f32),
    /// Its slate as last drawn.
    slate: SlateMask,
    /// The field as last drawn, for the GPU.
    pub picture: Picture,
}

impl Default for Field {
    fn default() -> Self {
        Self {
            source: Source::Sandbox,
            run: None,
            own: scene::sandbox().physics.constants,
            owed: 0.0,
            paused: false,
            step: false,
            looping: false,
            passed: Vec::new(),
            speed: 2,
            held: HashMap::new(),
            let_go: Vec::new(),
            laying: HashMap::new(),
            sandbox: scene::SANDBOX,
            due: 1.0,
            added: 0,
            place: (Vec2::ZERO, 1.0),
            slate: SlateMask::default(),
            picture: Picture::default(),
        }
    }
}

impl Field {
    pub fn pointer(&mut self, p: Pointer) {
        match p.phase {
            Phase::Down => {
                self.held.insert(p.id, (p.pos, p.pos));
                self.laying.remove(&p.id);
                self.let_go.retain(|id| *id != p.id);
                self.due = 1.0;
            }
            Phase::Move => {
                if let Some((at, _)) = self.held.get_mut(&p.id) {
                    *at = p.pos;
                }
            }
            Phase::Up => self.let_go.push(p.id),
            Phase::Cancel => {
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
        self.run = None;
        self.owed = 0.0;
    }

    /// What's on the field now, as a start.
    pub fn snapshot(&self) -> Option<Start> {
        let u = &self.run.as_ref()?.universe;
        Some(Start {
            name: self.source.name().into(),
            physics: u.physics,
            walls: (0..u.cells.len()).filter(|&i| u.is_wall(i)).collect(),
            solids: u.solids().to_vec(),
            slate: u.slate().collect(),
            packets: u.packets().collect(),
            sources: Vec::new(),
        })
    }

    /// Runs the phases `dt` owes at the chosen speed. While paused there are none, but the brush still works.
    pub fn advance(&mut self, brush: Brush, settings: &Settings, dt: f32) {
        let over = self.looping && self.run.as_ref().is_some_and(|r| r.phase >= self.source.ends());
        let empty = matches!(self.source, Source::Sandbox)
            && self.run.as_ref().is_some_and(|r| {
                let u = &r.universe;
                self.sandbox != settings.sandbox
                    && (0..u.cells.len()).all(|i| u.cells[i].cached.is_empty() && !u.is_wall(i))
                    && u.slate().next().is_none()
            });
        if self.run.is_none() || over || empty {
            let (own, run) = self.source.run(&settings.constants, settings.sandbox);
            self.passed = vec![Default::default(); run.universe.cells.len()];
            self.sandbox = settings.sandbox;
            self.laying.clear();
            (self.own, self.run) = (own, Some(run));
        }
        self.paint(brush, settings, dt);
        let Some(run) = self.run.as_mut() else { return };
        run.universe.tune(chosen(&self.own, &settings.constants));
        let speed = SPEEDS[self.speed.min(SPEEDS.len() - 1)];
        // No more than a frame can keep up with, or it would fall farther and farther behind.
        self.owed = (self.owed + dt * settings.rate * speed).min((settings.rate * speed / 30.0).max(1.0));
        if self.paused {
            self.owed = if self.step { 1.0 } else { 0.0 };
        }
        self.step = false;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            run.advance();
            for (all, c) in self.passed.iter_mut().zip(&run.universe.cells) {
                *all = (all.0 * settings.fades, all.1 * settings.fades);
                for by in c.cached.iter().map(|p| p.outcome.passed) {
                    *all = (all.0 + by.length(), all.1 + by);
                }
            }
        }
    }

    /// The brush: each held touch works its way from where it last was to where it is.
    fn paint(&mut self, brush: Brush, settings: &Settings, dt: f32) {
        let Some(run) = self.run.as_mut() else { return };
        let (origin, scale) = self.place;
        let on_field = |at: Vec2| (at - origin) / scale.max(1e-3);
        let space = run.universe.physics.space;
        self.due = (self.due + dt * settings.brush_rate).min(4.0);
        let pours = if self.held.is_empty() { 0 } else { self.due as u32 };
        self.due -= pours as f32;
        for (id, (at, last)) in &mut self.held {
            let (from, to) = (on_field(*last), on_field(*at));
            *last = *at;
            let along = |t: f32| Pos::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            if let Brush::Matter(mass) = brush {
                for k in 0..pours {
                    let (sin, cos) = (self.added as f32 * 2.4).sin_cos();
                    let far = settings.brush_spread * (self.added as f32 * 0.618).fract().sqrt();
                    self.added += 1;
                    let p = along((k + 1) as f32 / pours as f32) + Pos::new(cos, sin) * far;
                    // Only where there is a cell, and room for one more.
                    if run.room(p) {
                        run.pour(&matter::packet(mass, p, Pos::default()));
                    }
                }
                continue;
            }
            let to = Pos::new(to.x, to.y);
            if brush == Brush::Slate {
                let u = &mut run.universe;
                let apart = settings.grain.max(0.02);
                let wide = settings.slate.max(0.0);
                let mut new = Vec::new();
                let laying = self.laying.entry(*id).or_insert_with(|| {
                    new = v4::dot(to, wide, apart);
                    Laying { start: to, last: to, laid: None }
                });
                let gone = self.let_go.contains(id);
                let end = if gone { apart } else { TRAILS };
                while laying.last.distance(to) > end {
                    let way = (to - laying.last).unit();
                    let next = laying.last + way * apart;
                    new.extend(v4::strokes(&[next, next + way * 1e-3], wide, apart));
                    laying.last = next;
                }
                if gone && laying.start.distance(laying.last) > apart {
                    new.extend(v4::dot(laying.last, wide, apart));
                }
                lay_slate(u, new, apart);
                continue;
            }
            if brush == Brush::Slab {
                let fresh = !self.laying.contains_key(id);
                let laying = self.laying.entry(*id).or_insert(Laying { start: to, last: to, laid: None });
                if !fresh && laying.last.distance(to) < 1e-3 {
                    continue;
                }
                laying.last = to;
                if laying.start.distance(to) >= 0.3 {
                    let packets: Vec<Pos> = run.universe.packets().map(|p| p.position).collect();
                    let mut solids = run.universe.solids().to_vec();
                    lay(laying, Solid::slab(laying.start, to, settings.slab), &packets, &mut solids);
                    run.universe.set_solids(solids);
                }
                continue;
            }
            let to = Vec2::new(to.x, to.y);
            let steps = ((to - from).length() * 3.0).ceil() as usize;
            let touched = (0..=steps).map(|k| along(k as f32 / steps.max(1) as f32));
            let mut cells: Vec<usize> =
                touched.map(|p| (space.region(p), p)).filter(|&(i, p)| space.holds(i, p)).map(|(i, _)| i).collect();
            cells.dedup();
            if brush == Brush::Wall {
                run.universe.set_walls(cells.into_iter().map(|i| (i, true)));
            } else {
                run.erase(&cells);
            }
        }
        for id in self.let_go.drain(..) {
            self.held.remove(&id);
            self.laying.remove(&id);
        }
    }

    /// Fits the field into `area` with a margin of environment around it.
    fn arrange(&mut self, area: Rect, s: Screen) {
        let Some(run) = self.run.as_ref() else { return };
        let (least, most) = run.universe.physics.space.extent();
        let (least, most) = (Vec2::new(least.x, least.y), Vec2::new(most.x, most.y));
        let room = (area.size - Vec2::splat(2.0 * s.em(0.8))).max(Vec2::ONE);
        let scale = (room.x / (most.x - least.x)).min(room.y / (most.y - least.y));
        self.place = (area.center() - (least + most) * 0.5 * scale, scale);
    }

    /// Lays the field out in `area` and works out its picture, which the GPU draws under the shapes; then what
    /// lies over it.
    pub fn draw(&mut self, shapes: &mut Shapes, area: Rect, s: Screen, settings: &Settings) {
        self.arrange(area, s);
        let Some(run) = self.run.as_ref() else { return };
        let (origin, scale) = self.place;
        let px = |p: Pos| origin + Vec2::new(p.x, p.y) * scale;
        let u = &run.universe;
        let space = u.physics.space;
        let hot = |speed: f32| heat(speed / settings.white_at.max(1e-4));
        let ground = |i: usize| {
            let passed = if settings.flow { self.passed[i].0 * settings.glow } else { 0.0 };
            if u.is_wall(i) { WALL } else { overlay::mix(CELL, PASSED, 0.7 * passed / (passed + 3.0)) }
        };
        // A cell shows the colour it publishes, or as hot as its packets are together.
        let ink = |i: usize| {
            let all = &u.cells[i].cached;
            if !settings.motion || all.is_empty() {
                return u.cells[i].colour.unwrap_or(CELL);
            }
            let mass: f32 = all.iter().map(|p| p.mass).sum();
            hot(all.iter().map(|p| p.velocity().length() * p.mass).sum::<f32>() / mass)
        };
        let grain = |p: &Packet| if settings.motion { hot(p.velocity().length()) } else { p.colour };
        let inks = Inks { environment: ENVIRONMENT, lattice: DOT, edge: EDGE, solid: SLATE };
        self.slate.follow(u);
        self.picture = Picture::of((u, &self.slate), &settings.look, self.place, inks, ground, ink, grain);
        if settings.flow {
            for (i, (_, way)) in self.passed.iter().enumerate().filter(|(_, (_, way))| way.length() > 0.02) {
                let half = way.unit() * (0.38 * way.length() / (way.length() + 0.15));
                let (from, to) = (px(space.spot(i) - half), px(space.spot(i) + half));
                overlay::arrow(shapes, from, to, (scale * 0.05).max(1.0), rgba(PASSED, 0.9));
            }
        }
        if settings.debug {
            let lines = [
                format!(
                    "v4 · {} · {}×{} cells · {} packets · phase {}",
                    self.source.name(),
                    space.columns,
                    space.rows,
                    u.packets().count(),
                    run.phase
                ),
                format!(
                    "energy that nothing explains: {:.4} of {:.2}",
                    run.unexplained(),
                    run.ledger.gravity + run.ledger.supernatural
                ),
            ];
            for (row, text) in lines.iter().enumerate() {
                let size = s.em(0.55);
                let left = s.em(0.9) + shapes.text_width(size, text) * 0.5;
                shapes.text(Vec2::new(left, s.em(0.5 + 0.75 * row as f32)), size, text, rgba(TEXT, 0.9));
            }
            let wide = s.em(24.0).min(s.size.x * 0.62);
            let (min, size) = (Vec2::new(s.em(0.6), s.em(2.0)), Vec2::new(wide, wide * 0.62));
            shapes.rect(min + size * 0.5, size, rgba(overlay::BACKDROP, 0.88)).corner(s.em(0.4));
            run.recent().draw(shapes, min + size * 0.03, size * 0.94);
        }
    }
}

/// Puts `solid` on the field for this touch, in place of what it had there. It is never laid over a packet: then
/// what there was stays.
fn lay(laying: &mut Laying, solid: Solid, packets: &[Pos], solids: &mut Vec<Solid>) {
    if packets.iter().any(|p| solid.depth(*p) > -1e-3) {
        return;
    }
    solids.retain(|s| Some(s) != laying.laid.as_ref() && !solid.covers(s));
    if solids.iter().any(|s| s.covers(&solid)) {
        // It is all slab already.
        laying.laid = None;
    } else {
        solids.push(solid.clone());
        laying.laid = Some(solid);
    }
}

/// Lays static packets of slate, except where there already is some that near, and where their blur would reach a
/// packet that moves.
fn lay_slate(u: &mut Universe, new: Vec<Pos>, apart: f32) {
    if new.is_empty() {
        return;
    }
    let blur = u.physics.constants.blur;
    let mut packets: Vec<Pos> = u.packets().map(|p| p.position).collect();
    packets.retain(|p| new.iter().any(|n| n.distance(*p) < blur));
    let mut laid: Vec<Pos> = Vec::new();
    for p in new {
        let near = |q: &Pos| q.distance(p) < apart * 0.6;
        if !laid.iter().any(near) && !u.slate_within(p, apart * 0.6) && !packets.iter().any(|q| q.distance(p) < blur) {
            laid.push(p);
        }
    }
    u.lay_slate(&laid);
}

/// The config's constants, except where the source came with a value of its own: one that differs from what
/// play fields start with.
fn chosen(own: &Constants, tuned: &Constants) -> Constants {
    let usual = scene::sandbox().physics.constants;
    let pick = |own: f32, usual: f32, tuned: f32| if own != usual { own } else { tuned };
    Constants {
        gravity: pick(own.gravity, usual.gravity, tuned.gravity),
        dense: pick(own.dense, usual.dense, tuned.dense),
        burn: pick(own.burn, usual.burn, tuned.burn),
        drag: pick(own.drag, usual.drag, tuned.drag),
        friction: pick(own.friction, usual.friction, tuned.friction),
        mass_effect: pick(own.mass_effect, usual.mass_effect, tuned.mass_effect),
        turn: pick(own.turn, usual.turn, tuned.turn),
        easing: pick(own.easing, usual.easing, tuned.easing),
        full: pick(own.full, usual.full, tuned.full),
        apart: pick(own.apart, usual.apart, tuned.apart),
        spacing: pick(own.spacing, usual.spacing, tuned.spacing),
        nudge: pick(own.nudge, usual.nudge, tuned.nudge),
        follow: if own.follow != usual.follow { own.follow } else { tuned.follow },
        blur: pick(own.blur, usual.blur, tuned.blur),
        transfer: if own.transfer != usual.transfer { own.transfer } else { tuned.transfer },
        standing: if own.standing != usual.standing { own.standing } else { tuned.standing },
        contentment: pick(own.contentment, usual.contentment, tuned.contentment),
        ..*own
    }
}

/// Speed as heat: dim at rest, then red, amber, and white at 1.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The config lets every constant go to extremes, so the play field has to run at both ends of each.
    #[test]
    fn every_constant_runs_at_its_extremes() {
        type Change = fn(&mut Constants);
        let ends: &[(&str, Change)] = &[
            ("gravity up", |c| c.gravity = -0.5),
            ("gravity", |c| c.gravity = 0.5),
            ("drag", |c| c.drag = 1.0),
            ("no costs", |c| (c.drag, c.friction) = (0.0, 0.0)),
            ("friction", |c| c.friction = 1.0),
            ("mass eats momentum", |c| c.mass_effect = 5.0),
            ("mass keeps momentum", |c| c.mass_effect = -5.0),
            ("thin", |c| c.dense = 0.001),
            ("dense", |c| c.dense = 100.0),
            ("straight", |c| c.turn = 0.0),
            ("turning", |c| c.turn = 1.0),
            ("no easing", |c| c.easing = 0.0),
            ("all eased", |c| (c.easing, c.full) = (100.0, 0.0)),
            ("all in one spot", |c| (c.full, c.apart) = (10.0, 10.0)),
            ("far apart", |c| (c.spacing, c.nudge) = (10.0, 10.0)),
            ("sharp", |c| c.blur = 0.0),
            ("blurry", |c| c.blur = 1.0),
            ("content", |c| c.contentment = 0.1),
            ("no transfer", |c| c.transfer = false),
            ("nothing burns", |c| c.burn = 0.0),
            ("all burns", |c| c.burn = 100.0),
            ("standing grant", |c| c.standing = true),
            ("wild", |c| (c.gravity, c.drag, c.friction, c.turn) = (0.5, 0.0, 0.0, 1.0)),
        ];
        let scene = Source::Scene(scene::ALL.iter().find(|s| s.name == "Heavy into a pool").expect("the pool"));
        std::thread::scope(|all| {
            for (name, change) in ends {
                let scene = &scene;
                all.spawn(move || {
                    let mut tuned = scene::sandbox().physics.constants;
                    change(&mut tuned);
                    let (own, mut run) = scene.run(&scene::sandbox().physics.constants, scene::SANDBOX);
                    let before: usize = run.universe.cells.iter().map(|c| c.cached.len()).sum();
                    run.universe.tune(chosen(&own, &tuned));
                    assert_eq!(run.universe.physics.constants, tuned, "{name}: the config's value has to arrive");
                    for _ in 0..60 {
                        run.advance();
                    }
                    let packets: Vec<Packet> = run.universe.cells.iter().flat_map(|c| c.cached.clone()).collect();
                    assert!(packets.len() >= before, "{name}: {} of {before} left", packets.len());
                    assert!(packets.iter().all(|p| p.velocity().length().is_finite()), "{name}");
                });
            }
        });
    }
}
