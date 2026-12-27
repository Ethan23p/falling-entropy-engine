//! Falling Entropy Engine v4: cells are fields, and packets move between them. Two packets never
//! meet: a packet meets a density field, which each cell publishes for the packets in its region.
//!
//! The authority is Ethan's tldraw board (Ideation > Falling Entropy Engine v4) and the ideation
//! section of the Logseq page [[Falling Entropy Engine]]; names here are the board's.
//!
//! - `physics`: the controller. Space (the lattice, the play field's shape) and the constants.
//! - `field`: the terrain. A value, a slope and an origin, read by its mode.
//! - `packet`: the physics bodies, and how one resolves its cells' feedback into its next place.
//! - `cell`: the environment, and the steps of its update.
//! - `universe`: every cell, and the phase check that lets them update in any order.
//!
//! One rule moves everything: a packet is drawn to the place around it with the least loss, which is
//! the local density there plus its own mass times the height, and it keeps the velocity that gives it.
//!
//! Every write is a self-write: a cell affects a neighbour only through state the neighbour reads.

mod cell;
mod field;
mod packet;
mod physics;
mod pos;
mod universe;

pub use cell::{Cell, Feedback, STEPS, Step};
pub use field::{Field, Kind, Mode};
pub use packet::Packet;
pub use physics::{Lattice, Physics, ROW, Space};
pub use pos::Pos;
pub use universe::Universe;
