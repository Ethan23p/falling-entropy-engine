//! Velocity: a particle's directionality and its momentum.
//!
//! Directionality is a heading, clockwise from up, in `SECTOR` steps per sixth of a turn. A heading
//! is always odd, and every neighbor sits on a multiple of `SECTOR` (even), so directionality can
//! never point precisely at one neighbor: it always lies strictly between two, and those two
//! complete the origin's tripling.
//!
//! Momentum is the particle's persistence along its heading, `0..=MAX_MOMENTUM`. Gains ease off as it
//! nears the maximum, so it approaches the maximum and never reaches past it.
//!
//! For adding impulses, a velocity is a vector in axial units (see `lattice::to_axial`): `momentum`
//! times a blend of its two bracketing unit steps, scaled by `SECTOR`. Its hex length is
//! `momentum * SECTOR`.

use crate::Dir;

/// Heading steps per sixth of a turn: the resolution of directionality.
pub const SECTOR: u32 = 64;
/// Heading steps per whole turn.
pub const HEADINGS: u32 = 6 * SECTOR;
/// The maximum momentum: the maximum speed.
pub const MAX_MOMENTUM: u32 = 100;

/// Each direction's unit step in axial coordinates, in `Dir` order.
pub const AXIAL: [(i32, i32); 6] = [(0, -1), (1, -1), (1, 0), (0, 1), (-1, 1), (-1, 0)];

/// Which member of an origin's tripling a target is: the neighbor counterclockwise of the
/// heading, or the one clockwise of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Ccw,
    Cw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Velocity {
    /// Clockwise from up, odd, `0..HEADINGS`.
    pub heading: u16,
    /// `0..=MAX_MOMENTUM`.
    pub momentum: u8,
}

impl Velocity {
    /// Just off `d`, to its clockwise side or its counterclockwise side, with no momentum.
    pub fn off(d: Dir, cw: bool) -> Velocity {
        let at = d as u32 * SECTOR;
        let heading = if cw { at + 1 } else { (at + HEADINGS - 1) % HEADINGS };
        Velocity { heading: heading as u16, momentum: 0 }
    }

    /// What a fresh particle intends: down, leaning to one side by `lean_cw`.
    pub fn down(lean_cw: bool) -> Velocity {
        Velocity::off(Dir::Down, lean_cw)
    }

    fn sector(self) -> usize {
        (self.heading as u32 / SECTOR) as usize % 6
    }

    /// How far past the counterclockwise neighbor the heading leans, `1..SECTOR` (odd).
    pub fn lean(self) -> u32 {
        self.heading as u32 % SECTOR
    }

    /// The tripling's counterclockwise target.
    pub fn ccw(self) -> Dir {
        Dir::ALL[self.sector()]
    }

    /// The tripling's clockwise target.
    pub fn cw(self) -> Dir {
        Dir::ALL[(self.sector() + 1) % 6]
    }

    pub fn target(self, side: Side) -> Dir {
        match side {
            Side::Ccw => self.ccw(),
            Side::Cw => self.cw(),
        }
    }

    /// Whether the neighbor toward `d` is in this tripling, and on which side.
    pub fn side_of(self, d: Dir) -> Option<Side> {
        if d == self.ccw() {
            Some(Side::Ccw)
        } else if d == self.cw() {
            Some(Side::Cw)
        } else {
            None
        }
    }

    /// How directly the heading points at a tripling's target: `SECTOR - lean` for the
    /// counterclockwise one, `lean` for the clockwise one. Both are always above zero.
    pub fn alignment(self, side: Side) -> u32 {
        match side {
            Side::Ccw => SECTOR - self.lean(),
            Side::Cw => self.lean(),
        }
    }

    /// The vector, in axial units scaled by `SECTOR`.
    pub fn vector(self) -> (i32, i32) {
        let (a, b) = (AXIAL[self.sector()], AXIAL[(self.sector() + 1) % 6]);
        let (m, lean) = (self.momentum as i32, self.lean() as i32);
        let s = SECTOR as i32;
        (m * ((s - lean) * a.0 + lean * b.0), m * ((s - lean) * a.1 + lean * b.1))
    }

    /// The velocity of a vector (axial units, scaled by `SECTOR`). The zero vector keeps
    /// `heading`. A vector pointing precisely at a neighbor leans off it clockwise when `lean_cw`,
    /// counterclockwise otherwise. Momentum is clamped to the maximum.
    pub fn of_vector(q: i32, r: i32, heading: u16, lean_cw: bool) -> Velocity {
        for s in 0..6 {
            let (p, u) = (AXIAL[s], AXIAL[(s + 1) % 6]);
            let det = p.0 * u.1 - p.1 * u.0;
            // The vector as a * p + b * u (the basis is unimodular: det is 1 or -1).
            let a = (q * u.1 - r * u.0) * det;
            let b = (p.0 * r - p.1 * q) * det;
            if a > 0 && b >= 0 {
                let n = a + b;
                let mut h = s as u32 * SECTOR + (SECTOR as i32 * b / n) as u32;
                if h.is_multiple_of(2) {
                    h = if lean_cw { h + 1 } else { h + HEADINGS - 1 } % HEADINGS;
                }
                let momentum = ((n + SECTOR as i32 / 2) / SECTOR as i32).min(MAX_MOMENTUM as i32);
                return Velocity { heading: h as u16, momentum: momentum as u8 };
            }
        }
        Velocity { heading, momentum: 0 }
    }

    /// This velocity with an impulse added (axial units, scaled by `SECTOR`). Where the impulse
    /// raises momentum, the gain is eased by how near the maximum it already is: anything nearing
    /// the maximum meets much resistance.
    pub fn impelled(self, iq: i32, ir: i32, lean_cw: bool) -> Velocity {
        let (q, r) = self.vector();
        let raw = Velocity::of_vector(q + iq, r + ir, self.heading, lean_cw);
        let before = self.momentum as u32;
        let after = raw.momentum as u32;
        let momentum =
            if after > before { before + (after - before) * (MAX_MOMENTUM - before) / MAX_MOMENTUM } else { after };
        Velocity { momentum: momentum as u8, ..raw }
    }
}
