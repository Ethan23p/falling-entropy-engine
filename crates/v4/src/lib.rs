//! Falling Entropy Engine v4: cells are fields, and packets move between them. Two packets never
//! meet: a packet meets a density field, which each cell publishes for the packets in its region.
//!
//! The authority is Ethan's tldraw board (Ideation > Falling Entropy Engine v4) and the ideation
//! section of the Logseq page [[Falling Entropy Engine]]; names here are the board's.
//!
//! - `physics`: the controller. Space (the lattice, the play field's shape) and the constants.
//! - `field`: the terrain. A value, a slope and an origin, read by its mode.
//! - `packet`: the physics bodies, and how one resolves its cells' feedback into its next place.
//! - `cell`: the environment, and its update, worked out from itself and its neighbours alone.
//! - `universe`: every cell, and which ones are neighbours.
//!
//! A packet publishes where it means to go; the cells around it answer with the hard constraints on
//! the way there and the impulses their fields impose; the packet decides.
//!
//! Every write is a self-write: a cell affects a neighbour only through state the neighbour reads.

mod cell;
mod field;
mod packet;
mod physics;
mod pos;
mod universe;

pub use cell::{Cell, Constraint, Feedback, Impulse, Obstruction, STEPS, Step};
pub use field::{Field, Kind, Mode};
pub use packet::{Locale, Packet};
pub use physics::{Constants, Lattice, Physics, ROW, Space};
pub use pos::Pos;
pub use universe::Universe;
