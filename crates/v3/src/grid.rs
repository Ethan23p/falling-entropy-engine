//! The grid and sub-cell model (Shared Mental Model › Plans › Grid and sub-cell particles), as
//! data: cells on a lattice hold all the state, and packets, loose packages of data, keep
//! sub-cell positions. Each entity's properties are its fields here, under the plan's names.
//!
//! The lattice is seen two ways: as hexagons, each cell's region, for ownership (which cell caches
//! a packet), and as triangles between cell centres for feedback (which 3 cells weigh in). A
//! packet's 3 nearest cells are the corners of the triangle holding it.

use crate::Pos;
use crate::lattice::{around, nearest3, spot};
use crate::physics::ROW;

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

/// Turning: what swinging a packet's heading costs, in momentum per unit of its mass, for each unit
/// of mass and each unit the heading swings (the length of the change in direction: up to 2, for
/// a full reversal). Heavy matter pays more to turn, so in a pile the back-and-forth burns down;
/// light matter turns cheaply and stays restless.
pub const TURN: f32 = 0.05;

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

/// Contentment: a packet whose move this phase would be shorter than `STILL × mass²` stays put,
/// holding its momentum, so heavier matter needs a bigger push to get moving (pushes add up until
/// it breaks loose) and the constant small nudges of a pile don't wear it flat. Sand (mass 2) needs
/// a move of 0.16 cell spacings, water 0.04, air 0.01: water stays restless, sand piles.
pub const STILL: f32 = 0.04;

/// The most push contentment asks of any packet, however heavy, in cell spacings.
pub const STILL_MOST: f32 = 0.25;

/// The share of deflected or propagated momentum a packet of this mass keeps.
pub fn keep(mass: f32) -> f32 {
    (1.0 - BURN * mass).max(0.0)
}
/// Max speed: a packet moves at most one cell spacing per phase.
pub const MAX_SPEED: f32 = 1.0;

/// A loose package of data, with a location independent of any cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Air is 0.5, water 1, sand 2. Mass 0 is reserved for the fastest things in the universe.
    pub mass: f32,
    pub position: Pos,
    /// Magnitude and direction: the momentum the packet holds, per unit of its mass, in cell
    /// spacings per phase (what it can spend on moving).
    pub velocity: Pos,
    /// Where the packet intends to be next phase.
    pub intention: Pos,
    /// The direction the packet last spent its momentum in (unit length; zero before it ever
    /// held any): the joystick. Turning it costs momentum ([`TURN`]).
    pub heading: Pos,
    /// Free energy the packet holds: the momentum it has burned so far (turning, moving, deflecting
    /// and propagating).
    pub energy: f32,
    pub colour: u32,
    pub phase: u32,
}

impl Packet {
    /// A packet at `position` holding `velocity`, intending to go where spending it takes it.
    pub fn new(mass: f32, position: Pos, velocity: Pos, colour: u32) -> Packet {
        let heading = unit(velocity);
        Packet {
            mass,
            position,
            velocity,
            intention: position + spend(velocity),
            heading,
            energy: 0.0,
            colour,
            phase: 0,
        }
    }

    /// The packet after an impulse: by Momentum, its velocity changes by the impulse over its mass.
    pub fn launched(&self, impulse: Pos) -> Packet {
        let v = self.velocity + impulse * (1.0 / self.mass.max(MASS_FLOOR));
        Packet {
            phase: self.phase,
            heading: self.heading,
            energy: self.energy,
            ..Packet::new(self.mass, self.position, v, self.colour)
        }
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
    /// where it's foreseen to end, its mass and velocity. The packet keeps out of each; momentum
    /// passes between them through `push`.
    pub touching: Vec<(Pos, Pos, f32, Pos)>,
    /// The impulse (per unit mass) this cell foresees for the packet from every collision it can
    /// see this phase, worked out together; the packet takes it by this cell's weight.
    pub push: Pos,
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
    /// The momentum the cell's surface has taken, over all phases (how much it has deflected).
    pub taken: f32,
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
    /// The rates of the losses, as shipped [`BURN`], [`TURN`], and the scatter cone
    /// [`SCATTER`]; a scene may set them to 0 (billiard balls in space).
    pub burn: f32,
    pub turn: f32,
    pub scatter: f32,
    /// Disperse: the share of each exchange swung off the line, how far (`CURL`, radians), and how
    /// surely toward the side with less momentum (`SENSITIVITY`).
    pub disperse: f32,
    pub curl: f32,
    pub sensitivity: f32,
    /// How far a packet must be pushed in a phase to get moving, per mass squared ([`STILL`]).
    pub still: f32,
}

impl Physics {
    /// The share of deflected or propagated momentum a packet of this mass keeps.
    pub fn keep(&self, mass: f32) -> f32 {
        1.0 / (1.0 + self.burn * mass)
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

    /// How far a packet of this mass must be pushed in a phase to get moving: `still × mass²`, up to
    /// `STILL_MOST` so the heaviest can still be moved.
    pub fn still_at(&self, mass: f32) -> f32 {
        (self.still * mass * mass).min(STILL_MOST)
    }

    /// A `columns` by `rows` lattice, its outer boundary half a spacing outside the outer cells.
    pub fn new(columns: u32, rows: u32) -> Physics {
        let max = Pos::new(columns as f32 - 0.5 + 0.5, (rows - 1) as f32 * ROW + 0.5);
        Physics {
            columns,
            rows,
            density: 1.0,
            capacity: crate::packet::CAPACITY,
            boundary: (Pos::new(-0.5, -0.5), max),
            gravity: 0.12,
            burn: BURN,
            turn: TURN,
            scatter: SCATTER,
            disperse: DISPERSE,
            curl: CURL,
            sensitivity: SENSITIVITY,
            still: STILL,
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
    /// Spent turning packets' headings (it became their free energy).
    pub turned: Pos,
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
            turned: zero,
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

/// Turn a packet holding `held` (per unit mass) with heading `heading`: swinging the heading to
/// `held`'s direction costs [`TURN`] × mass × the swing, paid from what it holds. With too little
/// to pay for the whole swing, all of it goes into swinging as far as it pays for. The momentum it
/// holds after, its new heading, and what the turn cost (per unit mass).
pub fn turn(held: Pos, heading: Pos, mass: f32) -> (Pos, Pos, f32) {
    turn_at(TURN, held, heading, mass)
}

/// [`turn`] at a given rate.
pub fn turn_at(rate: f32, held: Pos, heading: Pos, mass: f32) -> (Pos, Pos, f32) {
    let speed = held.length();
    let to = unit(held);
    if speed < 1e-9 {
        return (Pos::new(0.0, 0.0), heading, 0.0);
    }
    if heading.length() < 1e-9 {
        return (held, to, 0.0);
    }
    let cost = rate * mass * (to - heading).length();
    if speed >= cost {
        (to * (speed - cost), to, cost)
    } else {
        let part = heading + (to - heading) * (speed / cost);
        let h = if part.length() > 1e-9 { unit(part) } else { heading };
        (Pos::new(0.0, 0.0), h, speed)
    }
}

/// Where momentum `v` (per unit mass) moves a packet this phase: all of it, at most max speed (what
/// it holds past that stays held).
pub fn spend(v: Pos) -> Pos {
    let d = v;
    let len = d.length();
    if len > MAX_SPEED { d * (MAX_SPEED / len) } else { d }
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
                    taken: 0.0,
                });
            }
        }
        let mut grid = Grid { physics, cells, destroyed: 0, stamped: 0, ledger: Ledger::default() };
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

    /// The free energy every packet holds (what turning has cost them).
    pub fn energy(&self) -> f32 {
        self.packets().iter().map(|p| p.energy).sum()
    }

    /// The momentum all cells' surfaces have taken.
    pub fn taken(&self) -> f32 {
        self.cells.iter().map(|c| c.taken).sum()
    }

    /// Book the packets cached now as brought in from outside (a scene's start).
    pub fn book_start(&mut self) {
        self.ledger.added = self.ledger.added + self.momentum();
    }

    /// The books' balance: what they say the packets should hold, less what they hold (drift is
    /// kept phase by phase; this is the long way round, for a look).
    pub fn balance(&self) -> Pos {
        let l = self.ledger;
        l.granted + l.added - l.burned - l.surfaces - l.turned - l.destroyed - self.momentum()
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

    /// Where packet `q` is foreseen to end this phase, as any cell can work it out from what's
    /// published: where spending its momentum (with gravity's grant) takes it, held by where the
    /// packets around it are now (it can't end closer into one than it is, nor closer than
    /// touching) and kept inside the surfaces of its intention's nearest cells.
    fn foreseen(&self, q: &Packet, near: &[Packet]) -> Pos {
        if is_static(q.mass) {
            return q.position;
        }
        let mut end = q.position + spend(q.velocity + Pos::new(0.0, self.physics.gravity));
        for r in near.iter().filter(|r| !same(q, r)) {
            let apart = q.position - r.position;
            let now = apart.length();
            if !(1e-6..=2.0 * RADIUS + 2.0 * MAX_SPEED).contains(&now) {
                continue;
            }
            let n = apart * (1.0 / now);
            let depth = (end - r.position).dot(n) - now.min(2.0 * RADIUS);
            if depth < 0.0 {
                end = end - n * depth;
            }
        }
        for j in self.nearest(q.intention) {
            if let Some(s) = self.cells[j].boundary {
                let depth = s.depth(end);
                if depth < 0.0 {
                    end = end - s.normal * depth;
                }
            }
        }
        if (end - q.position).length() < self.physics.still_at(q.mass.max(MASS_FLOOR)) {
            return q.position;
        }
        end
    }

    /// Whether packet `a` meets packet `b` this phase: their rays from where they are come within
    /// touching while they close on each other. The line `a` is pushed back along (from `a` toward
    /// `b`, swung within the scatter cone by a hash of the pair, the same seen from either end) and
    /// how fast they close along it.
    fn meeting(&self, a: &Packet, b: &Packet) -> Option<(Pos, f32)> {
        if is_static(b.mass) || !could_meet(a, b) {
            return None;
        }
        let d0 = b.position - a.position;
        let dv = spend(b.velocity) - spend(a.velocity);
        let dd = dv.dot(dv);
        let t = if dd > 1e-12 { (-d0.dot(dv) / dd).clamp(0.0, 1.0) } else { 0.0 };
        if (d0 + dv * t).length() > 2.0 * RADIUS {
            return None;
        }
        let key = |p: Pos| (p.x.to_bits(), p.y.to_bits());
        let (lo, hi) =
            if key(a.position) < key(b.position) { (a.position, b.position) } else { (b.position, a.position) };
        let h = pair_hash(a, b);
        let side = (h & 0xffff) as f32 / 32768.0 - 1.0;
        let line = unit(hi - lo);
        let closing = (a.velocity - b.velocity).dot(unit(d0));
        let angle = self.physics.scatter * closing.max(0.0) / (closing.max(0.0) + SCATTER_AT) * side;
        let (sin, cos) = angle.sin_cos();
        let line = Pos::new(line.x * cos - line.y * sin, line.x * sin + line.y * cos);
        let line = if key(a.position) < key(b.position) { line } else { line * -1.0 };
        let c = (a.velocity - b.velocity).dot(line);
        (c > 1e-7).then_some((line, c))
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

    /// Give feedback: each cell reads the packets cached within three rings of itself (a packet
    /// moves at most one cell spacing a phase, so that holds every packet that can intend into it,
    /// and every packet those can touch), and for each packet intending into its fields (the cell
    /// is among the intention's 3 nearest) publishes:
    /// - its share of gravity's grant: down the cell's gravity field, by the cell's weight at the
    ///   intention (its radial field there), so the three shares sum to gravity whatever the
    ///   packet's mass;
    /// - at a boundary, the cell's hard surface;
    /// - the packets it could touch, with where each is foreseen to end: hard constraints too.
    pub fn give_feedback(&mut self) {
        // Each packet's foreseen end, as any cell can work it out from the packets cached within
        // three rings of the packet's own cell (published state; worked out once here).
        let ends: Vec<Vec<Pos>> = (0..self.cells.len())
            .map(|j| {
                if self.cells[j].cached.is_empty() {
                    return Vec::new();
                }
                let near = self.cached_within(j, 3);
                self.cells[j].cached.iter().map(|q| self.foreseen(q, &near)).collect()
            })
            .collect();
        let mut all = Vec::with_capacity(self.cells.len());
        for i in 0..self.cells.len() {
            let mut out = Vec::new();
            let around = self.within(i, 3);
            let near: Vec<(Packet, Pos)> = around
                .iter()
                .flat_map(|&j| self.cells[j].cached.iter().copied().zip(ends[j].iter().copied()))
                .collect();
            // The collisions this cell foresees for each packet it gives feedback to, from that
            // packet's meetings and its partner's (all within five rings of this cell, so the three
            // cells weighing in on a packet each see the same meetings and foresee the same).
            let around5 = if near.iter().any(|(p, _)| self.nearest(p.intention).contains(&i)) {
                self.cached_within(i, 5)
            } else {
                Vec::new()
            };
            let foreseen: Vec<(Pos, f32)> = near
                .iter()
                .map(|(p, _)| {
                    if is_static(p.mass) || !self.nearest(p.intention).contains(&i) {
                        return (Pos::new(0.0, 0.0), 0.0);
                    }
                    // Of everything it meets this phase, a packet takes up its strongest meeting
                    // (fastest closing; ties to the lower position), and the exchange goes ahead
                    // when that packet's strongest is this one too: one whole billiard exchange
                    // per packet per phase, as a cellular automaton pairs its cells each tick.
                    let strongest = |a: &Packet| -> Option<(Packet, Pos, f32)> {
                        around5
                            .iter()
                            .filter(|r| !same(a, r))
                            .filter_map(|r| self.meeting(a, r).map(|(line, c)| (*r, line, c)))
                            .max_by(|x, y| {
                                x.2.total_cmp(&y.2).then_with(|| {
                                    let k = |p: Pos| (p.x.to_bits(), p.y.to_bits());
                                    k(y.0.position).cmp(&k(x.0.position))
                                })
                            })
                    };
                    let (mut push, mut spent) = (Pos::new(0.0, 0.0), 0.0);
                    if let Some((q, line, c)) = strongest(p)
                        && strongest(&q).is_some_and(|(r, _, _)| same(&r, p))
                    {
                        let (ma, mb) = (p.mass.max(MASS_FLOOR), q.mass.max(MASS_FLOOR));
                        let e = (self.physics.keep(ma) + self.physics.keep(mb)) * 0.5;
                        // One whole exchange along `line`, closing at `c` along it.
                        let exchange = |line: Pos, c: f32| {
                            (line * (-(1.0 + e) * mb / (ma + mb) * c), 0.5 * (1.0 - e) * ma * mb / (ma + mb) * c)
                        };
                        (push, spent) = exchange(line, c);
                        // Disperse: that share of exchanges (by the pair's hash) goes wholly along
                        // the swung line instead, still one whole exchange (a blend of the two
                        // would lose motion at every meeting).
                        let d = self.physics.disperse.clamp(0.0, 1.0);
                        let coin = ((pair_hash(p, &q) >> 4) & 0xffff) as f32 / 65536.0;
                        if coin < d {
                            let swung = self.dispersed(p, &q, line, &around5);
                            let cs = (p.velocity - q.velocity).dot(swung);
                            if cs > 0.0 {
                                (push, spent) = exchange(swung, cs);
                            }
                        }
                    }
                    (push, spent)
                })
                .collect();
            for (at, (p, _)) in near.iter().enumerate() {
                let (n, w) = self.weights(p.intention);
                let Some(k) = n.iter().position(|&c| c == i) else { continue };
                let pull = self.cells[i].gravity.slope * -w[k];
                let touching = near
                    .iter()
                    .filter(|(q, _)| {
                        !same(p, q) && (q.position - p.position).length() <= 2.0 * RADIUS + 2.0 * MAX_SPEED
                    })
                    .map(|(q, end)| (q.position, *end, q.mass, q.velocity))
                    .collect();
                out.push(Feedback {
                    position: p.position,
                    phase: p.phase,
                    weight: w[k],
                    pull,
                    constraint: self.cells[i].boundary,
                    touching,
                    push: foreseen[at].0,
                    spent: foreseen[at].1,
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

    /// Every packet cached within `rings` rings of cell `i`.
    fn cached_within(&self, i: usize, rings: i64) -> Vec<Packet> {
        self.within(i, rings).iter().flat_map(|&j| self.cells[j].cached.iter().copied()).collect()
    }

    /// Step a packet, as the cell caching it does (see [`Grid::pass`] for the transfers it takes up
    /// from other packets).
    pub fn step_packet(&self, p: &Packet) -> Packet {
        self.step(p).packet
    }

    /// Step a packet, as the cell caching it does: read the feedback for it (keyed by its position
    /// and phase) from its intention's 3 nearest cells, and take gravity's grant into the momentum
    /// it holds; swinging its heading to where that points costs momentum ([`turn`]). It intends to
    /// move by all it holds (at most max speed), and moves as far as its hard constraints allow
    /// (never closer into a packet than it is, nor closer than touching where that one is foreseen
    /// to end; never past a surface); moving burns [`BURN`] × mass of the momentum that moved it. A halt
    /// refuses, along the constraint's normal only (movement along it goes ahead), all the packet
    /// holds past what moved: off a surface it comes back deflected, pointing away; against a packet
    /// it splits by mass like an elastic collision, part deflected back, part propagated into that
    /// packet. Each side keeps [`keep`] of its share; the rest burns into the packet's energy.
    fn step(&self, p: &Packet) -> Stepped {
        let zero = Pos::new(0.0, 0.0);
        if is_static(p.mass) {
            // Slate: nothing moves it, and it takes nothing up.
            let packet = Packet { phase: p.phase + 1, velocity: zero, intention: p.position, ..*p };
            return Stepped {
                packet,
                cancelled: 0.0,
                granted: zero,
                turned: zero,
                burned: zero,
                taken: Vec::new(),
                mediated: zero,
            };
        }
        let mut held = p.velocity;
        let mut pulled = 0.0;
        let mut pushed = Pos::new(0.0, 0.0);
        let mut spent = 0.0;
        let mut surfaces = Vec::new();
        let mut touching: Vec<(Pos, Pos, f32, Pos)> = Vec::new();
        for i in self.nearest(p.intention) {
            // Feedback depends only on the packet's state, so packets in the same state get the
            // same feedback from a cell: take that cell's feedback for this state once.
            if let Some(f) = self.cells[i].feedback.iter().find(|f| f.position == p.position && f.phase == p.phase) {
                held = held + f.pull;
                pulled += f.pull.length();
                pushed = pushed + f.push * f.weight;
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
        // Turning the joystick to where the momentum now points costs momentum, by mass.
        let (turned, heading, cost) = turn_at(self.physics.turn, held, p.heading, mass);
        let turn_burn = (held - turned) * mass;
        // Then what the collisions the cells foresaw hand it (their views blended by weight).
        let held = turned + pushed;
        let travel = spend(held);
        let mut at = p.position + travel;
        // The constraints, each a half-plane the packet keeps to; what each holds back is what it
        // refuses. Taken in turn a few times over, so they settle together. The collision may have
        // turned the packet away from the intention its feedback was given for, and the
        // constraints may push it on: the surfaces of the cells nearest where it ends up hold too
        // (published state), gathered until no new one turns up.
        let mut into_packets = vec![Pos::new(0.0, 0.0); touching.len()];
        let mut into_surfaces = vec![Pos::new(0.0, 0.0); surfaces.len()];
        for _ in 0..3 {
            for _ in 0..4 {
                for (k, &(_, end, _, _)) in touching.iter().enumerate() {
                    let apart = p.position - end;
                    let now = apart.length();
                    if now < 1e-6 {
                        continue;
                    }
                    let n = apart * (1.0 / now);
                    let depth = (at - end).dot(n) - now.min(2.0 * RADIUS);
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
                    into_surfaces.push(Pos::new(0.0, 0.0));
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        // Too small a move to get it going: it stays put, content, and keeps what it holds.
        let approved = at - p.position;
        if approved.length() < self.physics.still_at(mass) {
            at = p.position;
        }
        // Burn on the momentum it spent intending, the same share whatever its mass, moved or held
        // back by a constraint; but a move it was content to let go (too small to get it going)
        // burns by mass, so heavy matter at rest settles where light matter stays restless.
        let content = approved - (at - p.position);
        let drag = (travel - content) * self.physics.moving() + content * self.physics.burns(mass);
        let mut velocity = held - drag;
        let burned = drag * mass;
        let mut energy = drag.length() * mass;
        let mut taken = Vec::new();
        let keep_p = self.physics.keep(mass);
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
            let back = refused * -keep_p;
            *velocity = *velocity - refused + back;
            energy += c * (1.0 - keep_p) * mass;
            Some((refused - back) * mass)
        };
        for (k, &(i, _)) in surfaces.iter().enumerate() {
            if let Some(t) = bounce(&mut velocity, into_surfaces[k]) {
                taken.push((i, t));
            }
        }
        for (k, &(q, _, mq, _)) in touching.iter().enumerate() {
            if is_static(mq) {
                // Into slate: as off a surface, all of it comes back (less the burn), and the
                // slate's cell takes the change.
                if let Some(t) = bounce(&mut velocity, into_packets[k]) {
                    taken.push((self.nearest(q)[0], t));
                }
            }
        }
        let packet = Packet {
            phase: p.phase + 1,
            heading,
            energy: p.energy + cost * mass + energy + spent,
            ..Packet::new(p.mass, at, velocity, p.colour)
        };
        Stepped { packet, cancelled, granted, turned: turn_burn, burned, taken, mediated: pushed * mass }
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
        let (mut granted, mut burned, mut surfaces, mut destroyed, mut turned) = (zero, zero, zero, zero, zero);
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
        for (_, s) in &steps {
            let mut q = s.packet;
            mediated = mediated + s.mediated;
            cancelled += s.cancelled;
            q.intention = q.position + spend(q.velocity);
            granted = granted + s.granted;
            turned = turned + s.turned;
            burned = burned + s.burned;
            for &(i, t) in &s.taken {
                taken[i] += t.length();
                surfaces = surfaces + t;
            }
            stepped.push(q);
        }
        for (c, t) in self.cells.iter_mut().zip(taken) {
            c.phase += 1;
            c.taken += t;
        }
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
        l.turned = l.turned + turned;
        l.destroyed = l.destroyed + destroyed;
        l.mediated = l.mediated + mediated;
        l.cancelled += cancelled;
        l.cancelled_last = cancelled;
        let after = self.momentum();
        self.ledger.drift =
            self.ledger.drift + (granted + mediated - burned - surfaces - destroyed - turned) - (after - before);
        self.give_feedback();
        stepped
    }
}

/// One packet's step: the packet after it, the momentum gravity granted, turning burned, moving and
/// halts burned, what each surface took (by cell), and what the cells' foreseen collisions handed
/// it.
struct Stepped {
    packet: Packet,
    /// Momentum cancelled as it took up gravity's grant.
    cancelled: f32,
    granted: Pos,
    turned: Pos,
    burned: Pos,
    taken: Vec<(usize, Pos)>,
    /// The momentum the cells' collision impulses handed it.
    mediated: Pos,
}

/// Whether two packets could meet this phase: within touching plus how far both travel.
/// A hash of a pair of packets this phase, the same seen from either end.
fn pair_hash(a: &Packet, b: &Packet) -> u64 {
    let key = |p: Pos| (p.x.to_bits(), p.y.to_bits());
    let (lo, hi) = if key(a.position) < key(b.position) { (a.position, b.position) } else { (b.position, a.position) };
    crate::packet::splitmix(
        (lo.x.to_bits() as u64) << 32
            ^ lo.y.to_bits() as u64
            ^ (hi.x.to_bits() as u64) << 16
            ^ (hi.y.to_bits() as u64) << 48
            ^ a.phase as u64,
    )
}

/// `v` turned by `angle` radians (counterclockwise in x right, y down screen terms: toward +y from +x).
fn rotate(v: Pos, angle: f32) -> Pos {
    let (sin, cos) = angle.sin_cos();
    Pos::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

fn could_meet(a: &Packet, b: &Packet) -> bool {
    a.position.distance(b.position) <= 2.0 * RADIUS + spend(a.velocity).length() + spend(b.velocity).length() + 1e-4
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
