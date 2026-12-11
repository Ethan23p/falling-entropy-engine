use crate::{Feedback, Id, Pos};

/// The things of the simulation: individual physics bodies, free-floating relative to the nodes.
/// A particle finally decides and reports its own position, and selects its own local nodes.
#[derive(Clone, Debug)]
pub struct Particle {
    pub id: Id,

    // Live state.
    /// Local/relative (or global for simplicity): global here.
    pub position: Pos,
    /// Simple, for demonstration. 0xRRGGBB.
    pub color: u32,
    pub phase: u32,
    /// Nodes within vicinity: its locale, the nodes closest to its intent.
    pub nodes: Vec<Id>,
    /// Feedback from local nodes.
    pub feedback: Vec<Feedback>,
    /// The intended next position.
    pub intention: Pos,
    /// The step it keeps intending, in node spacings per phase.
    pub heading: Pos,
    /// Phases lived: the natural process the zoo's particles track (evolve state).
    pub age: u32,
}

impl Particle {
    pub fn new(id: Id, position: Pos, color: u32, heading: Pos) -> Particle {
        let intention = Pos::new(position.x + heading.x, position.y + heading.y);
        Particle { id, position, color, phase: 0, nodes: Vec::new(), feedback: Vec::new(), intention, heading, age: 0 }
    }
}
