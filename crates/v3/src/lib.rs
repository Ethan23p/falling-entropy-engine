//! Falling Entropy Engine v3: the grid and sub-cell model. Cells on a lattice hold all the state;
//! packets, loose packages of data, keep sub-cell positions (`grid`). Scenes are its toy cases
//! (`scene`); `lattice` is the arithmetic of the lattice.
//!
//! The vocabulary is the design doc's (Logseq [[Falling Entropy Engine]]). Every write is a
//! self-write: an entity affects a neighbour only through state the neighbour reads, and reads only
//! published state.

pub mod grid;
pub mod lattice;
mod pos;
pub mod scene;

pub use pos::Pos;
