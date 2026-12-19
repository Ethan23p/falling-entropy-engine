//! The grid and sub-cell model (Shared Mental Model › Plans › Grid and sub-cell particles), as
//! data: cells on a lattice hold all the state, and packets, loose packages of data, keep
//! sub-cell positions. Each entity's properties are its fields here, under the plan's names.
//!
//! The lattice is seen two ways: as hexagons, each cell's region, for ownership (which cell caches
//! a packet), and as triangles between cell centres for feedback (which 3 cells weigh in). A
//! packet's 3 nearest cells are the corners of the triangle holding it.

use crate::Pos;
use crate::lattice::ROW;
use crate::lattice::{around, nearest3, spot};

/// Matter is a packet's mass and nothing else: rules act on mass, never on names (a smallest mass
/// stands in where a rule would divide by none).
pub const MASS_FLOOR: f32 = 1e-3;

/// The mass of air.
pub const AIR: f32 = 0.5;
/// The mass of sand.
pub const SAND: f32 = 2.0;
/// The mass of water.
pub const WATER: f32 = 1.0;
/// The mass of slate: static matter. With no end to its mass, no momentum moves it: whatever presses
/// into it comes back deflected, as off a surface (the same split by mass as between any two
/// packets, at its limit).
pub const SLATE: f32 = f32::INFINITY;
/// How close slate packets may sit to each other: closer than touching, so a wall of them has no
/// gaps a packet can slip through.
pub const SLATE_SPACING: f32 = 0.3;

/// Whether a packet of this mass is static (slate): nothing moves it.
pub fn is_static(mass: f32) -> bool {
    mass.is_infinite()
}

/// A packet's radius, in cell spacings: packets closer than twice this touch.
pub const RADIUS: f32 = 0.25;

/// Burn: momentum burned into a packet's free energy. Each phase burns `BURN / (1 + BURN)` of the
/// momentum the packet spent intending, moved or held back, whatever its mass (so falling speeds
/// up until that matches gravity's grant, and a jammed packet settles for a little momentum); a
/// halt keeps `1 / (1 + BURN × mass)` ([`Physics::keep`]): off a surface that much comes back;
/// between packets it is their restitution. Light matter carries momentum on; heavy matter burns
/// it where it lands.
pub const BURN: f32 = 0.1;
/// Scatter: momentum propagated into a packet spreads in a cone instead of going straight on, the
/// stronger the wider: it swings up to `SCATTER` radians either way (which way, by the hash of the
/// two packets' positions and the phase), toward `SCATTER` as its strength passes `SCATTER_AT`. The
/// sideways part it gains, the packet pushing loses, so momentum is conserved.
pub const SCATTER: f32 = 0.5;
pub const SCATTER_AT: f32 = 0.5;

/// Disperse: the share of exchanges between two packets (picked by the pair's hash) that go along a
/// line swung `CURL` radians off the line between them instead of straight on. Each is a whole pair
/// exchange, equal and opposite, so momentum is conserved and no motion is made or lost;
/// a swing of a right angle would push the pair apart sideways from nothing, so `CURL` stays short
/// of it. Which way it swings: with `SENSITIVITY` 0, by the hash of the pair; at 1, always toward
/// the side holding less momentum around the pair (where it seeks room, like a flood fill).
pub const DISPERSE: f32 = 0.5;
pub const CURL: f32 = 0.785;
pub const SENSITIVITY: f32 = 0.5;
/// The most curl, just short of a right angle.
pub const CURL_MOST: f32 = 1.4;

/// Contentment: a packet whose momentum's magnitude (per unit mass) is under `STILL × mass` doesn't
/// intend to move: heavier matter is satisfied to stay still holding more momentum (what comes to it
/// adds up until it breaks loose), so the constant small nudges of a pile don't wear it flat. Sand
/// (mass 2) is content under 0.16, water under 0.08, air under 0.04: water stays restless, sand piles.
pub const STILL: f32 = 0.08;

/// The most momentum (per unit mass) any packet, however heavy, is content holding.
pub const STILL_MOST: f32 = 0.25;

/// The share of deflected or propagated momentum a packet of this mass keeps.
pub fn keep(mass: f32) -> f32 {
    (1.0 - BURN * mass).max(0.0)
}
/// How many rounds of collisions the cells foresee in a phase: each packet makes at most one
/// exchange a round, with the packet it would meet first.
pub const ROUNDS: usize = 4;

/// How many times over the cells settle their bets on where packets will end a phase, each against
/// the last.
pub const BETS: usize = 3;

/// How many packets a cell can cache: a constant of the universe (a cell's perception is finite).
pub const CAPACITY: usize = 32;

/// Max speed: a packet moves at most one cell spacing per phase.
pub const MAX_SPEED: f32 = 1.0;

/// A loose package of data, with a location independent of any cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Air is 0.5, water 1, sand 2. Mass 0 is reserved for the fastest things in the universe.
    pub mass: f32,
    pub position: Pos,
    /// Magnitude and directionality, the joystick: the momentum the packet holds, per unit of its
    /// mass, in cell spacings per phase. It is the packet's intention to move; how far it moves is up
    /// to its constraints. Turning is a change of velocity like any other, through impulses.
    pub velocity: Pos,
    /// Where the packet intends to be next phase.
    pub intention: Pos,
    /// Free energy the packet holds: the momentum it has burned so far (moving, deflecting and
    /// propagating).
    pub energy: f32,
    pub colour: u32,
    pub phase: u32,
}

impl Packet {
    /// A packet at `position` holding `velocity`, intending to go where spending it takes it.
    pub fn new(mass: f32, position: Pos, velocity: Pos, colour: u32) -> Packet {
        Packet { mass, position, velocity, intention: position + travel(velocity), energy: 0.0, colour, phase: 0 }
    }

    /// The packet after an impulse: by Momentum, its velocity changes by the impulse over its mass.
    pub fn launched(&self, impulse: Pos) -> Packet {
        let v = self.velocity + impulse * (1.0 / self.mass.max(MASS_FLOOR));
        Packet { phase: self.phase, energy: self.energy, ..Packet::new(self.mass, self.position, v, self.colour) }
    }

    /// The name of the packet's matter: air or sand, by mass.
    pub fn matter(&self) -> &'static str {
        if self.mass == AIR {
            "air"
        } else if self.mass == WATER {
            "water"
        } else if self.mass == SAND {
            "sand"
        } else if is_static(self.mass) {
            "slate"
        } else {
            "matter"
        }
    }
}

/// Feedback a cell publishes for one packet intending into it, keyed by the packet's position and
/// phase (packets have no identity).
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub position: Pos,
    pub phase: u32,
    /// This cell's weight at the packet's intention: its share of the three cells weighing in.
    pub weight: f32,
    /// The momentum (per unit mass) this cell's gravity field grants the packet: its share of
    /// gravity.
    pub pull: Pos,
    /// The cell's hard surface, if the cell is at a boundary: a point the packet must not pass,
    /// whatever other feedback the packet receives. What the packet spends past it comes back
    /// deflected.
    pub constraint: Option<Surface>,
    /// The packets the packet could touch this phase, each a hard constraint: where each is now,
    /// its expected position at the end of the phase, its mass and velocity. The packet keeps out of
    /// each; momentum passes between them through `impulse`.
    pub touching: Vec<(Pos, Pos, f32, Pos)>,
    /// The collision impulse (per unit mass) this cell foresees for the packet from every collision
    /// it can see this phase, worked out together; the packet takes it by this cell's weight.
    pub impulse: Pos,
    /// What those collisions burn into the packet's energy, as this cell foresees it.
    pub spent: f32,
}

/// A hard surface: the line through `point` across `normal`, the unit direction of the boundary
/// field's gradient, pointing inward. Packets keep to the side the normal points to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub point: Pos,
    pub normal: Pos,
}

impl Surface {
    /// How far `p` is inside the surface (negative: past it).
    pub fn depth(&self, p: Pos) -> f32 {
        (p - self.point).dot(self.normal)
    }
}

/// A linear gradient field: the value rises along `slope` (per cell spacing), the same across the
/// field's whole reach; a packet travels down it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linear {
    pub slope: Pos,
}

/// A place on the lattice.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub row: i64,
    pub column: i64,
    /// Constant.
    pub position: Pos,
    pub phase: u32,
    /// This cell's value of each field, in the order of [`Grid::fields`].
    pub fields: Vec<f32>,
    pub cached: Vec<Packet>,
    pub feedback: Vec<Feedback>,
    /// The gravity field: a linear gradient, the same on every cell, rising upward.
    pub gravity: Linear,
    /// The boundary field, generated where the cell has no neighbour: a linear gradient rising
    /// inward, which becomes a hard surface at the cell's edge facing the missing neighbours.
    pub boundary: Option<Surface>,
    /// The momentum the cell's surface has absorbed, over all phases (how much it has deflected).
    pub absorbed: f32,
}

/// A feature of the environment, coupled to cells: each cell holds a value of it, and its reach is
/// one cell spacing (neighbouring cells' fields overlap), full at the cell and fading to nothing at
/// its neighbours. A field, not the cell, is what gives feedback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub name: &'static str,
    /// What the field's value means, translating straightforwardly to an effect.
    pub meaning: &'static str,
}

/// The distance field: 0 at a source cell, counting up by 1 per cell away.
pub const DISTANCE: usize = 0;

pub const FIELDS: [Field; 1] = [Field { name: "distance", meaning: "cells from the source" }];

/// Space, constants and boundaries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    /// Space: the lattice, `columns` by `rows` cells in offset rows.
    pub columns: u32,
    pub rows: u32,
    /// Space's density: cells per unit of space.
    pub density: f32,
    /// How many packets a cell can cache.
    pub capacity: usize,
    /// The outer boundary, a rectangle.
    pub boundary: (Pos, Pos),
    /// Gravity: the strength of the gravity field, the change in a packet's velocity per phase as
    /// it travels down the field, whatever its mass.
    pub gravity: f32,
    /// The rate of the losses, as shipped [`BURN`], and the scatter cone [`SCATTER`]; a scene may
    /// set them to 0 (billiard balls in space).
    pub burn: f32,
    pub scatter: f32,
    /// Disperse: the share of each exchange swung off the line, how far (`CURL`, radians), and how
    /// surely toward the side with less momentum (`SENSITIVITY`).
    pub disperse: f32,
    pub curl: f32,
    pub sensitivity: f32,
    /// The magnitude of momentum under which a packet is content, per unit of its mass ([`STILL`]),
    /// and the most for any mass ([`STILL_MOST`]).
    pub still: f32,
    pub still_most: f32,
    /// How strong a collision must be to swing its line half the scatter cone ([`SCATTER_AT`]).
    pub scatter_at: f32,
    /// Rounds of collisions the cells foresee a phase ([`ROUNDS`]), and how many times over they
    /// settle their bets on where packets end ([`BETS`]).
    pub rounds: usize,
    pub bets: usize,
    /// Restitution off a surface (or slate): the share of a packet's momentum into it that comes
    /// back. Negative: by the packet's mass ([`Physics::keep`]).
    pub surface_keep: f32,
    /// Restitution of a collision between equal masses, and between unequal ones. Negative: the
    /// pair's average keep.
    pub equal_keep: f32,
    pub unequal_keep: f32,
    /// Whether scatter and disperse also redirect what comes back off a surface (or slate), and the
    /// exchanges made after stepping, not only the cells' foreseen collisions.
    pub redirect_surfaces: bool,
    pub redirect_exchanges: bool,
}

impl Physics {
    /// The share of deflected or propagated momentum a packet of this mass keeps.
    pub fn keep(&self, mass: f32) -> f32 {
        1.0 / (1.0 + self.burn * mass)
    }

    /// The restitution of a collision between packets of masses `a` and `b`: the pair's average
    /// keep, unless set for equal or unequal masses.
    pub fn restitution(&self, a: f32, b: f32) -> f32 {
        let set = if (a - b).abs() <= 1e-3 * a.max(b) { self.equal_keep } else { self.unequal_keep };
        if set >= 0.0 { set.min(1.0) } else { (self.keep(a) + self.keep(b)) * 0.5 }
    }

    /// The restitution off a surface for a packet of this mass.
    pub fn surface_restitution(&self, mass: f32) -> f32 {
        if self.surface_keep >= 0.0 { self.surface_keep.min(1.0) } else { self.keep(mass) }
    }

    /// The share of what a packet of this mass spends intending that burns: what a halt doesn't
    /// keep. Light matter burns little; the heaviest burns nearly all, never more.
    pub fn burns(&self, mass: f32) -> f32 {
        1.0 - self.keep(mass)
    }

    /// The share of what a packet spends intending that burns as it moves: the same for every mass
    /// (`burn / (1 + burn)`), so heavy matter carries its momentum to where it lands, and mass
    /// tells only at halts.
    pub fn moving(&self) -> f32 {
        self.burn / (1.0 + self.burn)
    }

    /// The magnitude of momentum under which a packet of this mass is content: `still × mass`, up to
    /// `STILL_MOST` so the heaviest still get moving.
    pub fn still_at(&self, mass: f32) -> f32 {
        (self.still * mass).min(self.still_most)
    }

    /// A `columns` by `rows` lattice, its outer boundary half a spacing outside the outer cells.
    pub fn new(columns: u32, rows: u32) -> Physics {
        let max = Pos::new(columns as f32 - 0.5 + 0.5, (rows - 1) as f32 * ROW + 0.5);
        Physics {
            columns,
            rows,
            density: 1.0,
            capacity: CAPACITY,
            boundary: (Pos::new(-0.5, -0.5), max),
            gravity: 0.12,
            burn: BURN,
            scatter: SCATTER,
            disperse: DISPERSE,
            curl: CURL,
            sensitivity: SENSITIVITY,
            still: STILL,
            still_most: STILL_MOST,
            scatter_at: SCATTER_AT,
            rounds: ROUNDS,
            bets: BETS,
            surface_keep: -1.0,
            equal_keep: -1.0,
            unequal_keep: -1.0,
            redirect_surfaces: false,
            redirect_exchanges: false,
        }
    }
}

/// Every cell, the packets they cache, and physics.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub physics: Physics,
    pub cells: Vec<Cell>,
    /// Packets destroyed because the cell whose region held them was full: shown loudly.
    pub destroyed: usize,
    /// Packets placed from outside since the start (a brush, a scene's pour).
    pub stamped: usize,
    /// The energy ledger: what entered and left the system, and what nothing explains.
    pub ledger: Ledger,
    /// The last phase's transfers of momentum, for observers (nothing reads them back).
    pub flows: Vec<Flow>,
}

/// One transfer of momentum in a phase, kept for observers: where it happened, and the momentum
/// (mass x velocity) it moved, pointing the way it went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    pub at: Pos,
    pub momentum: Pos,
    pub kind: FlowKind,
}

/// What carried a [`Flow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowKind {
    /// A collision impulse the cells foresaw, taken up by the packet at `at`.
    Collision,
    /// A collision made after stepping (one packet held the other back), taken up by the packet.
    Exchange,
    /// Momentum a surface (or slate) took off the packet at `at`, pointing into the surface.
    Surface,
    /// Momentum the packet at `at` burned into its energy, pointing the way it was going.
    Burn,
}

/// The momentum books, kept by the observer over passes (momentum, per its direction). Gravity
/// grants momentum; the brush brings it in with the packets it places; moving and halts burn some
/// into packets' energy; surfaces take what they deflect (what's refused into them, and what comes
/// back pointing the other way); destroyed packets carry theirs off; and the packets hold the rest.
/// What propagates between packets only changes holder (less its burn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledger {
    pub granted: Pos,
    pub added: Pos,
    /// Burned into packets' energy by moving and by halts (off surfaces, and exchanges between packets).
    pub burned: Pos,
    pub surfaces: Pos,
    pub destroyed: Pos,
    /// What the cells' collision impulses added up to, as packets blended their three cells'
    /// views: nothing where the cells agree.
    pub mediated: Pos,
    /// What the books don't explain: should stay at nothing.
    pub drift: Pos,
    /// Not a book of momentum but a gauge: how much momentum met momentum pointing the other way and
    /// cancelled out, as packets took up what came to them (gravity's grant, what neighbours
    /// propagated), summed as magnitudes over all phases; and over the last phase alone.
    pub cancelled: f32,
    pub cancelled_last: f32,
}

impl Default for Ledger {
    fn default() -> Ledger {
        let zero = Pos::new(0.0, 0.0);
        Ledger {
            granted: zero,
            added: zero,
            burned: zero,
            surfaces: zero,
            destroyed: zero,
            mediated: zero,
            drift: zero,
            cancelled: 0.0,
            cancelled_last: 0.0,
        }
    }
}

/// `v`'s direction, unit length (zero for no length).
pub fn unit(v: Pos) -> Pos {
    let len = v.length();
    if len > 1e-9 { v * (1.0 / len) } else { Pos::new(0.0, 0.0) }
}

/// Where momentum `v` (per unit mass) intends to move a packet this phase: all of it, at most max
/// speed (the momentum itself isn't capped: what the packet holds past that it still holds).
pub fn travel(v: Pos) -> Pos {
    let d = v;
    let len = d.length();
    if len > MAX_SPEED { d * (MAX_SPEED / len) } else { d }
}

/// When, over this phase (0 to 1), a pair `d` apart and moving `v` relative to each other first
/// comes within `r`: at once if it already is; never (`None`) if it doesn't this phase.
pub fn first_touch(d: Pos, v: Pos, r: f32) -> Option<f32> {
    let c = d.dot(d) - r * r;
    if c <= 0.0 {
        return Some(0.0);
    }
    let a = v.dot(v);
    let b = 2.0 * d.dot(v);
    if a < 1e-12 || b >= 0.0 {
        return None;
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    (0.0..=1.0).contains(&t).then_some(t)
}

/// The hard constraint a packet at `p` heading for `to` meets in another at `q` expected at `end`:
/// the earliest point their paths come to touching, as the line between them there (from the other
/// toward the packet, unit length) and how far apart along it the packet must end from `end`. One it
/// already touches it can't move any deeper into (measured from `end`). `None`: their paths don't
/// meet this phase.
fn blocked(p: Pos, to: Pos, q: Pos, end: Pos) -> Option<(Pos, f32)> {
    let d = p - q;
    if d.length() < 2.0 * RADIUS {
        let apart = p - end;
        let now = apart.length();
        return (now >= 1e-6).then(|| (apart * (1.0 / now), now.min(2.0 * RADIUS)));
    }
    let v = (to - p) - (end - q);
    let t = first_touch(d, v, 2.0 * RADIUS)?;
    let n = unit(d + v * t);
    (n.length() > 0.5).then_some((n, 2.0 * RADIUS))
}

impl Grid {
    /// Every cell at phase 0, with no packets; the distance field holds nothing yet (infinite).
    pub fn new(physics: Physics) -> Grid {
        let mut cells = Vec::new();
        for row in 0..physics.rows as i64 {
            for column in 0..physics.columns as i64 {
                let position = spot(row, column);
                cells.push(Cell {
                    row,
                    column,
                    position,
                    phase: 0,
                    fields: vec![f32::INFINITY],
                    cached: Vec::new(),
                    feedback: Vec::new(),
                    gravity: Linear { slope: Pos::new(0.0, -physics.gravity) },
                    boundary: None,
                    absorbed: 0.0,
                });
            }
        }
        let mut grid = Grid { physics, cells, destroyed: 0, stamped: 0, ledger: Ledger::default(), flows: Vec::new() };
        for i in 0..grid.cells.len() {
            grid.cells[i].boundary = grid.boundary_field(i);
        }
        grid
    }

    /// The boundary field cell `i` generates from the neighbours it lacks: none with every
    /// neighbour present; otherwise a linear gradient rising inward (away from the missing
    /// neighbours), which becomes a hard surface at the cell's edge facing them, half a spacing
    /// out. Neighbouring boundary cells' surfaces meet edge to edge.
    pub fn boundary_field(&self, i: usize) -> Option<Surface> {
        let c = &self.cells[i];
        let away = around(c.row, c.column)
            .into_iter()
            .filter(|&(r, col)| self.at(r, col).is_none())
            .fold(Pos::new(0.0, 0.0), |s, (r, col)| s + (c.position - spot(r, col)));
        let len = away.length();
        (len > 1e-6).then(|| {
            let normal = away * (1.0 / len);
            Surface { point: c.position - normal * 0.5, normal }
        })
    }

    /// The momentum every packet holds.
    pub fn momentum(&self) -> Pos {
        self.packets().iter().filter(|p| !is_static(p.mass)).fold(Pos::new(0.0, 0.0), |s, p| s + p.velocity * p.mass)
    }

    /// The free energy every packet holds (the momentum it has burned).
    pub fn energy(&self) -> f32 {
        self.packets().iter().map(|p| p.energy).sum()
    }

    /// The momentum all cells' surfaces have absorbed.
    pub fn absorbed(&self) -> f32 {
        self.cells.iter().map(|c| c.absorbed).sum()
    }

    /// Book the packets cached now as brought in from outside (a scene's start).
    pub fn book_start(&mut self) {
        self.ledger.added = self.ledger.added + self.momentum();
    }

    /// The books' balance: what they say the packets should hold, less what they hold (drift is
    /// kept phase by phase; this is the long way round, for a look).
    pub fn balance(&self) -> Pos {
        let l = self.ledger;
        l.granted + l.added - l.burned - l.surfaces - l.destroyed - self.momentum()
    }

    /// Place a packet from outside the system (a brush), into the cell whose region holds it, if
    /// that cell has room; the momentum it brings is written in the books. Returns whether it fit.
    pub fn stamp(&mut self, p: Packet) -> bool {
        let home = self.nearest(p.position)[0];
        if self.cells[home].cached.len() >= self.physics.capacity {
            return false;
        }
        let p = Packet { phase: self.cells[home].phase, ..p };
        if !is_static(p.mass) {
            self.ledger.added = self.ledger.added + p.velocity * p.mass;
        }
        self.cells[home].cached.push(p);
        self.stamped += 1;
        true
    }

    /// Whether there's room for a packet at `p`: inside the field and the hard surface of the cell
    /// whose region holds it, and touching no packet.
    pub fn room(&self, p: Pos) -> bool {
        self.room_for(p, 0.0)
    }

    /// Whether there's room at `p` for a packet of this mass: as [`Grid::room`], but slate may sit
    /// as close as [`SLATE_SPACING`] to other slate.
    pub fn room_for(&self, p: Pos, mass: f32) -> bool {
        let (lo, hi) = self.physics.boundary;
        if p.x <= lo.x || p.y <= lo.y || p.x >= hi.x || p.y >= hi.y {
            return false;
        }
        let home = self.nearest(p)[0];
        if self.cells[home].boundary.is_some_and(|s| s.depth(p) < 0.0) {
            return false;
        }
        let apart = |q: &Packet| if is_static(mass) && is_static(q.mass) { SLATE_SPACING } else { 2.0 * RADIUS };
        !self.within(home, 1).iter().any(|&j| self.cells[j].cached.iter().any(|q| q.position.distance(p) < apart(q)))
    }

    /// The cell at row `r`, column `c`, if it's on the lattice.
    pub fn at(&self, r: i64, c: i64) -> Option<usize> {
        let (columns, rows) = (self.physics.columns as i64, self.physics.rows as i64);
        ((0..rows).contains(&r) && (0..columns).contains(&c)).then_some((r * columns + c) as usize)
    }

    /// The cells adjacent to cell `i`.
    pub fn neighbours(&self, i: usize) -> Vec<usize> {
        let c = &self.cells[i];
        around(c.row, c.column).into_iter().filter_map(|(r, c)| self.at(r, c)).collect()
    }

    /// The 3 cells nearest `p`, nearest first: the corners of the triangle holding it.
    pub fn nearest(&self, p: Pos) -> [usize; 3] {
        nearest3(self.physics.columns, self.physics.rows, p)
    }

    /// The cell whose region (hexagon) holds `p`: the nearest of its 3 nearest cells.
    pub fn region(&self, p: Pos) -> usize {
        self.nearest(p)[0]
    }

    /// Each of the 3 nearest cells' weight at `p`: each cell's radial field sampled at `p` (1 at
    /// the cell's centre, fading to 0 one spacing out), shared so the three sum to 1. Beyond every
    /// field's reach, the nearest cell weighs it all.
    pub fn weights(&self, p: Pos) -> ([usize; 3], [f32; 3]) {
        let n = self.nearest(p);
        let w = n.map(|i| (1.0 - self.cells[i].position.distance(p)).max(0.0));
        let sum: f32 = w.iter().sum();
        if sum <= 1e-6 {
            return (n, [1.0, 0.0, 0.0]);
        }
        (n, w.map(|x| x / sum))
    }

    /// Field `k`'s value and slope at `p`, from the three weighted values of the triangle holding
    /// `p`: across a triangle the field is a flat plane, so its slope is the same throughout.
    pub fn sample(&self, k: usize, p: Pos) -> (f32, Pos) {
        let (n, w) = self.weights(p);
        let v = n.map(|i| self.cells[i].fields[k]);
        let value = v[0] * w[0] + v[1] * w[1] + v[2] * w[2];
        (value, self.slope(n, k))
    }

    /// Field `k`'s slope across the triangle with corners `tri`: the plane through its corners'
    /// values. Zero where a corner holds no value yet.
    pub fn slope(&self, tri: [usize; 3], k: usize) -> Pos {
        let [a, b, c] = tri.map(|i| self.cells[i].position);
        let [va, vb, vc] = tri.map(|i| self.cells[i].fields[k]);
        if !(va.is_finite() && vb.is_finite() && vc.is_finite()) {
            return Pos::new(0.0, 0.0);
        }
        let (e1, e2) = (b - a, c - a);
        let (d1, d2) = (vb - va, vc - va);
        let det = e1.x * e2.y - e2.x * e1.y;
        if det.abs() < 1e-6 {
            return Pos::new(0.0, 0.0);
        }
        Pos::new((d1 * e2.y - d2 * e1.y) / det, (e1.x * d2 - e2.x * d1) / det)
    }

    /// Every triangle between cell centres, once each: below each cell, the one toward its right
    /// neighbour and the one between its two lower neighbours.
    pub fn triangles(&self) -> Vec<[usize; 3]> {
        let mut out = Vec::new();
        for (i, cell) in self.cells.iter().enumerate() {
            let [_, right, _, _, low_left, low_right] = around(cell.row, cell.column);
            let at = |(r, c): (i64, i64)| self.at(r, c);
            if let (Some(r), Some(lr)) = (at(right), at(low_right)) {
                out.push([i, r, lr]);
            }
            if let (Some(ll), Some(lr)) = (at(low_left), at(low_right)) {
                out.push([i, ll, lr]);
            }
        }
        out
    }

    /// Whether cell `i` is ready for its next phase: no neighbour is behind it.
    pub fn ready(&self, i: usize) -> bool {
        let phase = self.cells[i].phase;
        self.neighbours(i).iter().all(|&j| self.cells[j].phase >= phase)
    }

    /// Mutate fields, for the distance field from `source`: each cell takes, from the published
    /// values, the smallest neighbouring value plus 1 (the source holds 0). Whether any changed.
    pub fn mutate_distance(&mut self, source: usize) -> bool {
        let published: Vec<f32> = self.cells.iter().map(|c| c.fields[DISTANCE]).collect();
        let mut changed = false;
        for i in 0..self.cells.len() {
            let v = if i == source {
                0.0
            } else {
                self.neighbours(i).iter().map(|&j| published[j] + 1.0).fold(f32::INFINITY, f32::min)
            };
            changed |= v != published[i];
            self.cells[i].fields[DISTANCE] = v;
        }
        changed
    }

    /// Clears the distance field, ready to propagate from a new source.
    pub fn clear_distance(&mut self) {
        for c in &mut self.cells {
            c.fields[DISTANCE] = f32::INFINITY;
        }
    }

    /// Cache: each packet goes to the cell whose region holds its position, up to capacity. The
    /// packets no cell had room for.
    pub fn cache(&mut self, packets: &[Packet]) -> Vec<Packet> {
        for c in &mut self.cells {
            c.cached.clear();
        }
        let mut dropped = Vec::new();
        for p in packets {
            let i = self.region(p.position);
            if self.cells[i].cached.len() < self.physics.capacity {
                self.cells[i].cached.push(*p);
            } else {
                dropped.push(*p);
            }
        }
        dropped
    }

    /// Every cached packet, cell by cell.
    pub fn packets(&self) -> Vec<Packet> {
        self.cells.iter().flat_map(|c| c.cached.iter().copied()).collect()
    }

    /// How far packet `p` intends to move this phase: by all the momentum it holds, at most max speed;
    /// nothing when the packet is static, or content: the magnitude of its momentum is under
    /// [`Physics::still_at`] its mass, so heavy matter is satisfied to stay put holding more momentum
    /// than light matter is.
    pub fn intends(&self, p: &Packet) -> Pos {
        if is_static(p.mass) || self.content(p) { Pos::new(0.0, 0.0) } else { travel(p.velocity) }
    }

    /// Whether packet `p` is content: the magnitude of its momentum is under [`Physics::still_at`]
    /// its mass, so it doesn't intend to move.
    pub fn content(&self, p: &Packet) -> bool {
        p.velocity.length() < self.physics.still_at(p.mass.max(MASS_FLOOR))
    }

    /// Whether packet `a` meets packet `b` this phase: as each goes where it intends, they come within
    /// touching while closing on each other. When they first touch (at once, if they already do), and
    /// the line from `a` toward `b` there (swung within the scatter cone by a hash of the pair, the
    /// same seen from either end), with how fast `a` closes on `b` along it.
    fn meeting(&self, a: &Packet, b: &Packet) -> Option<(f32, Pos, f32)> {
        if is_static(a.mass) || is_static(b.mass) {
            return None;
        }
        let (ta, tb) = (self.intends(a), self.intends(b));
        let d0 = b.position - a.position;
        if d0.length() > 2.0 * RADIUS + ta.length() + tb.length() + 1e-4 {
            return None;
        }
        let t = first_touch(d0, tb - ta, 2.0 * RADIUS)?;
        let line = unit(d0 + (tb - ta) * t);
        if line.length() < 0.5 {
            return None;
        }
        let key = |p: Pos| (p.x.to_bits(), p.y.to_bits());
        let flip = key(a.position) >= key(b.position);
        let canon = if flip { line * -1.0 } else { line };
        let side = (pair_hash(a, b) & 0xffff) as f32 / 32768.0 - 1.0;
        let closing = (a.velocity - b.velocity).dot(line).max(0.0);
        let angle = self.physics.scatter * closing / (closing + self.physics.scatter_at) * side;
        let swung = rotate(canon, angle);
        let line = if flip { swung * -1.0 } else { swung };
        let c = (a.velocity - b.velocity).dot(line);
        (c > 1e-7).then_some((t, line, c))
    }
    /// The line packet `a`'s exchange with `b` disperses along: `line` (from `a` toward `b`) swung by
    /// curl, to the side the pair's hash picks, or (by sensitivity) to the side where less momentum
    /// lies ahead of the two packets: `b` pushed along the swung line, `a` back along it. Worked out
    /// in the pair's own order, so seen from either end it is the same line, reversed.
    fn dispersed(&self, a: &Packet, b: &Packet, line: Pos, near: &[Packet]) -> Pos {
        let key = |p: Pos| (p.x.to_bits(), p.y.to_bits());
        let (lo, hi, line) = if key(a.position) < key(b.position) { (a, b, line) } else { (b, a, line * -1.0) };
        let curl = self.physics.curl.clamp(0.0, CURL_MOST);
        // The momentum lying ahead of each packet along where it would be pushed.
        let ahead = |p: &Packet, way: Pos| -> f32 {
            near.iter()
                .filter(|r| !same(r, lo) && !same(r, hi) && !is_static(r.mass))
                .map(|r| {
                    let d = r.position - p.position;
                    let len = d.length();
                    if !(1e-6..=2.0 * RADIUS + 0.5).contains(&len) {
                        return 0.0;
                    }
                    r.mass * r.velocity.length() * (d.dot(way) / len).max(0.0)
                })
                .sum()
        };
        let load = |sign: f32| {
            let u = rotate(line, sign * curl);
            ahead(hi, u) + ahead(lo, u * -1.0)
        };
        let h = pair_hash(a, b);
        let coin = ((h >> 20) & 0xffff) as f32 / 65536.0;
        let random = if (h >> 40) & 1 == 0 { 1.0 } else { -1.0 };
        let sign = if coin < self.physics.sensitivity.clamp(0.0, 1.0) {
            if load(1.0) <= load(-1.0) { 1.0 } else { -1.0 }
        } else {
            random
        };
        let swung = rotate(line, sign * curl);
        if key(a.position) < key(b.position) { swung } else { swung * -1.0 }
    }

    /// The collisions the cells foresee this phase, for every packet in the order of
    /// [`Grid::packets`]: the collision impulse (per unit mass) it takes, and what they burn into its
    /// energy. Every meeting is a collision, taken soonest first: in each round, a packet takes up the
    /// meeting it would come to first (closing fastest among ties), and where the other packet's
    /// first is this one too, the pair makes its whole billiard exchange (their relative speed along
    /// the line between them where they first touch, split by mass, restitution the pair's average
    /// keep). Rounds go on, with the momentum each exchange left, until no pair is still closing or
    /// [`ROUNDS`] have passed: one exchange per packet per round, as a cellular automaton pairs its
    /// cells each tick, so each is whole, equal and opposite and no motion is made. Disperse swings a
    /// share of the exchanges off the line.
    fn collisions(&self, ps: &[Packet], start: &[usize]) -> Vec<(Pos, f32)> {
        let zero = Pos::new(0.0, 0.0);
        // Every meeting, by its geometry: when the pair first touches, and the line there.
        let mut meets: Vec<Vec<(usize, f32, Pos)>> = vec![Vec::new(); ps.len()];
        let mut nears: Vec<Vec<usize>> = vec![Vec::new(); ps.len()];
        for (i, c) in self.cells.iter().enumerate() {
            if c.cached.is_empty() {
                continue;
            }
            let near: Vec<usize> = self.within(i, 3).iter().flat_map(|&j| start[j]..start[j + 1]).collect();
            for a in start[i]..start[i + 1] {
                for &b in near.iter().filter(|&&b| b != a) {
                    if let Some((t, line, _)) = self.meeting(&ps[a], &ps[b]) {
                        meets[a].push((b, t, line));
                    }
                }
                nears[a] = near.clone();
            }
        }
        let mut velocity: Vec<Pos> = ps.iter().map(|p| p.velocity).collect();
        let mut spent = vec![0.0; ps.len()];
        for _ in 0..self.physics.rounds {
            // Each packet's first meeting still closing, with the momentum the last round left.
            let first: Vec<Option<(usize, Pos, f32)>> = (0..ps.len())
                .map(|a| {
                    meets[a]
                        .iter()
                        .filter_map(|&(b, t, line)| {
                            let c = (velocity[a] - velocity[b]).dot(line);
                            (c > 1e-7).then_some((b, t, line, c))
                        })
                        .min_by(|x, y| {
                            x.1.total_cmp(&y.1).then_with(|| y.3.total_cmp(&x.3)).then_with(|| {
                                let k = |p: Pos| (p.x.to_bits(), p.y.to_bits());
                                k(ps[x.0].position).cmp(&k(ps[y.0].position))
                            })
                        })
                        .map(|(b, _, line, c)| (b, line, c))
                })
                .collect();
            let mut any = false;
            let mut next = velocity.clone();
            for a in 0..ps.len() {
                let Some((b, line, closing)) = first[a] else { continue };
                if first[b].is_none_or(|(r, _, _)| r != a) {
                    continue;
                }
                any = true;
                let (p, q) = (&ps[a], &ps[b]);
                let (ma, mb) = (p.mass.max(MASS_FLOOR), q.mass.max(MASS_FLOOR));
                let e = self.physics.restitution(ma, mb);
                // One whole exchange along `line`, closing at `c` along it.
                let exchange = |line: Pos, c: f32| {
                    (line * (-(1.0 + e) * mb / (ma + mb) * c), 0.5 * (1.0 - e) * ma * mb / (ma + mb) * c)
                };
                let (mut push, mut burn) = exchange(line, closing);
                // Disperse: that share of exchanges (by the pair's hash) goes wholly along the swung
                // line instead, still one whole exchange (a blend of the two would lose motion).
                let d = self.physics.disperse.clamp(0.0, 1.0);
                let coin = ((pair_hash(p, q) >> 4) & 0xffff) as f32 / 65536.0;
                if coin < d {
                    let near: Vec<Packet> = nears[a].iter().map(|&k| ps[k]).collect();
                    let swung = self.dispersed(p, q, line, &near);
                    let cs = (velocity[a] - velocity[b]).dot(swung);
                    if cs > 0.0 {
                        (push, burn) = exchange(swung, cs);
                    }
                }
                next[a] = next[a] + push;
                spent[a] += burn;
            }
            velocity = next;
            if !any {
                break;
            }
        }
        (0..ps.len())
            .map(|a| if is_static(ps[a].mass) { (zero, 0.0) } else { (velocity[a] - ps[a].velocity, spent[a]) })
            .collect()
    }

    /// Give feedback: each cell reads the packets cached within three rings of itself (a packet
    /// moves at most one cell spacing a phase, so that holds every packet that can intend into it,
    /// and every packet those can touch), and for each packet intending into its fields (the cell
    /// is among the intention's 3 nearest) publishes:
    /// - its share of gravity's grant: down the cell's gravity field, by the cell's weight at the
    ///   intention (its radial field there), so the three shares sum to gravity whatever the
    ///   packet's mass;
    /// - at a boundary, the cell's hard surface;
    /// - the packets it could touch, with where each is expected to be at the end of the phase: hard
    ///   constraints too;
    /// - the collision impulse it foresees for the packet (see [`Grid::collisions`]).
    pub fn give_feedback(&mut self) {
        let ps = self.packets();
        let mut start = Vec::with_capacity(self.cells.len() + 1);
        let mut n = 0;
        for c in &self.cells {
            start.push(n);
            n += c.cached.len();
        }
        start.push(n);
        let hits = self.collisions(&ps, &start);
        // Each packet's expected position at the end of the phase, as any cell can work it out from
        // what's published: where it intends to go (with gravity's grant and its collision impulse),
        // settled against its constraints (the surfaces of its intention's nearest cells, and the
        // packets it could touch, where those are expected to be). Each guess is settled against the
        // last, a few times over, so the cells' bets agree with what the packets will do.
        let mut touch: Vec<Vec<usize>> = vec![Vec::new(); ps.len()];
        let mut sets: Vec<(Pos, Vec<(usize, Surface)>)> = Vec::with_capacity(ps.len());
        for (j, c) in self.cells.iter().enumerate() {
            if c.cached.is_empty() {
                continue;
            }
            let near: Vec<usize> = self.within(j, 3).iter().flat_map(|&i| start[i]..start[i + 1]).collect();
            for k in start[j]..start[j + 1] {
                touch[k] = near
                    .iter()
                    .copied()
                    .filter(|&b| {
                        let apart = (ps[b].position - ps[k].position).length();
                        b != k && apart > 0.0 && apart <= 2.0 * RADIUS + 2.0 * MAX_SPEED
                    })
                    .collect();
            }
        }
        for (k, p) in ps.iter().enumerate() {
            let goes = if is_static(p.mass) || self.content(p) {
                Pos::new(0.0, 0.0)
            } else {
                travel(p.velocity + Pos::new(0.0, self.physics.gravity) + hits[k].0)
            };
            let surfaces =
                self.nearest(p.intention).into_iter().filter_map(|j| self.cells[j].boundary.map(|s| (j, s))).collect();
            sets.push((goes, surfaces));
        }
        let mut ends: Vec<Pos> = ps.iter().zip(&sets).map(|(p, (goes, _))| p.position + *goes).collect();
        for _ in 0..self.physics.bets {
            ends = (0..ps.len())
                .map(|k| {
                    let (goes, surfaces) = &sets[k];
                    if goes.length() == 0.0 {
                        return ps[k].position;
                    }
                    let touching: Vec<(Pos, Pos, f32, Pos)> =
                        touch[k].iter().map(|&b| (ps[b].position, ends[b], ps[b].mass, ps[b].velocity)).collect();
                    self.settle(ps[k].position, *goes, &touching, surfaces.clone()).0
                })
                .collect();
        }
        let mut all = Vec::with_capacity(self.cells.len());
        for i in 0..self.cells.len() {
            let mut out = Vec::new();
            let around: Vec<usize> = self.within(i, 3).iter().flat_map(|&j| start[j]..start[j + 1]).collect();
            for &a in &around {
                let p = &ps[a];
                let (n, w) = self.weights(p.intention);
                let Some(k) = n.iter().position(|&c| c == i) else { continue };
                let pull = self.cells[i].gravity.slope * -w[k];
                let touching = around
                    .iter()
                    .filter(|&&b| {
                        let apart = (ps[b].position - p.position).length();
                        b != a && apart > 0.0 && apart <= 2.0 * RADIUS + 2.0 * MAX_SPEED
                    })
                    .map(|&b| (ps[b].position, ends[b], ps[b].mass, ps[b].velocity + hits[b].0))
                    .collect();
                out.push(Feedback {
                    position: p.position,
                    phase: p.phase,
                    weight: w[k],
                    pull,
                    constraint: self.cells[i].boundary,
                    touching,
                    impulse: hits[a].0,
                    spent: hits[a].1,
                });
            }
            all.push(out);
        }
        for (c, f) in self.cells.iter_mut().zip(all) {
            c.feedback = f;
        }
    }
    /// The cells within `rings` rings of cell `i` (itself included).
    pub fn within(&self, i: usize, rings: i64) -> Vec<usize> {
        let c = &self.cells[i];
        let mut out = Vec::new();
        for r in c.row - rings..=c.row + rings {
            for col in c.column - rings - 1..=c.column + rings + 1 {
                if let Some(j) = self.at(r, col)
                    && self.cells[j].position.distance(c.position) <= rings as f32 + 0.01
                {
                    out.push(j);
                }
            }
        }
        out
    }

    /// Where a packet at `from` setting out by `travel` ends, held by its hard constraints: each
    /// packet it would touch along the way (`touching`: where each is, where it's expected to be)
    /// blocks it at the earliest point their paths meet, a half-plane through that point across the
    /// line between them there (it slides along it); one it already touches it can't move deeper
    /// into; and it never passes a surface. The constraints are taken in turn a few times over, so
    /// they settle together; the surfaces of the cells nearest where it ends up hold too (published
    /// state), gathered until no new one turns up. Where it ends, how far each packet and each
    /// surface (with the cell it belongs to) held it back.
    #[allow(clippy::type_complexity)]
    fn settle(
        &self,
        from: Pos,
        travel: Pos,
        touching: &[(Pos, Pos, f32, Pos)],
        mut surfaces: Vec<(usize, Surface)>,
    ) -> (Pos, Vec<Pos>, Vec<(usize, Surface)>, Vec<Pos>) {
        let zero = Pos::new(0.0, 0.0);
        let mut at = from + travel;
        let mut into_packets = vec![zero; touching.len()];
        let mut into_surfaces = vec![zero; surfaces.len()];
        for _ in 0..3 {
            for _ in 0..4 {
                for (k, &(q, end, _, _)) in touching.iter().enumerate() {
                    let Some((n, apart)) = blocked(from, at, q, end) else { continue };
                    let depth = (at - end).dot(n) - apart;
                    if depth < 0.0 {
                        at = at - n * depth;
                        into_packets[k] = into_packets[k] + n * depth;
                    }
                }
                for (k, &(_, s)) in surfaces.iter().enumerate() {
                    let depth = s.depth(at);
                    if depth < 0.0 {
                        at = at - s.normal * depth;
                        into_surfaces[k] = into_surfaces[k] + s.normal * depth;
                    }
                }
            }
            let mut more = false;
            for j in self.nearest(at) {
                if let Some(s) = self.cells[j].boundary
                    && !surfaces.iter().any(|&(i, _)| i == j)
                    && s.depth(at) < 0.0
                {
                    surfaces.push((j, s));
                    into_surfaces.push(zero);
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        // Constraints that can't all hold at once (it slid out of one into another): it stops
        // short instead, at the earliest point along its path that any of them blocks.
        let broken = touching.iter().any(|&(q, end, _, _)| {
            blocked(from, at, q, end).is_some_and(|(n, apart)| (at - end).dot(n) - apart < -1e-4)
        }) || surfaces.iter().any(|&(_, s)| s.depth(at) < -1e-4);
        if broken {
            let mut t = 1.0f32;
            for &(q, end, _, _) in touching {
                let d = from - q;
                if d.length() < 2.0 * RADIUS {
                    if (from + travel - end).length() < (from - end).length() {
                        t = 0.0;
                    }
                } else if let Some(u) = first_touch(d, travel - (end - q), 2.0 * RADIUS) {
                    t = t.min(u);
                }
            }
            for &(_, s) in &surfaces {
                let (a, b) = (s.depth(from), s.depth(from + travel));
                if b < 0.0 {
                    t = t.min(if a > 0.0 { a / (a - b) } else { 0.0 });
                }
            }
            let stop = from + travel * t;
            for into in &mut into_packets {
                *into = *into * (1.0 / into.length().max(1e-9)) * (at - stop).length().min(into.length());
            }
            at = stop;
        }
        // Never past a surface, whatever else holds it.
        for _ in 0..3 {
            for j in self.nearest(at) {
                if let Some(s) = self.cells[j].boundary
                    && s.depth(at) < 0.0
                {
                    let depth = s.depth(at);
                    at = at - s.normal * depth;
                    match surfaces.iter().position(|&(i, _)| i == j) {
                        Some(k) => into_surfaces[k] = into_surfaces[k] + s.normal * depth,
                        None => {
                            surfaces.push((j, s));
                            into_surfaces.push(s.normal * depth);
                        }
                    }
                }
            }
        }
        (at, into_packets, surfaces, into_surfaces)
    }

    /// Step a packet, as the cell caching it does (see [`Grid::pass`] for the transfers it takes up
    /// from other packets).
    pub fn step_packet(&self, p: &Packet) -> Packet {
        self.step(p).packet
    }

    /// Step a packet, as the cell caching it does: read the feedback for it (keyed by its position
    /// and phase) from its intention's 3 nearest cells, and take up gravity's grant and the collision
    /// impulse into the momentum it holds. A content packet (see [`Grid::intends`]) stays put. Any
    /// other moves by all it holds (at most max speed), as far as its hard constraints allow: each
    /// packet it would touch along the way blocks it at the earliest point their paths meet (from
    /// where they are to where that one is expected to be), a half-plane through that point across
    /// the line between them there (it slides along it); a packet it already touches it can't move
    /// deeper into; and it never passes a surface. Moving burns [`BURN`] of the momentum it intended
    /// with, moved or held back, the same share whatever its mass. Off a surface (or slate) the
    /// packet's whole momentum into it comes back reflected, less the burn (it keeps [`keep`]);
    /// between packets, momentum passes through the collision impulses.
    fn step(&self, p: &Packet) -> Stepped {
        let zero = Pos::new(0.0, 0.0);
        if is_static(p.mass) {
            // Slate: nothing moves it, and it takes nothing up.
            let packet = Packet { phase: p.phase + 1, velocity: zero, intention: p.position, ..*p };
            return Stepped {
                packet,
                cancelled: 0.0,
                granted: zero,
                burned: zero,
                taken: Vec::new(),
                mediated: zero,
                handed: Vec::new(),
            };
        }
        let mut held = p.velocity;
        let mut pulled = 0.0;
        let mut impulse = zero;
        let mut spent = 0.0;
        let mut surfaces = Vec::new();
        let mut touching: Vec<(Pos, Pos, f32, Pos)> = Vec::new();
        for i in self.nearest(p.intention) {
            // Feedback depends only on the packet's state, so packets in the same state get the
            // same feedback from a cell: take that cell's feedback for this state once.
            if let Some(f) = self.cells[i].feedback.iter().find(|f| f.position == p.position && f.phase == p.phase) {
                held = held + f.pull;
                pulled += f.pull.length();
                impulse = impulse + f.impulse * f.weight;
                spent += f.spent * f.weight;
                if let Some(s) = f.constraint {
                    surfaces.push((i, s));
                }
                for q in &f.touching {
                    if !touching.iter().any(|t| t.0 == q.0) {
                        touching.push(*q);
                    }
                }
            }
        }
        let mass = p.mass.max(MASS_FLOOR);
        let granted = (held - p.velocity) * mass;
        // What gravity's grant cancelled of what the packet held (or the other way round).
        let cancelled = (p.velocity.length() + pulled - held.length()).max(0.0) * mass;
        let held = held + impulse;
        if self.content(p) {
            // Content: it stays put, holding what came to it; nothing moved, so nothing burns.
            let packet = Packet {
                phase: p.phase + 1,
                energy: p.energy + spent,
                ..Packet::new(p.mass, p.position, held, p.colour)
            };
            return Stepped {
                packet,
                cancelled,
                granted,
                burned: zero,
                taken: Vec::new(),
                mediated: impulse * mass,
                handed: Vec::new(),
            };
        }
        let travel = travel(held);
        let (at, into_packets, surfaces, into_surfaces) = self.settle(p.position, travel, &touching, surfaces);
        // Drag: moving burns the same share of what it intended with, whatever its mass, moved or
        // held back by a constraint.
        let drag = travel * self.physics.moving();
        let mut velocity = held - drag;
        let burned = drag * mass;
        let mut energy = drag.length() * mass;
        let mut taken = Vec::new();
        let keep_p = self.physics.surface_restitution(mass);
        let redirect = self.physics.redirect_surfaces;
        // A halt off a surface (or slate) refuses all the packet holds into it: the whole of its
        // momentum along the surface's normal, which comes back reflected (less the burn). Each
        // surface met reflects what the last left, so a corner of two turns the packet twice and
        // takes nothing more than the two bounces.
        let mut bounce = |velocity: &mut Pos, into: Pos| -> Option<Pos> {
            let len = into.length();
            if len < 1e-9 {
                return None;
            }
            let n = into * (1.0 / len);
            let c = velocity.dot(n);
            if c <= 0.0 {
                return None;
            }
            let refused = n * c;
            let mut back = refused * -keep_p;
            if redirect {
                // Redirected: the reflection swings off the normal, toward less momentum around.
                let seed = crate::lattice::splitmix(
                    (p.position.x.to_bits() as u64) << 32
                        ^ p.position.y.to_bits() as u64
                        ^ (p.phase as u64) << 17
                        ^ 0x5eed,
                );
                let load = |u: Pos| -> f32 {
                    touching
                        .iter()
                        .filter(|t| !is_static(t.2))
                        .map(|t| {
                            let d = t.0 - p.position;
                            let len = d.length();
                            if len < 1e-6 { 0.0 } else { t.2 * t.3.length() * (d.dot(u) / len).max(0.0) }
                        })
                        .sum()
                };
                back = redirected(&self.physics, n * -1.0, c, seed, load) * (keep_p * c);
            }
            *velocity = *velocity - refused + back;
            energy += c * (1.0 - keep_p) * mass;
            Some((refused - back) * mass)
        };
        for (k, &(i, _)) in surfaces.iter().enumerate() {
            if let Some(t) = bounce(&mut velocity, into_surfaces[k]) {
                taken.push((i, t));
            }
        }
        let mut handed = Vec::new();
        for (k, &(q, _, mq, vq)) in touching.iter().enumerate() {
            if is_static(mq) {
                // Into slate: as off a surface, all of it comes back (less the burn), and the
                // slate's cell takes the change.
                if let Some(t) = bounce(&mut velocity, into_packets[k]) {
                    taken.push((self.nearest(q)[0], t));
                }
            } else {
                // Into a packet: a collision the cells' rounds didn't come to, made once the pair
                // has stepped (see [`Grid::pass`]).
                let len = into_packets[k].length();
                if len < 1e-9 {
                    continue;
                }
                let _ = vq;
                handed.push((q, into_packets[k] * (1.0 / len)));
            }
        }
        let packet = Packet {
            phase: p.phase + 1,
            energy: p.energy + energy + spent,
            ..Packet::new(p.mass, at, velocity, p.colour)
        };
        Stepped { packet, cancelled, granted, burned, taken, mediated: impulse * mass, handed }
    }

    /// One phase of the update cycle, for every cell: give feedback, step packets (each takes up
    /// what other packets transferred to it: any cell can work out every packet's step from what's
    /// published, so the cell caching a packet knows what its neighbours hand it), then cache; and
    /// mutate fields (the distance field, from `source`). The packets every cell stepped, in the
    /// order cached.
    pub fn pass(&mut self, source: usize) -> Vec<Packet> {
        self.give_feedback();
        let before = self.momentum();
        let zero = Pos::new(0.0, 0.0);
        // This phase's books, summed here first (small numbers keep their precision), then added.
        let (mut granted, mut burned, mut surfaces, mut destroyed) = (zero, zero, zero, zero);
        let mut mediated = zero;
        let mut cancelled = 0.0;
        let mut steps = Vec::new();
        for c in &self.cells {
            for p in &c.cached {
                steps.push((*p, self.step(p)));
            }
        }
        let mut stepped = Vec::with_capacity(steps.len());
        let mut taken = vec![0.0; self.cells.len()];
        let mut flows = Vec::new();
        for (p, s) in &steps {
            let q = s.packet;
            if s.mediated != zero {
                flows.push(Flow { at: p.position, momentum: s.mediated, kind: FlowKind::Collision });
            }
            if s.burned != zero {
                flows.push(Flow { at: q.position, momentum: s.burned, kind: FlowKind::Burn });
            }
            for &(_, t) in &s.taken {
                flows.push(Flow { at: q.position, momentum: t, kind: FlowKind::Surface });
            }
            mediated = mediated + s.mediated;
            cancelled += s.cancelled;
            granted = granted + s.granted;
            burned = burned + s.burned;
            for &(i, t) in &s.taken {
                taken[i] += t.length();
                surfaces = surfaces + t;
            }
            stepped.push(q);
        }
        // The collisions the cells' rounds didn't come to: each pair where one held the other back
        // and they still close along the line it pressed in makes one whole exchange (split by
        // mass, restitution the pair's average keep), taken up next phase. Any cell can work out
        // every packet's step from what's published, so the cell caching a packet knows these.
        let mut at: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
        for (k, (p, _)) in steps.iter().enumerate() {
            at.entry((p.position.x.to_bits(), p.position.y.to_bits())).or_insert(k);
        }
        let mut pairs: Vec<(usize, usize, Pos)> = Vec::new();
        for (a, (_, s)) in steps.iter().enumerate() {
            for &(to, n) in &s.handed {
                let Some(&b) = at.get(&(to.x.to_bits(), to.y.to_bits())) else { continue };
                if b == a || pairs.iter().any(|&(x, y, _)| (x, y) == (a.min(b), a.max(b))) {
                    continue;
                }
                pairs.push(if a < b { (a, b, n) } else { (b, a, n * -1.0) });
            }
        }
        for (a, b, n) in pairs {
            let (pa, pb) = (stepped[a], stepped[b]);
            if is_static(pa.mass) || is_static(pb.mass) {
                continue;
            }
            let mut n = n;
            if self.physics.redirect_exchanges {
                let c0 = (pa.velocity - pb.velocity).dot(n).max(0.0);
                let near: Vec<Packet> = stepped
                    .iter()
                    .filter(|r| {
                        !is_static(r.mass)
                            && !same(r, &pa)
                            && !same(r, &pb)
                            && ((r.position - pa.position).length() < 2.0 * RADIUS + 0.5
                                || (r.position - pb.position).length() < 2.0 * RADIUS + 0.5)
                    })
                    .copied()
                    .collect();
                let ahead = |from: &Packet, way: Pos| -> f32 {
                    near.iter()
                        .map(|r| {
                            let d = r.position - from.position;
                            let len = d.length();
                            if !(1e-6..=2.0 * RADIUS + 0.5).contains(&len) {
                                return 0.0;
                            }
                            r.mass * r.velocity.length() * (d.dot(way) / len).max(0.0)
                        })
                        .sum()
                };
                let load = |u: Pos| ahead(&pb, u) + ahead(&pa, u * -1.0);
                n = redirected(&self.physics, n, c0, pair_hash(&pa, &pb), load);
            }
            let c = (pa.velocity - pb.velocity).dot(n);
            if c <= 0.0 {
                continue;
            }
            let (ma, mb) = (pa.mass.max(MASS_FLOOR), pb.mass.max(MASS_FLOOR));
            let e = self.physics.restitution(ma, mb);
            let mu = ma * mb / (ma + mb);
            stepped[a].velocity = pa.velocity - n * ((1.0 + e) * mu * c / ma);
            stepped[b].velocity = pb.velocity + n * ((1.0 + e) * mu * c / mb);
            let given = n * ((1.0 + e) * mu * c);
            flows.push(Flow { at: pa.position, momentum: given * -1.0, kind: FlowKind::Exchange });
            flows.push(Flow { at: pb.position, momentum: given, kind: FlowKind::Exchange });
            stepped[a].energy += 0.25 * (1.0 - e) * mu * c;
            stepped[b].energy += 0.25 * (1.0 - e) * mu * c;
        }
        for q in &mut stepped {
            q.intention = q.position + self.intends(q);
        }
        for (c, t) in self.cells.iter_mut().zip(taken) {
            c.phase += 1;
            c.absorbed += t;
        }
        self.flows = flows;
        self.mutate_distance(source);
        let dropped = self.cache(&stepped);
        self.destroyed += dropped.len();
        for p in &dropped {
            if !is_static(p.mass) {
                destroyed = destroyed + p.velocity * p.mass;
            }
        }
        let l = &mut self.ledger;
        l.granted = l.granted + granted;
        l.burned = l.burned + burned;
        l.surfaces = l.surfaces + surfaces;
        l.destroyed = l.destroyed + destroyed;
        l.mediated = l.mediated + mediated;
        l.cancelled += cancelled;
        l.cancelled_last = cancelled;
        let after = self.momentum();
        self.ledger.drift = self.ledger.drift + (granted + mediated - burned - surfaces - destroyed) - (after - before);
        self.give_feedback();
        stepped
    }
}

/// One packet's step: the packet after it, the momentum gravity granted, moving and
/// halts burned, what each surface took (by cell), and what the cells' foreseen collisions handed
/// it.
struct Stepped {
    packet: Packet,
    /// Momentum cancelled as it took up gravity's grant.
    cancelled: f32,
    granted: Pos,
    burned: Pos,
    taken: Vec<(usize, Pos)>,
    /// The momentum the cells' collision impulses handed it.
    mediated: Pos,
    /// The packets that held it back (by where each is), with the direction it pressed into each.
    handed: Vec<(Pos, Pos)>,
}

/// A hash of a pair of packets this phase, the same seen from either end.
fn pair_hash(a: &Packet, b: &Packet) -> u64 {
    let key = |p: Pos| (p.x.to_bits(), p.y.to_bits());
    let (lo, hi) = if key(a.position) < key(b.position) { (a.position, b.position) } else { (b.position, a.position) };
    crate::lattice::splitmix(
        (lo.x.to_bits() as u64) << 32
            ^ lo.y.to_bits() as u64
            ^ (hi.x.to_bits() as u64) << 16
            ^ (hi.y.to_bits() as u64) << 48
            ^ a.phase as u64,
    )
}

/// `v` turned by `angle` radians (counterclockwise in x right, y down screen terms: toward +y from +x).
/// Redirect: the direction `way` (a unit vector) a push of strength `c` goes, swung as the foreseen
/// collisions swing theirs: by scatter (within the cone, more for stronger pushes, to the side the
/// `seed` picks), or for disperse's share of seeds wholly by curl, to the side where `load` finds
/// less momentum ahead (by sensitivity) or the seed's side.
fn redirected(physics: &Physics, way: Pos, c: f32, seed: u64, load: impl Fn(Pos) -> f32) -> Pos {
    let unit16 = |shift: u32| ((seed >> shift) & 0xffff) as f32 / 65536.0;
    if unit16(4) < physics.disperse.clamp(0.0, 1.0) {
        let curl = physics.curl.clamp(0.0, CURL_MOST);
        let random = if (seed >> 40) & 1 == 0 { 1.0 } else { -1.0 };
        let sign = if unit16(20) < physics.sensitivity.clamp(0.0, 1.0) {
            if load(rotate(way, curl)) <= load(rotate(way, -curl)) { 1.0 } else { -1.0 }
        } else {
            random
        };
        return rotate(way, sign * curl);
    }
    let side = unit16(48) * 2.0 - 1.0;
    let angle = physics.scatter.clamp(0.0, CURL_MOST) * c / (c + physics.scatter_at.max(1e-6)) * side;
    rotate(way, angle)
}

fn rotate(v: Pos, angle: f32) -> Pos {
    let (sin, cos) = angle.sin_cos();
    Pos::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

/// Whether two packets are in the same state (packets carry no identity: this is how a packet
/// knows another for itself).
fn same(p: &Packet, q: &Packet) -> bool {
    p.position == q.position && p.velocity == q.velocity && p.phase == q.phase
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        Grid::new(Physics::new(8, 7))
    }

    #[test]
    fn evaluate_weights_sum_to_one_at_the_nearest_three() {
        let g = grid();
        for k in 0..200 {
            let p = Pos::new(-0.4 + (k % 20) as f32 * 0.42, -0.3 + (k / 20) as f32 * 0.6);
            let (n, w) = g.weights(p);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{p:?} {w:?}");
            // The nearest cell weighs most.
            assert!(w[0] >= w[1] && w[0] >= w[2], "{p:?} {n:?} {w:?}");
        }
        // At a cell's centre, that cell's field alone.
        let c = g.cells[g.at(3, 3).unwrap()].position;
        assert!((g.weights(c).1[0] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn evaluate_distance_field_counts_cells_from_the_source() {
        let mut g = grid();
        let source = g.at(3, 3).unwrap();
        while g.mutate_distance(source) {}
        assert_eq!(g.cells[source].fields[DISTANCE], 0.0);
        for j in g.neighbours(source) {
            assert_eq!(g.cells[j].fields[DISTANCE], 1.0);
        }
        // Down the slope of the distance field is toward the source.
        let p = Pos::new(6.2, 4.4);
        let (_, slope) = g.sample(DISTANCE, p);
        assert!(slope.length() > 0.0);
        let toward = g.cells[source].position - p;
        assert!(slope.dot(toward) < 0.0);
    }

    #[test]
    fn evaluate_triangles_tile_the_lattice() {
        let g = grid();
        // Between each pair of rows, 8 cells and 8 cells zigzag into 2 * 8 - 2 triangles.
        assert_eq!(g.triangles().len(), 6 * (2 * 8 - 2));
    }

    #[test]
    fn conservation_cache_keeps_every_packet_once() {
        let mut g = grid();
        let packets: Vec<Packet> = (0..40)
            .map(|k| Packet::new(SAND, Pos::new((k % 8) as f32 * 0.9, (k / 8) as f32 * 1.1), Pos::new(0.0, 0.0), 0))
            .collect();
        assert!(g.cache(&packets).is_empty());
        assert_eq!(g.packets().len(), packets.len());
        for c in &g.cells {
            for p in &c.cached {
                assert_eq!(g.region(p.position), g.cells.iter().position(|x| x == c).unwrap());
            }
        }
    }

    #[test]
    fn resolve_gravity_changes_air_and_sand_velocity_alike() {
        let mut g = grid();
        // Gravity alone: contentment off, so sand isn't content to let its first small move go.
        g.physics.still = 0.0;
        let air = Packet::new(AIR, Pos::new(2.2, 1.1), Pos::new(0.0, 0.0), 0);
        let sand = Packet::new(SAND, Pos::new(4.6, 3.3), Pos::new(0.0, 0.0), 0);
        g.cache(&[air, sand]);
        let stepped = g.pass(0);
        assert_eq!(stepped.len(), 2);
        assert_eq!(g.packets().len(), 2);
        for p in stepped {
            // Gravity grants both the same; each moves by it, and moving burns the same share of it.
            let g0 = g.physics.gravity;
            assert!(
                (p.velocity.y - (1.0 - BURN / (1.0 + BURN)) * g0).abs() < 1e-5 && p.velocity.x.abs() < 1e-5,
                "{p:?}"
            );
            assert_eq!(p.phase, 1);
        }
    }

    #[test]
    fn resolve_an_impulse_moves_air_four_times_as_much_as_sand() {
        let kick = Pos::new(0.4, 0.0);
        let air = Packet::new(AIR, Pos::new(1.0, 1.0), Pos::new(0.0, 0.0), 0).launched(kick);
        let sand = Packet::new(SAND, Pos::new(1.0, 2.0), Pos::new(0.0, 0.0), 0).launched(kick);
        assert!((air.velocity.x - 4.0 * sand.velocity.x).abs() < 1e-6);
    }

    #[test]
    fn conservation_feedback_shares_sum_to_gravity() {
        let mut g = grid();
        let p = Packet::new(SAND, Pos::new(3.3, 2.1), Pos::new(0.2, 0.1), 0);
        g.cache(&[p]);
        g.give_feedback();
        let total = g.cells.iter().flat_map(|c| &c.feedback).fold(Pos::new(0.0, 0.0), |s, f| s + f.pull);
        let expected = g.physics.gravity;
        assert!(total.x.abs() < 1e-5 && (total.y - expected).abs() < 1e-5, "{total:?}");
        assert_eq!(g.cells.iter().filter(|c| !c.feedback.is_empty()).count(), 3);
    }

    #[test]
    fn conservation_a_fast_packet_hears_from_all_three_nearest_cells() {
        // At max speed a packet's intention can lie two rings from the cell caching it; every one of
        // the intention's nearest cells must still read it and give its share.
        let mut ps = Vec::new();
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            ps.push(Packet::new(SAND, Pos::new(3.4, 2.9), Pos::new(a.cos(), a.sin()) * 0.99, 0));
        }
        for p in ps {
            let mut one = grid();
            one.cache(&[p]);
            one.give_feedback();
            let p = one.packets()[0];
            let heard: f32 = one
                .nearest(p.intention)
                .iter()
                .flat_map(|&i| &one.cells[i].feedback)
                .filter(|f| f.position == p.position && f.phase == p.phase)
                .map(|f| f.weight)
                .sum();
            assert!((heard - 1.0).abs() < 1e-4, "{p:?} heard {heard}");
        }
    }

    #[test]
    fn resolve_packets_in_the_same_state_move_as_one_would() {
        // Packets carry no identity: two in exactly the same state must each move as a lone packet
        // in that state, not take the feedback twice.
        let p = Packet::new(SAND, Pos::new(3.3, 4.6), Pos::new(0.0, 0.7), 0);
        let (mut one, mut two) = (grid(), grid());
        one.cache(&[p]);
        two.cache(&[p, p]);
        for _ in 0..40 {
            one.pass(0);
            two.pass(0);
        }
        let (a, b) = (one.packets()[0], two.packets());
        assert_eq!(b.len(), 2);
        for q in b {
            assert_eq!((q.position, q.velocity), (a.position, a.velocity));
        }
    }
}
