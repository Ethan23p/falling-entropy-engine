//! Fields, the terrain: a cell is coupled to any number of them, and everything a cell tells a packet comes
//! from reading them.

use crate::{Constants, Pos};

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
    /// Rises upward, the same everywhere; packets are pulled down its slope.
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
    /// From the center of the field's cell.
    pub origin: Pos,
}

impl Field {
    /// The same field, read from somewhere its cell is `by` away.
    pub fn shifted(self, by: Pos) -> Field {
        Field { origin: self.origin + by, ..self }
    }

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

    /// The density field: the value is the total mass in the region, the origin the average
    /// position, and it falls through 0 one cell separation from there and on below. Like any
    /// field it is a gradient, with no reach. Its origin stays within the cell's region; that is
    /// a choice about this field's origin, not a rule about fields.
    pub fn local_density<'a>(packets: impl IntoIterator<Item = &'a crate::Packet>) -> Field {
        let (mut value, mut sum) = (0.0, Pos::default());
        for p in packets {
            value += p.mass;
            sum += p.position * p.mass;
        }
        let origin = if value > 0.0 { sum * (1.0 / value) } else { Pos::default() };
        Field { kind: Kind::Density, mode: Mode::Radial, value, slope: value, rises: Pos::default(), origin }
    }

    /// A density field that a packet of this mass at `p` is part of, as it is without that packet.
    pub fn without(self, mass: f32, p: Pos) -> Field {
        let value = self.value - mass;
        if value < 1e-3 {
            return Field { value: 0.0, slope: 0.0, ..self };
        }
        Field { value, slope: value, origin: (self.origin * self.value - p * mass) * (1.0 / value), ..self }
    }

    /// A density field with one more packet in it, of this mass at `p`.
    pub fn with(self, mass: f32, p: Pos) -> Field {
        let value = self.value + mass;
        Field { value, slope: value, origin: (self.origin * self.value + p * mass) * (1.0 / value), ..self }
    }

    pub fn gravity(constants: &Constants) -> Field {
        let up = Pos::new(0.0, -1.0);
        Field {
            kind: Kind::Gravity,
            mode: Mode::Linear,
            value: 0.0,
            slope: constants.gravity,
            rises: up,
            origin: Pos::default(),
        }
    }

    pub fn position() -> Field {
        Field {
            kind: Kind::Position,
            mode: Mode::TwoD,
            value: 0.0,
            slope: 1.0,
            rises: Pos::default(),
            origin: Pos::default(),
        }
    }

    /// The boundary field of a cell's side where a neighbour is missing, `out` being the way there:
    /// it reaches 1 at that side.
    pub fn boundary(out: Pos) -> Field {
        Field { kind: Kind::Boundary, mode: Mode::Linear, value: 0.5, slope: 1.0, rises: out, origin: Pos::default() }
    }
}
