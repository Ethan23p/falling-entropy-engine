//! Physics, the controller: how space is arranged, and the constants every cell shares.

use crate::Pos;

/// Row height of the offset lattice, where each cell sits one unit from its six neighbours.
pub const ROW: f32 = 0.866_025_4;

/// The farthest a packet travels in a phase, `1 / sqrt(3)` cell separations: from anywhere in a
/// cell's region, that is as far as surely ends in the region of a neighbour. Going farther would
/// hand the packet to a cell that can't see it coming; the rest of its velocity stays held.
pub const TRAVEL: f32 = 0.577_350_26;

/// How cells are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lattice {
    /// Square: rows and columns line up.
    Aligned,
    /// Triangular, or hex: every other row is shifted half a cell. What the universe runs on.
    Offset,
}

impl Lattice {
    /// Where the cell at (row, column) sits.
    pub fn spot(self, r: i64, c: i64) -> Pos {
        match self {
            Lattice::Aligned => Pos::new(c as f32, r as f32),
            Lattice::Offset => {
                let shift = if r.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
                Pos::new(c as f32 + shift, r as f32 * ROW)
            }
        }
    }
}

/// Space: a play field of `columns` by `rows` cells on the offset lattice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub columns: usize,
    pub rows: usize,
}

impl Space {
    pub fn new(columns: usize, rows: usize) -> Space {
        assert!(columns >= 2 && rows >= 2, "a locale needs three cells");
        Space { columns, rows }
    }

    pub fn len(&self) -> usize {
        self.columns * self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn at(&self, r: i64, c: i64) -> Option<usize> {
        let on = r >= 0 && c >= 0 && r < self.rows as i64 && c < self.columns as i64;
        on.then(|| r as usize * self.columns + c as usize)
    }

    pub fn place(&self, i: usize) -> (i64, i64) {
        ((i / self.columns) as i64, (i % self.columns) as i64)
    }

    pub fn spot(&self, i: usize) -> Pos {
        let (r, c) = self.place(i);
        Lattice::Offset.spot(r, c)
    }

    /// The up to six cells adjacent to cell `i`, always in the same order.
    pub fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (r, c) = self.place(i);
        let lean = if r % 2 == 0 { -1 } else { 0 };
        [(r, c - 1), (r, c + 1), (r - 1, c + lean), (r - 1, c + lean + 1), (r + 1, c + lean), (r + 1, c + lean + 1)]
            .into_iter()
            .filter_map(|(r, c)| self.at(r, c))
    }

    /// A packet's locale: the triangle of cells around `p`, nearest first. They are the three
    /// cells nearest `p`, except past the outermost cells, where the triangle is the nearest one
    /// whose cells are all adjacent: a locale only holds cells that can read each other.
    pub fn locale(&self, p: Pos) -> [usize; 3] {
        let first = self.region(p);
        let mut near: Vec<usize> = self.neighbours(first).collect();
        near.sort_by(|&a, &b| self.spot(a).distance(p).total_cmp(&self.spot(b).distance(p)).then(a.cmp(&b)));
        let second = near[0];
        let third = near[1..].iter().copied().find(|&i| self.neighbours(second).any(|n| n == i));
        [first, second, third.expect("adjacent cells share a neighbour")]
    }

    /// The cell whose region holds `p`: the nearest one (ties by index).
    pub fn region(&self, p: Pos) -> usize {
        let r = ((p.y / ROW).floor() as i64).clamp(0, self.rows as i64 - 1);
        let mut near = (f32::MAX, 0);
        for rr in r - 1..=r + 2 {
            let shift = if rr.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            let c = ((p.x - shift).floor() as i64).clamp(0, self.columns as i64 - 1);
            for cc in c - 1..=c + 2 {
                if let Some(i) = self.at(rr, cc) {
                    let d = self.spot(i).distance(p);
                    if d < near.0 {
                        near = (d, i);
                    }
                }
            }
        }
        near.1
    }

    /// The play field's shape: its rectangle, as (least corner, greatest corner). The sides run
    /// through the outermost cells of the wider rows: any farther out, the regions of every other
    /// row would touch, and a packet could pass between cells that can't read each other.
    pub fn bounds(&self) -> (Pos, Pos) {
        (Pos::new(0.0, -0.5), Pos::new(self.columns as f32 - 0.5, (self.rows - 1) as f32 * ROW + 0.5))
    }
}

/// The controller: space, and the constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    pub space: Space,
    /// The slope of every cell's gravity field: the velocity each one grants a packet each phase.
    pub gravity: f32,
    /// Overall resistance: the master rate behind drag and friction.
    pub burn: f32,
    /// How much of the burn applies to moving.
    pub drag: f32,
    /// How much of the burn applies to a transfer between entities.
    pub friction: f32,
    /// The most packets a cell can cache.
    pub capacity: usize,
    /// How wide a packet is, in cell separations. It sets how many make a cell full.
    pub size: f32,
    /// A packet's dead zone per unit of mass: slower than this times its mass, it comes to rest.
    pub contentment: f32,
    /// How much of its own size one density field eases a packet by in a phase, when the packet is
    /// twice past its limit.
    pub easing: f32,
}

impl Physics {
    pub fn new(columns: usize, rows: usize) -> Physics {
        Physics {
            space: Space::new(columns, rows),
            gravity: 0.0067,
            burn: 0.1,
            drag: 0.5,
            friction: 5.0,
            capacity: 24,
            size: 0.5,
            contentment: 0.002,
            easing: 0.08,
        }
    }

    /// The total mass of a cell packed full of packets of `mass`.
    pub fn full(&self, mass: f32) -> f32 {
        mass / (self.size * self.size)
    }

    /// A packet's physical limit: the local density it can't climb past. It is in
    /// proportion to its mass, so a heavy packet can move in among light ones, and not the other
    /// way round. The number is the density midway between three cells full of packets of its mass.
    pub fn limit(&self, mass: f32) -> f32 {
        self.full(mass) * (1.0 - TRAVEL)
    }

    /// The share of its velocity a packet burns by travelling, for the part it travelled.
    pub fn drag_share(&self) -> f32 {
        let b = self.burn * self.drag;
        b / (1.0 + b)
    }

    /// The share of what a packet of `mass` presses into something that comes back to it.
    pub fn keep(&self, mass: f32) -> f32 {
        1.0 / (1.0 + self.burn * self.friction * mass)
    }

    /// How fast, at most, density eases a packet that is `past` its limit (as a share of the limit).
    pub fn ease(&self, past: f32) -> f32 {
        self.size * self.easing * past.min(1.0)
    }

    /// The speed under which a packet of `mass` is content.
    pub fn content_under(&self, mass: f32) -> f32 {
        self.contentment * mass
    }
}
