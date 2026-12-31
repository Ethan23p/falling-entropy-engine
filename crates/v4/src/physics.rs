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
    /// The way from a cell to each place adjacent to it, in the order `Space::around` lists them.
    /// It is the same for every cell.
    pub fn ways(self) -> &'static [Pos] {
        const ALIGNED: [Pos; 4] = [Pos::new(-1.0, 0.0), Pos::new(1.0, 0.0), Pos::new(0.0, -1.0), Pos::new(0.0, 1.0)];
        const OFFSET: [Pos; 6] = [
            Pos::new(-1.0, 0.0),
            Pos::new(1.0, 0.0),
            Pos::new(-0.5, -ROW),
            Pos::new(-0.5, ROW),
            Pos::new(0.5, -ROW),
            Pos::new(0.5, ROW),
        ];
        match self {
            Lattice::Aligned => &ALIGNED,
            Lattice::Offset => &OFFSET,
        }
    }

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

    /// The places adjacent to cell `i`, on the play field or off it, always in the same order: six
    /// on the offset lattice, four on the aligned one.
    fn around(&self, i: usize) -> impl Iterator<Item = (i64, i64)> + '_ {
        let (r, c) = self.place(i);
        let (lean, count) = match self.lattice {
            Lattice::Aligned => (0, 4),
            Lattice::Offset => (if r % 2 == 0 { -1 } else { 0 }, 6),
        };
        let all = [
            (r, c - 1),
            (r, c + 1),
            (r - 1, c + lean),
            (r + 1, c + lean),
            (r - 1, c + lean + 1),
            (r + 1, c + lean + 1),
        ];
        all.into_iter().take(count)
    }

    /// The cells adjacent to cell `i`.
    pub fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.around(i).filter_map(|(r, c)| self.at(r, c))
    }

    /// Each side of cell `i`: the way there, and the neighbour if there is one.
    pub fn sides(&self, i: usize) -> impl Iterator<Item = (Pos, Option<usize>)> + '_ {
        self.lattice.ways().iter().copied().zip(self.around(i).map(|(r, c)| self.at(r, c)))
    }

    /// The sides of cell `i` where a neighbour is missing. Together they are the play field's edge.
    pub fn open_sides(&self, i: usize) -> impl Iterator<Item = Pos> + '_ {
        self.sides(i).filter(|(_, n)| n.is_none()).map(|(way, _)| way)
    }

    /// Whether `p` is in the region of cell `i`, its sides included: no farther than halfway to
    /// any place adjacent to it.
    pub fn holds(&self, i: usize, p: Pos) -> bool {
        let from = p - self.spot(i);
        self.lattice.ways().iter().all(|way| from.dot(*way) <= 0.5 + 1e-3)
    }

    /// For looking at the universe from outside, as `region` is: a packet's own locale comes from the
    /// cell holding it. The locale at `p`: the triangle of cells around `p`, nearest first. They are the three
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

    /// The cell whose region holds `p`: the nearest one (ties by index). Places the first packets.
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

    /// How far the cells' regions reach, as (least corner, greatest corner).
    pub fn extent(&self) -> (Pos, Pos) {
        let last = self.spot(self.len() - 1);
        match self.lattice {
            Lattice::Aligned => (Pos::new(-0.5, -0.5), last + Pos::new(0.5, 0.5)),
            Lattice::Offset => {
                let tip = 1.0 / 3f32.sqrt();
                (Pos::new(-0.5, -tip), Pos::new(self.columns as f32, last.y + tip))
            }
        }
    }
}

/// The controller: space, and the constants. Space is for laying the cells out and for looking at
/// them; a cell is only ever handed the constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    pub space: Space,
    pub constants: Constants,
}

/// What every cell knows alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constants {
    /// The gravity field's one value: the momentum it grants a packet each phase, downward,
    /// per unit of its mass.
    pub gravity: f32,
    /// How dense is too dense: the local density at which its gradient saturates, so that no packet can go farther
    /// in, whatever its mass. A packet's own mass counts like any other: by itself it makes a third of it where it
    /// is, so under that even one alone is somewhere too dense.
    pub dense: f32,
    /// Overall resistance, all of it: how much of drag and friction applies. At 0 nothing burns.
    pub burn: f32,
    /// The efficiency of movement: the share of its momentum a packet spends on a phase's move.
    pub drag: f32,
    /// The efficiency of transfer between entities: the tax on momentum exchanged between a packet and
    /// what it bounces off, as a share of the energy that its change in velocity would hold by itself. It is
    /// paid once, as the momentum crosses from one to the other. No other change in velocity pays it.
    pub friction: f32,
    /// Not on the board, introduced on purpose: the effect of mass on efficiency, all of it. Everything that
    /// burns goes by a packet's mass to this power. At 0 every mass burns the same share; above that heavy
    /// packets eat momentum and light ones carry it on.
    pub mass_effect: f32,
    /// The dead zone, per unit of mass: a packet slower than this comes to rest. Off for now, at 0.
    pub contentment: f32,
    /// A packet's capacity to turn: how readily it goes another way than straight ahead. At 1 its odds fall evenly the
    /// more of a turn a way is, and the lower, the sooner they do. At 0 it always goes straight ahead. It doesn't change
    /// where the packet could go.
    pub turn: f32,
    /// How much a packet somewhere too dense leans toward less dense, by how steeply that falls off. At 0 packets
    /// don't sense it, and cells tell none to move.
    pub easing: f32,
    /// Whether a packet's velocity follows the way it picked by what it senses, or only its position does.
    pub follow: bool,
    /// How much mass a cell aims for, as a share of what its limit, `dense`, has room for. It keeps packets up to that
    /// and eases out the rest.
    pub full: f32,
    /// Two packets nearer than this are in the same spot, in cells: one of them has to go.
    pub apart: f32,
    /// The set distance between a cell's natives, by their mass: 1 spreads them just as evenly as a full cell has room
    /// for. 0 is off.
    pub spacing: f32,
    /// How strongly natives closer than that are nudged apart, as a share of what is too dense. It only turns them, and
    /// adds no momentum. 0 is off.
    pub nudge: f32,
    /// How far everything that holds still is blurred, in cells. A static packet of slate makes 1 where it is, a solid
    /// or the play field's edge at its surface, and that falls to 0 this far away. It all adds up, with the packets'
    /// density over `dense`: where that comes to 1, no packet gets any farther in.
    pub blur: f32,
    /// Whether a density field passes on what bounces off it to the packets making it. If not, it
    /// stands as firm as a boundary.
    pub transfer: bool,
    /// Whether gravity grants a packet its momentum where its way is refused, too, so that at rest it
    /// has something to push with. That is worth starting from a standstill, whatever the packet had already.
    pub standing: bool,
    /// Whether a cell throws when it comes to add up two packets in the same spot, for finding out how
    /// they got there.
    pub one_to_a_spot: bool,
}

impl Constants {
    /// The share that moving takes from the momentum of a packet of this mass, never more than all of it.
    pub(crate) fn drag_on(&self, mass: f32) -> f32 {
        (self.resistance(mass) * self.drag).min(1.0)
    }

    /// The share friction takes where a packet of this mass exchanges momentum, never more than all of it.
    pub(crate) fn friction_on(&self, mass: f32) -> f32 {
        (self.resistance(mass) * self.friction).min(1.0)
    }

    /// Everything that burns goes by this: overall resistance, and what the mass makes of it.
    fn resistance(&self, mass: f32) -> f32 {
        self.burn * mass.powf(self.mass_effect)
    }
}

impl Physics {
    pub fn new(columns: usize, rows: usize) -> Physics {
        Physics::of(Space::new(columns, rows))
    }

    pub fn of(space: Space) -> Physics {
        let constants = Constants {
            gravity: 0.0033,
            dense: 3.0,
            burn: 1.0,
            drag: 0.005,
            friction: 0.16,
            mass_effect: 0.0,
            contentment: 0.0,
            turn: 0.07,
            easing: 0.0,
            follow: true,
            full: 1.0,
            apart: 0.05,
            spacing: 1.0,
            nudge: 0.3,
            blur: 0.25,
            transfer: false,
            standing: false,
            one_to_a_spot: false,
        };
        Physics { space, constants }
    }

    /// The same space with some constants changed.
    pub fn with(mut self, change: impl FnOnce(&mut Constants)) -> Physics {
        change(&mut self.constants);
        self
    }
}
