//! Falling Entropy Engine v3, the conceptual model: a sim of nodes and particles.
//!
//! The vocabulary is the design doc's (Logseq [[Falling Entropy Engine]], Conceptual Model):
//! - **sim** represents the simulation (this universe); **physics** is its set of deterministic,
//!   universal rules ([`Sim`], [`Physics`]).
//! - **Node**: the environment of the simulation, a position on a lattice ([`Node`]).
//! - **Particle**: the things of the simulation ([`Particle`]).
//! - **field**: the arbiter of physics, carried by a node ([`Field`]).
//! - Everything has a UUID and a derived pronounceable ID ([`Id`]).
//!
//! A node or particle holds state *from* other entities only by observing (reading) their
//! published state at the beginning of its own turn; nothing writes into another entity.

mod capability;
mod id;
mod node;
mod particle;
mod physics;
mod pos;
pub mod render;
mod sim;
mod update;

pub use capability::{Capability, Entity, Op, trace};
pub use id::{Id, Kind};
pub use node::{Effect, Feedback, Field, Intention, Node};
pub use particle::Particle;
pub use physics::{Arrangement, Barrier, Bounds, Contact, Physics};
pub use pos::Pos;
pub use sim::Sim;
pub use update::Step;

#[cfg(test)]
mod tests;
