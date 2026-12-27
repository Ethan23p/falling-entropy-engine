//! Cells, the environment: what one holds and publishes. Its update is in `universe`, where the
//! neighbours it reads are.

use crate::{Field, Kind, Packet, Pos};

/// The steps of a cell's update, in order. Each publishes its own part of the cell, so a cell reads
/// the same thing whether or not a neighbour is a step ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Update the packets in the region from their feedback, and publish them.
    Packets,
    /// Cache the packets that ended in the region, a neighbour's included.
    Cache,
    /// Publish new feedback for each packet in the cell's field.
    Feedback,
    /// Update the cell's fields.
    Fields,
}

pub const STEPS: [Step; 4] = [Step::Packets, Step::Cache, Step::Feedback, Step::Fields];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Constant.
    pub position: Pos,
    pub phase: u32,
    /// The next step of its update.
    pub step: usize,
    pub fields: Vec<Field>,
    /// The packets in its region.
    pub cached: Vec<Packet>,
    /// Published feedback, one entry per packet in the cell's field.
    pub feedback: Vec<Feedback>,
    /// The packets it just updated, where they ended up: read by the cells that cache them.
    pub moved: Vec<Moved>,
    /// What the cached packets pressed into, on the way here.
    pub presses: Vec<Press>,
    /// Momentum the cell's density field still owes the packets in its region.
    pub owed: Pos,
    pub ledger: Ledger,
}

impl Cell {
    pub fn density(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Density).expect("every cell has a density field")
    }
}

/// What a cell tells one packet. Packets have no identity: the entry carries the published state it
/// answers, and the packet in that state takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub packet: Packet,
    /// Every hard constraint the cell finds on the packet's trajectory.
    pub constraints: Vec<Constraint>,
    pub impulses: Vec<Impulse>,
}

/// A hard constraint: what is in the way, where along the trajectory it starts to hold, and the
/// direction from there toward the obstruction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub obstruction: Obstruction,
    pub point: Pos,
    pub toward: Pos,
    /// How far along the trajectory the point is, 0 to 1.
    pub along: f32,
    /// The mass the obstruction stands for, and how that mass is moving: what the packet meets.
    /// The boundary is infinitely heavy and still.
    pub mass: f32,
    pub velocity: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstruction {
    /// The play field's boundary.
    Boundary,
    /// The density field of this cell.
    Density(usize),
}

/// An impulse: a momentum, which has a magnitude and a directionality.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub source: Source,
    pub momentum: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Gravity,
    /// The cell's density field, easing a packet out of an over-dense spot.
    Density,
    /// What other packets pressed into the cell's density field, passed on to the packets it
    /// stands for.
    Pressed,
}

/// Momentum a packet pressed into the density field of `cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub cell: usize,
    pub momentum: Pos,
}

/// A packet a cell just updated, and what it pressed into.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub packet: Packet,
    pub presses: Vec<Press>,
}

/// A cell's momentum books, so that every bit of momentum is accounted for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// Granted by gravity.
    pub granted: Pos,
    /// Burned into packets' energy.
    pub burned: Pos,
    /// Taken by the play field's boundary.
    pub absorbed: Pos,
    /// Carried off by packets a full cell couldn't cache.
    pub destroyed: Pos,
    /// How many of those there were.
    pub lost: u32,
}

impl Ledger {
    pub fn add(&mut self, o: &Ledger) {
        self.granted += o.granted;
        self.burned += o.burned;
        self.absorbed += o.absorbed;
        self.destroyed += o.destroyed;
        self.lost += o.lost;
    }
}
