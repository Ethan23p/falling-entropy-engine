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

/// The mass of air.
pub const AIR: u8 = 1;
/// The mass of sand.
pub const SAND: u8 = 2;

/// The rest dead zone: a packet whose speed into a surface is at most this many phases of gravity's
/// pull into it is at rest there (the normal force returns exactly what it pushes in); beyond it,
/// the packet bounces.
pub const REST_ZONE: f32 = 1.5;
/// Max speed: a packet moves at most one cell spacing per phase.
pub const MAX_SPEED: f32 = 1.0;

/// A loose package of data, with a location independent of any cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Air is 1, sand is 2. Mass 0 is reserved for the fastest things in the universe.
    pub mass: u8,
    pub position: Pos,
    /// Magnitude and direction, in cell spacings per phase; never beyond max speed.
    pub velocity: Pos,
    /// Where the packet intends to be next phase.
    pub intention: Pos,
    pub colour: u32,
    pub phase: u32,
}

impl Packet {
    /// A packet at `position`, its velocity held to max speed, intending to go where that
    /// velocity takes it.
    pub fn new(mass: u8, position: Pos, velocity: Pos, colour: u32) -> Packet {
        let speed = velocity.length();
        let velocity = if speed > MAX_SPEED { velocity * (MAX_SPEED / speed) } else { velocity };
        Packet { mass, position, velocity, intention: position + velocity, colour, phase: 0 }
    }

    /// The packet after an impulse: by Momentum, its velocity changes by the impulse over its mass,
    /// held to max speed.
    pub fn launched(&self, impulse: Pos) -> Packet {
        let v = self.velocity + impulse * (1.0 / self.mass.max(1) as f32);
        Packet { phase: self.phase, ..Packet::new(self.mass, self.position, v, self.colour) }
    }

    /// Bounciness, from the packet's mass: how much of its speed into a surface it keeps as it
    /// deflects (1 returns it all; less hands the rest of that energy to the surface's cell). Light
    /// matter redirects its momentum, heavy matter is content to give it up: 1 / mass, so air keeps
    /// all of it and sand half. Mass 0 (the fastest things) keeps all of it.
    pub fn bounciness(&self) -> f32 {
        1.0 / self.mass.max(1) as f32
    }

    /// The name of the packet's matter: air or sand, by mass.
    pub fn matter(&self) -> &'static str {
        match self.mass {
            AIR => "air",
            SAND => "sand",
            _ => "matter",
        }
    }
}

/// Feedback a cell publishes for one packet intending into it, keyed by the packet's position and
/// phase (packets have no identity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feedback {
    pub position: Pos,
    pub phase: u32,
    /// This cell's weight at the packet's intention: its share of the three cells weighing in.
    pub weight: f32,
    /// The change in the packet's velocity this cell's gravity field gives it: its share of
    /// gravity.
    pub pull: Pos,
    /// The impulse this cell's boundary field gives a packet intending out across the cell's
    /// surface: its share of turning the packet back along the surface's normal (zero otherwise).
    pub impulse: Pos,
    /// The cell's hard surface, if the cell is at a boundary: a point the packet must not pass,
    /// whatever other feedback the packet receives.
    pub constraint: Option<Surface>,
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
    /// General energy the cell holds (what packets deflecting off its surface give it).
    pub energy: f32,
    /// The energy this phase's feedback takes in, added to `energy` as the phase passes.
    pub taking: f32,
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
}

impl Physics {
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
                    energy: 0.0,
                    taking: 0.0,
                });
            }
        }
        let mut grid = Grid { physics, cells, destroyed: 0 };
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

    /// Total general energy every cell holds.
    pub fn energy(&self) -> f32 {
        self.cells.iter().map(|c| c.energy).sum()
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

    /// Give feedback: each cell reads the packets cached within two rings of itself (a packet moves at
    /// most one cell spacing a phase, so that holds every packet that can intend into it), and for each
    /// packet intending into its fields (the cell is among the intention's 3 nearest) publishes:
    /// - its share of gravity: down the cell's gravity field, by the cell's weight at the intention
    ///   (its radial field there), so the three shares sum to gravity whatever the packet's mass;
    /// - at a boundary, the cell's hard surface, and if the packet intends out across the surfaces
    ///   of its nearest cells, the cell's share (by weight among those cells) of the normal force:
    ///   inside the rest dead zone ([`REST_ZONE`]) an impulse that returns exactly what the packet
    ///   pushes in (equilibrium: it keeps pressing down, ready to fall), beyond it one that turns
    ///   the packet's speed into the surface back by the bounciness. The energy the deflection doesn't return, the cell takes in (each of
    ///   the three can work out every share from what's published).
    pub fn give_feedback(&mut self) {
        let mut all = Vec::with_capacity(self.cells.len());
        let mut taking = vec![0.0; self.cells.len()];
        for (i, take) in taking.iter_mut().enumerate() {
            let mut out = Vec::new();
            // A packet moves at most one cell spacing a phase, so its intention's nearest cells lie
            // within two rings of the cell caching it: read every packet cached that close.
            let mut seen: Vec<usize> = vec![i];
            for j in self.neighbours(i) {
                for m in std::iter::once(j).chain(self.neighbours(j)) {
                    if !seen.contains(&m) {
                        seen.push(m);
                    }
                }
            }
            for p in seen.iter().flat_map(|&j| self.cells[j].cached.iter()) {
                let (n, w) = self.weights(p.intention);
                let Some(k) = n.iter().position(|&c| c == i) else { continue };
                let pull = self.cells[i].gravity.slope * -w[k];
                // Which of the nearest cells' surfaces the packet intends out across.
                let crossing = n.map(|j| {
                    self.cells[j].boundary.filter(|s| s.depth(p.intention) < 0.0 && p.velocity.dot(s.normal) < 0.0)
                });
                let crossed: Vec<usize> = (0..3).filter(|&m| crossing[m].is_some()).collect();
                let mut impulse = Pos::new(0.0, 0.0);
                if let Some(s) = crossing[k] {
                    let total: f32 = crossed.iter().map(|&m| w[m]).sum();
                    let share = if total > 1e-6 { w[k] / total } else { 1.0 / crossed.len() as f32 };
                    // Normal force. Inside the rest dead zone (speed into the surface at most about
                    // one phase of gravity's pull), the packet is at rest: the surface returns exactly
                    // what it pushes in, no work is done and no energy changes hands, and gravity's
                    // pull leaves it pointing into the surface, ready to fall. Beyond the dead zone
                    // the packet arrived for real: its speed into the surface turns back by the
                    // bounciness, and the energy that loses goes to the surface's cell.
                    let e = p.bounciness();
                    let into = p.velocity.dot(s.normal);
                    let pressing = (self.cells[i].gravity.slope * -1.0).dot(s.normal).min(0.0);
                    let resting = into >= REST_ZONE * pressing;
                    let back = if resting { 0.0 } else { -e * into };
                    impulse = s.normal * ((back - into) * share);
                    if !resting {
                        *take += share * 0.5 * p.mass as f32 * (1.0 - e * e) * into * into;
                    }
                }
                let constraint = self.cells[i].boundary;
                out.push(Feedback { position: p.position, phase: p.phase, weight: w[k], pull, impulse, constraint });
            }
            all.push(out);
        }
        for ((c, f), t) in self.cells.iter_mut().zip(all).zip(taking) {
            c.feedback = f;
            c.taking = t;
        }
    }

    /// Step a packet, as the cell caching it does: read the feedback for it (keyed by its position
    /// and phase) from its intention's 3 nearest cells, and add the pulls and impulses to its
    /// velocity, held to max speed. It moves by that velocity, kept inside every hard surface it was
    /// given, and intends to move by it again next phase.
    pub fn step_packet(&self, p: &Packet) -> Packet {
        let mut change = Pos::new(0.0, 0.0);
        let mut surfaces = Vec::new();
        for i in self.nearest(p.intention) {
            // Feedback depends only on the packet's state, so packets in the same state get the
            // same feedback from a cell: take that cell's feedback for this state once, however
            // many packets share it.
            if let Some(f) = self.cells[i].feedback.iter().find(|f| f.position == p.position && f.phase == p.phase) {
                change = change + f.pull + f.impulse;
                surfaces.extend(f.constraint);
            }
        }
        let held = Packet::new(p.mass, p.position, p.velocity + change, p.colour).velocity;
        let mut at = p.position + held;
        for s in &surfaces {
            let depth = s.depth(at);
            if depth < 0.0 {
                at = at - s.normal * depth;
            }
        }
        let moved = Packet::new(p.mass, at, held, p.colour);
        Packet { phase: p.phase + 1, ..moved }
    }

    /// One phase of the update cycle, for every cell: give feedback, step packets, then cache; and
    /// mutate fields (the distance field, from `source`). The packets every cell stepped, in the
    /// order cached.
    pub fn pass(&mut self, source: usize) -> Vec<Packet> {
        self.give_feedback();
        let stepped: Vec<Packet> = self.packets().iter().map(|p| self.step_packet(p)).collect();
        for c in &mut self.cells {
            c.phase += 1;
            c.energy += c.taking;
        }
        self.mutate_distance(source);
        self.destroyed += self.cache(&stepped).len();
        self.give_feedback();
        stepped
    }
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
        let air = Packet::new(AIR, Pos::new(2.2, 1.1), Pos::new(0.0, 0.0), 0);
        let sand = Packet::new(SAND, Pos::new(4.6, 3.3), Pos::new(0.0, 0.0), 0);
        g.cache(&[air, sand]);
        let stepped = g.pass(0);
        assert_eq!(stepped.len(), 2);
        assert_eq!(g.packets().len(), 2);
        for p in stepped {
            assert!((p.velocity.y - g.physics.gravity).abs() < 1e-5 && p.velocity.x.abs() < 1e-5, "{p:?}");
            assert_eq!(p.phase, 1);
        }
    }

    #[test]
    fn resolve_an_impulse_moves_air_twice_as_much_as_sand() {
        let kick = Pos::new(0.4, 0.0);
        let air = Packet::new(AIR, Pos::new(1.0, 1.0), Pos::new(0.0, 0.0), 0).launched(kick);
        let sand = Packet::new(SAND, Pos::new(1.0, 2.0), Pos::new(0.0, 0.0), 0).launched(kick);
        assert!((air.velocity.x - 2.0 * sand.velocity.x).abs() < 1e-6);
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

    /// A sand packet at rest on the floor of `grid()`, below the given column.
    fn resting(g: &mut Grid, x: f32) -> Packet {
        let floor = g.cells[g.at(6, 3).unwrap()].boundary.unwrap();
        let p = Packet::new(SAND, Pos::new(x, floor.point.y), Pos::new(0.0, 0.0), 0);
        g.cache(&[p]);
        g.give_feedback();
        p
    }

    #[test]
    fn resolve_resting_sand_presses_down_and_takes_no_energy() {
        // Normal force: gravity pulls a resting packet into the floor and the floor pushes back as
        // much. The packet stays put, keeps pointing down (one phase of pull), and nothing is
        // handed to the floor.
        let mut g = grid();
        let p = resting(&mut g, 3.4);
        for _ in 0..200 {
            g.pass(0);
        }
        let q = g.packets()[0];
        assert!((q.position - p.position).length() < 1e-4, "{q:?}");
        assert!(q.velocity.x.abs() < 1e-6 && (q.velocity.y - g.physics.gravity).abs() < 1e-5, "{q:?}");
        assert!(g.energy() < 1e-6, "the floor took {}", g.energy());
    }

    #[test]
    fn resolve_resting_sand_falls_when_the_floor_gives_way() {
        let mut g = grid();
        let p = resting(&mut g, 3.4);
        for _ in 0..20 {
            g.pass(0);
        }
        for c in &mut g.cells {
            c.boundary = None;
        }
        g.give_feedback();
        g.pass(0);
        let q = g.packets()[0];
        // Already pointing down, it falls on the very next phase, gathering pace.
        assert!(q.position.y > p.position.y + 0.1, "{q:?}");
    }

    #[test]
    fn resolve_a_push_up_lifts_resting_sand_only_past_gravity() {
        // A godlike push up, every phase: weaker than gravity, the floor's dead zone takes it and the
        // sand stays put; stronger, the sand lifts off.
        for (push, lifts) in [(0.6, false), (1.6, true)] {
            let mut g = grid();
            let p = resting(&mut g, 3.4);
            let up = Pos::new(0.0, -g.physics.gravity * push * SAND as f32);
            for _ in 0..30 {
                let pushed: Vec<Packet> = g.packets().iter().map(|q| q.launched(up)).collect();
                g.cache(&pushed);
                g.give_feedback();
                g.pass(0);
            }
            let rose = p.position.y - g.packets()[0].position.y;
            assert_eq!(rose > 0.5, lifts, "push {push}: rose {rose}");
        }
    }

    fn kinetic(ps: &[Packet]) -> f32 {
        ps.iter().map(|p| 0.5 * p.mass as f32 * p.velocity.dot(p.velocity)).sum()
    }

    #[test]
    fn evaluate_boundary_fields_line_the_edge() {
        let g = grid();
        for (i, c) in g.cells.iter().enumerate() {
            let edge = g.neighbours(i).len() < 6;
            assert_eq!(c.boundary.is_some(), edge, "r{} c{}", c.row, c.column);
            if let Some(s) = c.boundary {
                // The normal points inward, toward the lattice's middle.
                let middle = Pos::new(3.5, 3.0 * ROW);
                assert!(s.normal.dot(middle - c.position) > 0.0, "r{} c{} {s:?}", c.row, c.column);
                assert!((s.normal.length() - 1.0).abs() < 1e-5);
            }
        }
        // The floor's normal points straight up.
        let floor = g.cells[g.at(6, 3).unwrap()].boundary.unwrap();
        assert!(floor.normal.x.abs() < 1e-5 && floor.normal.y < 0.0);
    }

    #[test]
    fn resolve_no_packet_passes_a_hard_surface() {
        let mut g = grid();
        let packets: Vec<Packet> = (0..60)
            .map(|k| {
                let p = Pos::new(1.0 + (k % 10) as f32 * 0.55, 0.8 + (k / 10) as f32 * 0.5);
                let v = Pos::new(((k * 37) % 11) as f32 * 0.08 - 0.4, ((k * 53) % 7) as f32 * 0.1 - 0.3);
                Packet::new(SAND, p, v, 0)
            })
            .collect();
        g.cache(&packets);
        for t in 0..300 {
            g.pass(0);
            assert_eq!(g.packets().len() + g.destroyed, packets.len(), "after pass {t}");
            for p in g.packets() {
                let s = g.cells[g.region(p.position)].boundary;
                if let Some(s) = s {
                    assert!(s.depth(p.position) > -1e-4, "{p:?} past {s:?}");
                }
            }
        }
        // Everything left has come down to the floor's row of cells.
        let floor = g.physics.rows as i64 - 1;
        let low = g.packets().iter().filter(|p| g.cells[g.region(p.position)].row >= floor - 1).count();
        assert!(low > g.packets().len() * 9 / 10, "{low} of {} near the floor", g.packets().len());
    }

    #[test]
    fn resolve_deflection_leaves_at_the_angle_it_arrived() {
        let mut physics = Physics::new(8, 7);
        physics.gravity = 0.0;
        let mut g = Grid::new(physics);
        let floor = g.cells[g.at(6, 3).unwrap()].boundary.unwrap();
        let start = Pos::new(3.0, floor.point.y - 0.3);
        let v = Pos::new(0.3, 0.4);
        g.cache(&[Packet::new(SAND, start, v, 0)]);
        g.pass(0);
        let after = g.packets()[0];
        assert!((after.velocity.x - v.x).abs() < 1e-5, "{after:?}");
        let e = after.bounciness();
        assert!((after.velocity.y + v.y * e).abs() < 1e-4, "{after:?}");
        assert!(floor.depth(after.position) >= -1e-5);
    }

    #[test]
    fn conservation_deflection_hands_lost_energy_to_the_surface() {
        let mut physics = Physics::new(8, 7);
        physics.gravity = 0.0;
        let mut g = Grid::new(physics);
        let packets: Vec<Packet> = (0..12)
            .map(|k| Packet::new(SAND, Pos::new(1.2 + k as f32 * 0.45, 4.6), Pos::new(0.05 * k as f32 - 0.3, 0.7), 0))
            .collect();
        g.cache(&packets);
        let before = kinetic(&g.packets());
        for _ in 0..12 {
            g.pass(0);
        }
        let after = kinetic(&g.packets()) + g.energy();
        assert!(g.energy() > 0.0);
        assert!((before - after).abs() < 1e-3 * before, "kinetic {before} -> {after} with the cells' energy");
    }
}
