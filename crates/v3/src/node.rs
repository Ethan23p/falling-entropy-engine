use crate::{Contact, Id, Pos};

/// The environment of the simulation: a position on a lattice, which serves fields and directs
/// its nearest particles.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: Id,

    // Constant state.
    /// Static: a global position, constant.
    pub position: Pos,
    /// Simple, non-essential; for demonstration. 0xRRGGBB.
    pub color: u32,

    // Live state.
    pub phase: u32,
    pub fields: Vec<Field>,
    /// IDs of particles in vicinity.
    pub particles: Vec<Id>,
    /// Incoming intention of local particles, indexed by ID and phase.
    pub intentions: Vec<Intention>,
    /// Feedback for local particles, indexed by ID and phase.
    pub feedback: Vec<Feedback>,
}

/// The arbiter of physics. A node carries several, each with its own effects; field effects
/// are additive.
#[derive(Clone, Debug)]
pub struct Field {
    pub id: Id,
    pub effect: Effect,
    /// How far the field's region reaches from its node, in node spacings.
    pub reach: f32,
}

/// What a field does to what it reaches. Additive across fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effect {
    /// A push, in node spacings per phase.
    pub push: Pos,
}

/// A particle's intention as a node holds it: where the particle intends to go next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intention {
    pub particle: Id,
    pub phase: u32,
    /// Where the particle was when it published the intention.
    pub from: Pos,
    /// The intended next position.
    pub target: Pos,
}

/// A node's feedback for one particle: what lies ahead of its intention, as the node sees it.
/// The particle resolves its own move from its local nodes' feedback.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub node: Id,
    pub particle: Id,
    pub phase: u32,
    /// The barriers its path could reach.
    pub contacts: Vec<Contact>,
    /// This node's fields' effects where the particle is, added up.
    pub push: Pos,
}

impl Node {
    pub fn new(id: Id, position: Pos, color: u32) -> Node {
        Node {
            id,
            position,
            color,
            phase: 0,
            fields: Vec::new(),
            particles: Vec::new(),
            intentions: Vec::new(),
            feedback: Vec::new(),
        }
    }
}
