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
    /// The change in the packet's velocity this cell's field gives it: its share of gravity.
    pub pull: Pos,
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
    /// Gravity: a constant bias on everything as it moves, the same whatever its mass; the change in
    /// velocity per phase, straight down.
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
                });
            }
        }
        Grid { physics, cells }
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

    /// Each of the 3 nearest cells' weight at `p`, by closeness: barycentric in the triangle
    /// holding `p`, summing to 1 (held to the triangle off the lattice's edge).
    pub fn weights(&self, p: Pos) -> ([usize; 3], [f32; 3]) {
        let n = self.nearest(p);
        let [a, b, c] = n.map(|i| self.cells[i].position);
        let (v0, v1, v2) = (b - a, c - a, p - a);
        let det = v0.x * v1.y - v1.x * v0.y;
        let wb = (v2.x * v1.y - v1.x * v2.y) / det;
        let wc = (v0.x * v2.y - v2.x * v0.y) / det;
        let w = [1.0 - wb - wc, wb, wc].map(|w: f32| w.max(0.0));
        let sum: f32 = w.iter().sum();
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

    /// Give feedback, for gravity: each cell reads the packets cached by itself and its
    /// neighbours, and for each packet intending into its field (it is among the intention's 3
    /// nearest cells) publishes its share of gravity, by this cell's weight at the intention. The
    /// shares sum to gravity: a constant bias, straight down, whatever the packet's mass.
    pub fn give_feedback(&mut self) {
        let mut all = Vec::with_capacity(self.cells.len());
        for i in 0..self.cells.len() {
            let mut out = Vec::new();
            let mut seen: Vec<usize> = vec![i];
            seen.extend(self.neighbours(i));
            for p in seen.iter().flat_map(|&j| self.cells[j].cached.iter()) {
                let (n, w) = self.weights(p.intention);
                let Some(k) = n.iter().position(|&c| c == i) else { continue };
                let pull = Pos::new(0.0, self.physics.gravity * w[k]);
                out.push(Feedback { position: p.position, phase: p.phase, weight: w[k], pull });
            }
            all.push(out);
        }
        for (c, f) in self.cells.iter_mut().zip(all) {
            c.feedback = f;
        }
    }

    /// Step a packet, as the cell caching it does: read the feedback for it (keyed by its position
    /// and phase) from its intention's 3 nearest cells, and add the pulls to its velocity, held to
    /// max speed; it moves by that velocity and intends to move by it again next phase.
    pub fn step_packet(&self, p: &Packet) -> Packet {
        let mut pull = Pos::new(0.0, 0.0);
        for i in self.nearest(p.intention) {
            for f in &self.cells[i].feedback {
                if f.position == p.position && f.phase == p.phase {
                    pull = pull + f.pull;
                }
            }
        }
        let velocity = p.velocity + pull;
        let moved = Packet::new(p.mass, p.position + velocity, velocity, p.colour);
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
        }
        self.mutate_distance(source);
        self.cache(&stepped);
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
            // Inside the lattice, where a triangle holds every point.
            let p = Pos::new(1.0 + (k % 20) as f32 * 0.29, 0.2 + (k / 20) as f32 * 0.47);
            let (n, w) = g.weights(p);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            // The weights put the point back where it is: barycentric.
            let back = n.iter().zip(w).fold(Pos::new(0.0, 0.0), |s, (&i, w)| s + g.cells[i].position * w);
            assert!(back.distance(p) < 1e-3, "{p:?} -> {back:?}");
        }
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
}
