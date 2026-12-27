//! Physics, the controller: how space is arranged, and the constants every cell shares.

use crate::Pos;

/// Row height of the offset lattice, where each cell sits one unit from its six neighbours.
pub const ROW: f32 = 0.866_025_4;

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

/// Space: a play field of `columns` by `rows` cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub lattice: Lattice,
    pub columns: usize,
    pub rows: usize,
}

impl Space {
    pub fn new(columns: usize, rows: usize) -> Space {
        assert!(columns >= 2 && rows >= 2, "a locale needs three cells");
        Space { lattice: Lattice::Offset, columns, rows }
    }

    /// A single column of cells, one above the other.
    pub fn column(rows: usize) -> Space {
        Space { lattice: Lattice::Aligned, columns: 1, rows }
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
        self.lattice.spot(r, c)
    }

    /// The cells adjacent to cell `i`, always in the same order: up to six on the offset lattice,
    /// four on the aligned one.
    pub fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (r, c) = self.place(i);
        let (lean, over) = match self.lattice {
            Lattice::Aligned => (0, 0),
            Lattice::Offset => (if r % 2 == 0 { -1 } else { 0 }, 1),
        };
        let all = [
            (r, c - 1),
            (r, c + 1),
            (r - 1, c + lean),
            (r + 1, c + lean),
            (r - 1, c + lean + 1),
            (r + 1, c + lean + 1),
        ];
        all.into_iter().take(4 + 2 * over).filter_map(|(r, c)| self.at(r, c))
    }

    /// A packet's locale: the triangle of cells around `p`, nearest first. They are the three
    /// cells nearest `p`, except past the outermost cells, where the triangle is the nearest one
    /// whose cells are all adjacent: a locale only holds cells that can read each other. In a
    /// column it is the cell holding `p` and the ones above and below it.
    pub fn locale(&self, p: Pos) -> Vec<usize> {
        let first = self.region(p);
        let mut near: Vec<usize> = self.neighbours(first).collect();
        near.sort_by(|&a, &b| self.spot(a).distance(p).total_cmp(&self.spot(b).distance(p)).then(a.cmp(&b)));
        if self.lattice == Lattice::Offset {
            let second = near[0];
            let third = near[1..].iter().copied().find(|&i| self.neighbours(second).any(|n| n == i));
            near = vec![second, third.expect("adjacent cells share a neighbour")];
        }
        near.insert(0, first);
        near.truncate(3);
        near
    }

    /// The cell whose region holds `p`: the nearest one (ties by index).
    pub fn region(&self, p: Pos) -> usize {
        let height = self.spot(self.len() - 1).y / (self.rows as f32 - 1.0).max(1.0);
        let r = ((p.y / height).floor() as i64).clamp(0, self.rows as i64 - 1);
        let mut near = (f32::MAX, 0);
        for rr in r - 1..=r + 2 {
            let c = ((p.x - self.lattice.spot(rr, 0).x).floor() as i64).clamp(0, self.columns as i64 - 1);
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

    /// The play field's shape: its rectangle, as (least corner, greatest corner). On the offset
    /// lattice it runs where every place inside it is in some cell's hexagon: the sides through the
    /// outermost cells of the wider rows, the top and bottom at the notches between hexagons. On the aligned one they run a quarter of a cell past the outermost cells.
    pub fn bounds(&self) -> (Pos, Pos) {
        let last = self.spot(self.len() - 1);
        match self.lattice {
            Lattice::Aligned => (Pos::new(-0.25, -0.5), last + Pos::new(0.25, 0.5)),
            Lattice::Offset => {
                let notch = 0.5 / 3f32.sqrt();
                (Pos::new(0.0, -notch), Pos::new(self.columns as f32 - 0.5, last.y + notch))
            }
        }
    }
}

/// The controller: space, and the constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    pub space: Space,
    /// The gravity field's one value: the velocity it gives a packet each phase, downward.
    pub gravity: f32,
    /// How dense is too dense: the local density a packet can't climb past, per unit of its mass.
    pub dense: f32,
    /// The efficiency of movement: the share of its velocity a packet burns by moving, each phase.
    pub drag: f32,
    /// The efficiency of transfer between entities: the share of its velocity into something that
    /// a packet burns by deflecting off it.
    pub friction: f32,
    /// The dead zone, per unit of mass: a packet slower than this comes to rest.
    pub contentment: f32,
}

impl Physics {
    pub fn new(columns: usize, rows: usize) -> Physics {
        Physics::of(Space::new(columns, rows))
    }

    pub fn of(space: Space) -> Physics {
        Physics { space, gravity: 0.0033, dense: 0.6, drag: 0.005, friction: 0.4, contentment: 0.0005 }
    }

    /// The local density a packet of `mass` can't climb past.
    pub fn limit(&self, mass: f32) -> f32 {
        self.dense * mass
    }
}
