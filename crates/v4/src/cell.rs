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

/// What a cell tells one packet: its fields, as they are for that packet. Its density field leaves
/// the packet's own mass out. Packets have no identity: the entry carries the published state it
/// answers, and the packet in that state takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub packet: Packet,
    pub fields: Vec<Field>,
}
