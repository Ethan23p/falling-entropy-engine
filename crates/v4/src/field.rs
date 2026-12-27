//! Fields, the terrain: every cell is coupled to a few, and everything a cell tells a packet comes
//! from reading them.

use crate::{Physics, Pos};

/// How a field's value spreads out from its origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The same value everywhere.
    Uniform,
    /// The value at the origin, falling evenly with distance every way.
    Radial,
    /// The value at the origin, rising evenly along one direction.
    Linear,
    /// Two values: how far along each axis from the origin.
    TwoD,
}

/// What a field stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// How much mass is in the cell's region, and where it's centered.
    Density,
    /// Rises upward; packets are pulled down its slope.
    Gravity,
    /// Grown where a neighbour is missing: rises to 1 at the play field's edge.
    Boundary,
    /// Where a point is, relative to the cell.
    Position,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub kind: Kind,
    pub mode: Mode,
    /// The value at the origin.
    pub value: f32,
    /// How much the value changes per cell separation.
    pub slope: f32,
    /// The way a linear field rises (a unit vector); zero for the other modes.
    pub rises: Pos,
    pub origin: Pos,
}

impl Field {
    /// The field's value at `p`. A 2d field has two; this is their size.
    pub fn at(&self, p: Pos) -> f32 {
        match self.mode {
            Mode::Uniform => self.value,
            Mode::Radial => self.value - self.slope * p.distance(self.origin),
            Mode::Linear => self.value + self.slope * (p - self.origin).dot(self.rises),
            Mode::TwoD => self.pair(p).length(),
        }
    }

    /// Both values of a 2d field at `p`.
    pub fn pair(&self, p: Pos) -> Pos {
        (p - self.origin) * self.slope
    }

    /// The density this field gives `p`: its value there, and nothing past its end.
    pub fn density(&self, p: Pos) -> f32 {
        self.at(p).max(0.0)
    }

    /// The local density field: the value is the total mass in the region, the origin the average
    /// position, and it falls to nothing one cell separation from there. The average of points in
    /// a region never leaves it, so the origin needs no clamping.
    pub fn local_density<'a>(cell: Pos, packets: impl IntoIterator<Item = &'a crate::Packet>) -> Field {
        let (mut value, mut sum) = (0.0, Pos::default());
        for p in packets {
            value += p.mass;
            sum += p.position * p.mass;
        }
        let origin = if value > 0.0 { sum * (1.0 / value) } else { cell };
        Field { kind: Kind::Density, mode: Mode::Radial, value, slope: value, rises: Pos::default(), origin }
    }

    pub fn gravity(cell: Pos, physics: &Physics) -> Field {
        let up = Pos::new(0.0, -1.0);
        Field { kind: Kind::Gravity, mode: Mode::Linear, value: 0.0, slope: physics.gravity, rises: up, origin: cell }
    }

    pub fn position(cell: Pos) -> Field {
        Field { kind: Kind::Position, mode: Mode::TwoD, value: 0.0, slope: 1.0, rises: Pos::default(), origin: cell }
    }

    /// The boundary fields of cell `i`: one for each side of the play field it has no neighbour on.
    pub fn boundaries(i: usize, physics: &Physics) -> Vec<Field> {
        let space = &physics.space;
        let cell = space.spot(i);
        let (r, c) = space.place(i);
        let (least, most) = space.bounds();
        let sides = [
            (c == 0, Pos::new(-1.0, 0.0), cell.x - least.x),
            (c + 1 == space.columns as i64, Pos::new(1.0, 0.0), most.x - cell.x),
            (r == 0, Pos::new(0.0, -1.0), cell.y - least.y),
            (r + 1 == space.rows as i64, Pos::new(0.0, 1.0), most.y - cell.y),
        ];
        let field = |rises, reach: f32| Field {
            kind: Kind::Boundary,
            mode: Mode::Linear,
            value: 1.0 - reach,
            slope: 1.0,
            rises,
            origin: cell,
        };
        sides.into_iter().filter(|s| s.0).map(|(_, rises, reach)| field(rises, reach)).collect()
    }
}
