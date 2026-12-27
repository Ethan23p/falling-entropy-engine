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
    pub moved: Vec<Packet>,
}

impl Cell {
    pub fn density(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Density).expect("every cell has a density field")
    }
}

/// What a cell tells one packet: every obstruction it finds on the packet's trajectory, and every
/// impulse. Packets have no identity: the entry carries the published state it answers, and the
/// packet in that state takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub packet: Packet,
    pub constraints: Vec<Constraint>,
    pub impulses: Vec<Impulse>,
}

/// A hard constraint: the point where a field starts to constrain, and the direction from there
/// toward the field's origin, which is the way in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub obstruction: Obstruction,
    pub point: Pos,
    pub toward: Pos,
    /// How far along the trajectory the point is, 0 to 1.
    pub along: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstruction {
    /// The play field's boundary.
    Boundary,
    /// The density field of this cell.
    Density(usize),
}

/// A change of velocity a field asks for. Every cell signals the same gravity: the packet counts
/// one kind of impulse once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub kind: Kind,
    pub velocity: Pos,
}
