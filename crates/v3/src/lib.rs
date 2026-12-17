//! Falling Entropy Engine v3, the conceptual model: nodes on a lattice, and particles as headless
//! packets held in the perception of the nodes nearest them.
//!
//! The vocabulary is the design doc's (Logseq [[Falling Entropy Engine]], Conceptual Model):
//! - **physics** is the universe's set of deterministic, universal rules ([`Physics`]).
//! - **Node**: the environment of the simulation, a position on a lattice ([`packet::Node`]).
//! - **Particle**: the things of the simulation, as packets: values with no identity
//!   ([`packet::Packet`]).
//! - **field**: the arbiter of physics, carried by a node ([`packet::Field`]).
//! - **Capabilities**: the functions the entities run ([`Capability`], [`trace`]).
//!
//! A node or packet holds state *from* other entities only by observing (reading) their
//! published state at the beginning of its own turn; nothing writes into another entity.

mod capability;
pub mod colour;
pub mod grid;
pub mod lattice;
pub mod packet;
mod physics;
pub mod play;
mod pos;
pub mod render;
pub mod scene;
pub mod toy;

pub use capability::{Capability, Entity, Moment, Op, trace};
pub use packet::heading;
pub use physics::{Arrangement, Barrier, Contact, Edge, Physics, Polygon, ROW};
pub use pos::Pos;

#[cfg(test)]
mod tests;
