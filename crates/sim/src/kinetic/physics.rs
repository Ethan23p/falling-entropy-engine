//! The physics distribution for kinetic Margolus blocks: material constants, which transfers are
//! viable, and what a physical move does to a particle and the energy around it. Data and pure
//! functions only; a cell's state changes only in its own update (`update`).
//!
//! Energy is counted in half units, so kinetic energy (½·m·|v|²) is the integer `m * momentum²`.
//! A cell's free-flowing energy is counted in the same units.

use super::State;
use super::velocity::{AXIAL, SECTOR, Velocity};
use crate::{Dir, Material};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Physics {
    /// Gravity's impulse per unit of mass, in momentum, on a move straight down (or, taken away,
    /// straight up). A diagonal move is half as vertical, so half as much.
    pub gravity: u32,
    /// The share of momentum a physical interaction keeps, in 256ths. The rest is drag, and its
    /// energy becomes free-flowing energy in the origin and the target.
    pub drag: u32,
    /// Each material's mass, indexed by `Material as usize`.
    pub mass: [u32; 6],
}

impl Default for Physics {
    fn default() -> Self {
        let mut mass = [0; 6];
        // The doc's constants: 0 vacuum, 1 air, 2 water, 3 sand, 4 slate, 5 bedrock.
        for (m, v) in [
            (Material::Vacuum, 0),
            (Material::Air, 1),
            (Material::Water, 2),
            (Material::Sand, 3),
            (Material::Slate, 4),
            (Material::Bedrock, 5),
        ] {
            mass[m as usize] = v;
        }
        Physics { gravity: 3, drag: 230, mass }
    }
}

/// What a physical move does: what the origin holds after, the particle as it arrives, and the
/// free-flowing energy each side gains.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub left: State,
    pub arrived: Velocity,
    pub origin_gain: u32,
    pub target_gain: u32,
}

impl Physics {
    pub fn mass(&self, m: Material) -> u32 {
        self.mass[m as usize].min(16)
    }

    /// A particle's kinetic energy, in half units.
    pub fn kinetic(&self, m: Material, v: Velocity) -> u32 {
        if m.moves() { self.mass(m) * v.momentum as u32 * v.momentum as u32 } else { 0 }
    }

    /// Whether a cell holding `holding` has capacity: its mass is below 2 and it isn't static.
    pub fn has_capacity(&self, holding: Material) -> bool {
        !holding.is_static() && self.mass(holding) < 2
    }

    /// Whether a particle of `m` can transfer into a cell holding `holding`. So far: a substantial
    /// particle into any cell with capacity (the air it displaces becomes energy in the origin), and
    /// air into vacuum (the origin spawns an identical air).
    pub fn transfers(&self, m: Material, holding: Material) -> bool {
        m.moves() && self.has_capacity(holding) && (m.is_substantial() || holding == Material::Vacuum)
    }

    /// A physical move of `origin`'s particle toward `d`, into `target`. Gravity adds `mass * g` to
    /// the downward velocity on a move down and takes it away on a move up (half on a diagonal), then
    /// drag takes its share of momentum; the energy drag removes is split between origin and target.
    /// An air particle displaced from the target becomes energy in the origin. `lean_cw` breaks a
    /// heading that lands precisely on a neighbor.
    pub fn moved(&self, origin: &State, d: Dir, target: &State, lean_cw: bool) -> Move {
        let m = origin.material;
        // Half-cells of downward travel: 2 straight down, 1 on a diagonal down, negative going up.
        let down = match d {
            Dir::Down => 2,
            Dir::DownLeft | Dir::DownRight => 1,
            Dir::UpLeft | Dir::UpRight => -1,
            Dir::Up => -2,
        };
        let impulse = (self.gravity.min(64) * self.mass(m)) as i32 * SECTOR as i32 * down / 2;
        let (dq, dr) = AXIAL[Dir::Down as usize];
        let fallen = origin.velocity.impelled(dq * impulse, dr * impulse, lean_cw);
        let kept = fallen.momentum as u32 * self.drag.min(256) / 256;
        let arrived = Velocity { momentum: kept as u8, ..fallen };
        let lost = self.kinetic(m, fallen) - self.kinetic(m, arrived);
        let displaced = if target.material == Material::Air { self.kinetic(Material::Air, target.velocity) } else { 0 };
        let left = if m == Material::Air && target.material == Material::Vacuum {
            // Air into vacuum: an identical air spawns in the origin.
            State { proposal: None, ..*origin }
        } else {
            State { material: Material::Vacuum, velocity: Velocity::down(lean_cw), proposal: None, ..*origin }
        };
        Move { left, arrived, origin_gain: lost / 2 + displaced, target_gain: lost - lost / 2 }
    }
}
