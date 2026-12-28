//! The play field: v4's universe, drawn with shapes and played with. It starts as an empty sandbox; the
//! player menu loads a scene (`scene`, what the strips show) or a saved one, which runs on from there, or
//! loops as its strip does. Held touches pour the brush's matter, build walls or erase. With Debug on, a
//! readout in the corner says what is running and where the energy went.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Phase, Pointer, Screen, Shapes, rgba};
use v4::{Constants, Packet, Physics, Pos, ROW, Space};

use crate::matter;
use crate::overlay::{self, hex_corner, hex_fill};
use crate::scene::{self, Run, Scene, Start};
use crate::view::Rect;

/// The environment around the field, its cells, their centers, the walls, and the field's edge.
const ENVIRONMENT: u32 = 0x12151c;
const CELL: u32 = 0x1e212b;
const DOT: u32 = 0x363b49;
const WALL: u32 = 0x5b6472;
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
/// The share of what cells passed on that still shows a phase later.
const FADES: f32 = 0.92;

/// What a touch does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// Pours packets of this mass.
    Matter(f32),
    Wall,
    Erase,
}

/// What packets are drawn as. It is only a way of looking: the simulation is the same under all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A ball where each packet is.
    Balls,
    /// Six triangles to a cell, each coloured by the packets in it.
    Triangles,
    /// Squares, each coloured by the packets in it.
    Squares,
}

/// How many squares go across one cell.
pub const SQUARES: [f32; 5] = [3.0, 2.0, 1.0, 0.5, 1.0 / 3.0];

/// What the play field is running.
#[derive(Clone)]
pub enum Source {
    Sandbox,
    Scene(&'static Scene),
    Saved(Start),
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
    fn run(&self, tuned: &Constants) -> (Constants, Run) {
        let (start, settle) = match self {
            Source::Sandbox => (scene::sandbox(), 0),
            Source::Scene(s) => (s.start(), s.settle),
            Source::Saved(s) => (s.clone(), 0),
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
}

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
    pub motion: bool,
    /// Whether the momentum that cells pass on is drawn.
    pub flow: bool,
    pub shape: Shape,
    /// Index into [`SQUARES`], and whether every other row of them is shifted by half a square.
    pub squares: usize,
    pub offset: bool,
    /// What each cell passed on lately: how much, and which way.
    passed: Vec<(f32, Pos)>,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    /// Touches held down, by pointer id: where they are on screen, and where the brush last was.
    held: HashMap<u64, (Vec2, Vec2)>,
    /// How much of the brush's next packet is due, and how many there have been.
    due: f32,
    added: u32,
    /// Where the field sits on screen: its origin, and pixels per cell.
    place: (Vec2, f32),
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
            motion: false,
            flow: false,
            shape: Shape::Balls,
            squares: 2,
            offset: true,
            passed: Vec::new(),
            speed: 2,
            held: HashMap::new(),
            due: 1.0,
            added: 0,
            place: (Vec2::ZERO, 1.0),
        }
    }
}

impl Field {
    pub fn pointer(&mut self, p: Pointer) {
        match p.phase {
            Phase::Down => {
                self.held.insert(p.id, (p.pos, p.pos));
                self.due = 1.0;
            }
            Phase::Move => {
                if let Some((at, _)) = self.held.get_mut(&p.id) {
                    *at = p.pos;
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
            packets: u.packets().collect(),
            sources: Vec::new(),
        })
    }

    /// Runs the phases `dt` owes at the chosen speed. While paused there are none, but the brush still works.
    pub fn advance(&mut self, brush: Brush, settings: &Settings, dt: f32) {
        let over = self.looping && self.run.as_ref().is_some_and(|r| r.phase >= self.source.ends());
        if self.run.is_none() || over {
            let (own, run) = self.source.run(&settings.constants);
            self.passed = vec![Default::default(); run.universe.cells.len()];
            (self.own, self.run) = (own, Some(run));
        }
        self.paint(brush, settings, dt);
        let Some(run) = self.run.as_mut() else { return };
        run.universe.tune(chosen(&self.own, &settings.constants));
        let speed = SPEEDS[self.speed.min(SPEEDS.len() - 1)];
        // No more than a frame can keep up with, or it would fall farther and farther behind.
        self.owed = (self.owed + dt * settings.rate * speed).min((2.0 * speed).max(1.0));
        if self.paused {
            self.owed = if self.step { 1.0 } else { 0.0 };
        }
        self.step = false;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            run.advance();
            for (all, c) in self.passed.iter_mut().zip(&run.universe.cells) {
                *all = (all.0 * FADES, all.1 * FADES);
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
        for (at, last) in self.held.values_mut() {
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
            let steps = ((to - from).length() * 3.0).ceil() as usize;
            let touched = (0..=steps).map(|k| along(k as f32 / steps.max(1) as f32));
            let cells: Vec<usize> =
                touched.map(|p| (space.region(p), p)).filter(|&(i, p)| space.holds(i, p)).map(|(i, _)| i).collect();
            if brush == Brush::Wall {
                run.universe.set_walls(cells.into_iter().map(|i| (i, true)));
            } else {
                run.erase(&cells);
            }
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

    pub fn draw(&mut self, shapes: &mut Shapes, area: Rect, s: Screen, settings: &Settings) {
        self.arrange(area, s);
        shapes.rect(s.size * 0.5, s.size, rgba(ENVIRONMENT, 1.0));
        let Some(run) = self.run.as_ref() else { return };
        let (origin, scale) = self.place;
        let px = |p: Pos| origin + Vec2::new(p.x, p.y) * scale;
        let u = &run.universe;
        let space = u.physics.space;
        let ground = |i: usize| {
            let passed = if self.flow { self.passed[i].0 } else { 0.0 };
            if u.is_wall(i) { WALL } else { overlay::mix(CELL, PASSED, 0.7 * passed / (passed + 3.0)) }
        };
        // A region is the colour that has the most mass in it, or as hot as its packets are together.
        let ink = |all: &[Packet]| {
            let mass = |of: &dyn Fn(&&Packet) -> bool| all.iter().filter(of).map(|p| p.mass).sum::<f32>();
            if self.motion {
                let speed: f32 = all.iter().map(|p| p.velocity().length() * p.mass).sum();
                return heat(speed / mass(&|_| true) / settings.white_at.max(1e-3));
            }
            let by = |ink: &u32| (mass(&|p| p.colour == *ink), *ink);
            all.iter().map(|p| p.colour).max_by(|a, b| by(a).partial_cmp(&by(b)).expect("masses")).unwrap_or(CELL)
        };
        if self.shape == Shape::Squares {
            let grid = Grid::new(SQUARES[self.squares.min(SQUARES.len() - 1)], self.offset);
            let lies = |square| grid.lies(square, |i| u.is_wall(i), &space);
            let mut squares: HashMap<(i32, i32), Vec<Packet>> = HashMap::new();
            for p in u.packets() {
                squares.entry(grid.open_square(p.position, lies)).or_default().push(p);
            }
            let (least, most) = space.extent();
            let (first, last) = (grid.square(least), grid.square(most));
            for square in (first.1..=last.1).flat_map(|r| (first.0 - 1..=last.0 + 1).map(move |c| (c, r))) {
                let center = grid.center(square);
                let ink = match (squares.get(&square), lies(square)) {
                    (Some(all), _) => ink(all),
                    (None, Lies::Open) => ground(space.region(center)),
                    (None, Lies::Wall) => WALL,
                    (None, Lies::Outside) => continue,
                };
                // A touch larger, so that no seam shows between them.
                shapes.rect(px(center), grid.size * scale + Vec2::splat(0.5), rgba(ink, 1.0));
            }
        } else {
            for i in 0..u.cells.len() {
                let at = px(space.spot(i));
                hex_fill(shapes, at, scale * 1.01, ground(i));
                if self.shape == Shape::Balls && !u.is_wall(i) {
                    shapes.circle(at, (scale * 0.04).max(0.7), rgba(DOT, 1.0));
                }
            }
        }
        if self.shape == Shape::Triangles {
            for (i, c) in u.cells.iter().enumerate().filter(|(_, c)| !c.cached.is_empty()) {
                let mut sixths: [Vec<Packet>; 6] = Default::default();
                for p in &c.cached {
                    sixths[sixth(p.position)].push(*p);
                }
                for (k, all) in sixths.iter().enumerate().filter(|(_, all)| !all.is_empty()) {
                    overlay::sixth_fill(shapes, px(space.spot(i)), scale * 1.01, k, ink(all));
                }
            }
        }
        // The edge: a line on each side where a cell has no neighbour.
        let missing = |n: Option<usize>| n.is_none_or(|n| u.is_wall(n));
        let edged = |i: &usize| self.shape != Shape::Squares && !u.is_wall(*i);
        for i in (0..u.cells.len()).filter(edged) {
            for (way, _) in space.sides(i).filter(|(_, n)| missing(*n)) {
                // The corners on either side of that way.
                let k = sixth(way) + 6;
                let at = px(space.spot(i));
                let (a, b) = (hex_corner(at, scale, k), hex_corner(at, scale, k - 1));
                overlay::line(shapes, a, b, (scale * 0.06).max(1.0), rgba(EDGE, 1.0));
            }
        }
        if self.flow {
            for (i, (_, way)) in self.passed.iter().enumerate().filter(|(_, (_, way))| way.length() > 0.02) {
                let half = way.unit() * (0.38 * way.length() / (way.length() + 0.15));
                let (from, to) = (px(space.spot(i) - half), px(space.spot(i) + half));
                overlay::arrow(shapes, from, to, (scale * 0.05).max(1.0), rgba(PASSED, 0.9));
            }
        }
        if self.shape == Shape::Balls {
            let radius = (scale * 0.2).max(1.5);
            for p in u.packets() {
                shapes.circle(px(p.position), radius, rgba(ink(&[p]), 1.0));
            }
        }
        if settings.debug {
            let b = &run.books;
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
                    "energy: brought in {:.2} · from gravity {:.2} · traveled {:.2} · turned {:.2} · unexplained {:.4}",
                    b.brought,
                    b.given,
                    b.traveled,
                    b.turned,
                    run.unexplained()
                ),
            ];
            for (row, text) in lines.iter().enumerate() {
                let size = s.em(0.55);
                let left = s.em(0.9) + shapes.text_width(size, text) * 0.5;
                shapes.text(Vec2::new(left, s.em(0.5 + 0.75 * row as f32)), size, text, rgba(TEXT, 0.9));
            }
        }
    }
}

/// What a square lies on.
#[derive(Clone, Copy, PartialEq)]
enum Lies {
    Open,
    Wall,
    Outside,
}

/// Which sixth of a cell a place in it is in, as a triangle from its center to one side. They count from the
/// side on the right, clockwise on screen.
fn sixth(from: Pos) -> usize {
    (from.y.atan2(from.x) / std::f32::consts::FRAC_PI_3).round().rem_euclid(6.0) as usize
}

/// A grid of squares laid over the play field, apart from its cells. Its rows are as far apart for their width
/// as the rows of cells are, a little less than square, so that offset ones the size of a cell sit one to a
/// cell.
struct Grid {
    size: Vec2,
    offset: bool,
}

impl Grid {
    fn new(per_cell: f32, offset: bool) -> Grid {
        Grid { size: Vec2::new(1.0, ROW) / per_cell, offset }
    }

    fn shift(&self, row: i32) -> f32 {
        if self.offset && row.rem_euclid(2) == 1 { 0.5 } else { 0.0 }
    }

    fn square(&self, p: Pos) -> (i32, i32) {
        let row = (p.y / self.size.y).round() as i32;
        ((p.x / self.size.x - self.shift(row)).round() as i32, row)
    }

    fn center(&self, (column, row): (i32, i32)) -> Pos {
        Pos::new((column as f32 + self.shift(row)) * self.size.x, row as f32 * self.size.y)
    }

    /// A square is what its center is on. One larger than a cell is a wall if walls cover a good part of it, so
    /// that a wall one cell thick keeps fewer gaps.
    fn lies(&self, square: (i32, i32), is_wall: impl Fn(usize) -> bool, space: &Space) -> Lies {
        let center = self.center(square);
        if !space.holds(space.region(center), center) {
            return Lies::Outside;
        }
        if self.size.x <= 1.0 {
            return if is_wall(space.region(center)) { Lies::Wall } else { Lies::Open };
        }
        let part = |k: i32| k as f32 / 5.0;
        let spots = (-2..=2).flat_map(|r| (-2..=2).map(move |c| (c, r)));
        let walls = spots.filter(|&(c, r)| {
            let i = space.region(center + Pos::new(part(c) * self.size.x, part(r) * self.size.y));
            is_wall(i)
        });
        if walls.count() >= 10 { Lies::Wall } else { Lies::Open }
    }

    /// The square to show a packet in: the one it is in, or the nearest one that is open where that one is a
    /// wall or outside, since a square can cover some of both.
    fn open_square(&self, p: Pos, lies: impl Fn((i32, i32)) -> Lies) -> (i32, i32) {
        let (c, r) = self.square(p);
        if lies((c, r)) == Lies::Open {
            return (c, r);
        }
        let around = (r - 1..=r + 1).flat_map(|r| (c - 1..=c + 1).map(move |c| (c, r)));
        let open = around.filter(|&s| lies(s) == Lies::Open);
        let far = |s: &(i32, i32)| self.center(*s).distance(p);
        open.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((c, r))
    }
}

/// The config's constants, except where the source came with a value of its own: one that differs from what
/// play fields start with.
fn chosen(own: &Constants, tuned: &Constants) -> Constants {
    let usual = scene::sandbox().physics.constants;
    let pick = |own: f32, usual: f32, tuned: f32| if own != usual { own } else { tuned };
    Constants {
        gravity: pick(own.gravity, usual.gravity, tuned.gravity),
        dense: pick(own.dense, usual.dense, tuned.dense),
        drag: pick(own.drag, usual.drag, tuned.drag),
        friction: pick(own.friction, usual.friction, tuned.friction),
        heavier: pick(own.heavier, usual.heavier, tuned.heavier),
        turn: pick(own.turn, usual.turn, tuned.turn),
        room: pick(own.room, usual.room, tuned.room),
        transfer: if own.transfer != usual.transfer { own.transfer } else { tuned.transfer },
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

    #[test]
    fn offset_squares_as_wide_as_a_cell_sit_one_to_a_cell() {
        let space = scene::sandbox().physics.space;
        let grid = Grid::new(1.0, true);
        for i in 0..space.len() {
            let (r, c) = space.place(i);
            assert_eq!(grid.square(space.spot(i)), (c as i32, r as i32));
            assert!(grid.center((c as i32, r as i32)).distance(space.spot(i)) < 1e-4);
        }
    }

    #[test]
    fn squares_show_no_packet_in_a_wall_or_outside() {
        for name in ["Funnel", "Basin", "Straw"] {
            let scene = scene::ALL.iter().find(|s| s.name == name).expect("a scene");
            let mut run = scene.run(|_| {});
            (0..150).for_each(|_| run.advance());
            let u = &run.universe;
            for grid in [1.0, 2.0, 3.0].map(|n| Grid::new(n, true)) {
                let lies = |square| grid.lies(square, |i| u.is_wall(i), &u.physics.space);
                for p in u.packets() {
                    assert!(lies(grid.open_square(p.position, lies)) == Lies::Open, "{name}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn a_square_holds_its_center_and_a_sixth_its_side() {
        for (per_cell, offset) in SQUARES.iter().flat_map(|&n| [(n, false), (n, true)]) {
            let grid = Grid::new(per_cell, offset);
            for square in (-3..9).flat_map(|r| (-3..9).map(move |c| (c, r))) {
                assert_eq!(grid.square(grid.center(square)), square);
            }
        }
        for k in 0..6 {
            let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
            assert_eq!(sixth(Pos::new(cos, sin)), k);
        }
    }
}
