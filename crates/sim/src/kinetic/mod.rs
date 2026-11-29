//! v02: kinetic Margolus blocks. A CPU reference built beside v01's contracts, which the app and the
//! shaders still run, until it replaces them.
//!
//! An origin's velocity picks the two neighbors it points at most directly; with the origin they form
//! a tripling, three cells that all read one another. The targets author proposals, the origin
//! publishes its seed, and each member derives the outcome independently (`update`).
//!
//! | Doc | Module |
//! |---|---|
//! | Velocity: directionality, momentum; Tripling | `velocity` |
//! | Cell: phase, live particle, live proposal, seed, published state | `State`, `world` |
//! | Material constants, gravity, movement, drag, mass interactions | `physics` |
//! | Update cycle | `update` |
//! | Energy, by cause | `ledger` |

pub mod ledger;
pub mod physics;
pub mod update;
pub mod velocity;
mod world;

#[cfg(test)]
mod report;
#[cfg(test)]
mod tests;

pub use ledger::Ledger;
pub use physics::{Deflection, Move, Physics};
pub use update::{Report, Verdict, choice, next};
pub use velocity::{Side, Velocity};
pub use world::World;

use crate::{Dir, Material};

pub(crate) const SALT_EVALUATE: u32 = 0x51;
pub(crate) const SALT_PROPOSE: u32 = 0x52;
pub(crate) const SALT_LEAN: u32 = 0x53;
pub(crate) const SALT_SEED: u32 = 0x54;
pub(crate) const SALT_LISTEN: u32 = 0x55;

/// A cell's published state: its live particle (vacuum when it holds nothing), its free-flowing
/// energy, its seed, and the proposal it authored as target, naming the direction of its origin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub material: Material,
    pub velocity: Velocity,
    /// Free-flowing energy, in half units (see `physics`).
    pub energy: u32,
    pub seed: u32,
    pub proposal: Option<Dir>,
}

impl State {
    /// What outside the lattice reads as.
    pub const BEDROCK: State = State {
        material: Material::Bedrock,
        velocity: Velocity { heading: 1, momentum: 0 },
        energy: 0,
        seed: 0,
        proposal: None,
    };
}
