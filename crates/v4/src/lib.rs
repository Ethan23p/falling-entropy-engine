//! Falling Entropy Engine v4: cells are fields, and packets move between them. Two packets never
//! meet: a packet meets a density field, which each cell publishes for the packets in its region.
//!
//! The authority is Ethan's tldraw board (Ideation > Falling Entropy Engine v4) and the ideation
//! section of the Logseq page [[Falling Entropy Engine]]; names here are the board's.
//!
//! - `physics`: the controller. Space (the lattice, the play field's shape) and the constants.
//! - `field`: the terrain. A value, a slope and an origin, read by its mode.
//! - `solid`: what no packet gets into, out of straight edges at any angle.
//! - `packet`: the physics bodies: their state.
//! - `cone`: the mask a cell gives a packet, and the packet's cone of potentialities.
//! - `movement`: how a packet moves, by its cone with the masks over it.
//! - `cell`: the environment, and its update, worked out from itself and its neighbours alone.
//! - `strays`: how over-dense cells ease packets out, which isn't on the board: natives, strays, nudges, scores.
//! - `universe`: every cell, and which ones are neighbours.
//! - `map`: the whole of it positioned on the play field, for looking at from outside.
//! - `overlap`: which packets overlap, by position, for whoever looks from outside.
//!
//! A packet publishes where it means to go; the cells around it each answer with a mask: the hard
//! constraints that end it and the fields laid over it; the packet decides.
//!
//! No cell knows where it sits: a position is what a cell's position field reads, and a
//! neighbour's field reads the same point apart by the way between the two cells.
//!
//! Every write is a self-write: a cell affects a neighbour only through state the neighbour reads.

mod cell;
mod cone;
mod density;
mod field;
mod map;
mod movement;
mod overlap;
mod packet;
mod physics;
mod pos;
mod slate;
mod solid;
mod strays;
mod universe;

pub use cell::{Body, Cell, Constraint, Feedback, Impulse, Neighbour, Obstruction, STEPS, Step};
pub use cone::{Laid, Mask, Ray, Region};
pub use field::{Field, Kind, Mode};
pub use map::{Map, Placed};
pub use movement::Path;
pub use overlap::{Overlap, overlaps};
pub use packet::{Bounce, Impact, Locale, Outcome, Packet};
pub use physics::{Constants, Lattice, Physics, ROW, Space};
pub use pos::Pos;
pub use slate::{dot, strokes};
pub use solid::Solid;
pub use strays::{MOST_STRAY, Senses};
pub use universe::Universe;
