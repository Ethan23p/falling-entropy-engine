//! The capabilities, one function each, so a node's or particle's update is a sequence of them:
//! - node: check local phases, then sleep, or update: mutate fields, resolve local particles'
//!   state & publish feedback, advance phase;
//! - particle: check local phases, then sleep, or update: mutate state & move, find & publish new
//!   nodes within vicinity, publish new intention, advance local phase.
//!
//! [`trace`] runs them over a few phases, each entity as its own process, and records every
//! operation with the state after it.

use crate::{Contact, Feedback, Pos, Sim};

/// One capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    CheckLocalPhases,
    Sleep,
    MutateFields,
    ResolveParticles,
    AdvancePhase,
    MutateStateAndMove,
    FindVicinity,
    PublishIntention,
    AdvanceLocalPhase,
}

impl Capability {
    pub const ALL: [Capability; 9] = [
        Capability::CheckLocalPhases,
        Capability::Sleep,
        Capability::MutateFields,
        Capability::ResolveParticles,
        Capability::AdvancePhase,
        Capability::MutateStateAndMove,
        Capability::FindVicinity,
        Capability::PublishIntention,
        Capability::AdvanceLocalPhase,
    ];
}

/// The entity running an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    Node(usize),
    Particle(usize),
}

/// One operation: a capability run by an entity at its phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub capability: Capability,
    pub entity: Entity,
    pub phase: u32,
}

impl Sim {
    /// Node: read each locally active field and aggregate their influences (field effects are
    /// additive), then publish the mutated fields. Returns the aggregate. Physics is deferred, so
    /// the fields hold still.
    pub fn mutate_fields(&mut self, published: &Sim, node: usize) -> Pos {
        published.nodes[node]
            .fields
            .iter()
            .fold(Pos::new(0.0, 0.0), |t, f| Pos::new(t.x + f.effect.push.x, t.y + f.effect.push.y))
    }

    /// Node: find each local particle and read its state, then resolve: for each, what lies ahead
    /// of its intention (the barriers this node reads that its path could reach) and this node's
    /// fields' effects where it is. Publishes that as feedback for local particles.
    pub fn resolve_particles(&mut self, published: &Sim, node: usize) {
        self.observe(published, node);
        self.publish_feedback(node);
    }

    /// Node: from the intentions it observed, publish feedback for each local particle.
    pub fn publish_feedback(&mut self, node: usize) {
        let edges = self.physics.edges();
        self.publish_feedback_with(&edges, node);
    }

    /// [`Sim::publish_feedback`] against barrier sides already listed.
    pub fn publish_feedback_with(&mut self, edges: &[crate::Edge], node: usize) {
        let n = &self.nodes[node];
        let feedback = n
            .intentions
            .iter()
            .map(|i| {
                let push = n
                    .fields
                    .iter()
                    .filter(|f| n.position.distance(i.from) <= f.reach)
                    .fold(Pos::new(0.0, 0.0), |t, f| t + f.effect.push);
                Feedback {
                    node: n.id,
                    particle: i.particle,
                    phase: i.phase,
                    contacts: self.physics.ahead_of(edges, n.position, i.from, i.target + push),
                    push,
                }
            })
            .collect();
        self.nodes[node].feedback = feedback;
    }

    /// Node: advance phase (self).
    pub fn advance_phase(&mut self, node: usize) {
        self.nodes[node].phase += 1;
    }

    /// Particle: aggregate feedback from local nodes at its phase and resolve it: add up the
    /// fields' pushes, put every reported barrier together, and travel, deflecting off them. Then
    /// evolve state (age).
    pub fn mutate_state_and_move(&mut self, published: &Sim, particle: usize) {
        let feedback = published.feedback_for(particle);
        let (path, heading) = published.resolve_move(particle, &feedback);
        let p = &mut self.particles[particle];
        p.feedback = feedback;
        p.position = *path.last().expect("a path");
        p.heading = heading;
        p.age += 1;
    }

    /// The feedback a particle's local nodes have published for it at its phase.
    pub fn feedback_for(&self, particle: usize) -> Vec<Feedback> {
        let p = &self.particles[particle];
        p.nodes
            .iter()
            .filter_map(|id| self.node_index(*id))
            .flat_map(|n| self.nodes[n].feedback.iter().filter(|f| f.particle == p.id && f.phase == p.phase))
            .cloned()
            .collect()
    }

    /// Where a particle travels on this feedback: its path and its heading after.
    pub fn resolve_move(&self, particle: usize, feedback: &[Feedback]) -> (Vec<Pos>, Pos) {
        let p = &self.particles[particle];
        let push = feedback.iter().fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
        let contacts: Vec<Contact> = feedback.iter().flat_map(|f| f.contacts.iter().copied()).collect();
        self.physics.walk(p.position, p.intention - p.position + push, p.heading, &contacts)
    }

    /// The path a particle will take, once its local nodes are ready.
    pub fn plan(&self, particle: usize) -> Option<Vec<Pos>> {
        self.particle_may_update(particle).then(|| self.resolve_move(particle, &self.feedback_for(particle)).0)
    }

    /// Particle: find & publish new nodes within vicinity: the nodes nearest its intended next
    /// position.
    pub fn find_vicinity(&mut self, particle: usize) {
        let p = &self.particles[particle];
        let intent = self.physics.intend(p.position, p.heading);
        let ids = self.locale(intent).into_iter().map(|i| self.nodes[i].id).collect();
        self.particles[particle].nodes = ids;
    }

    /// Particle: publish new intention, following from where local nodes' influence left it.
    pub fn publish_intention(&mut self, particle: usize) {
        let p = &mut self.particles[particle];
        p.intention = self.physics.intend(p.position, p.heading);
    }

    /// Particle: advance local phase.
    pub fn advance_local_phase(&mut self, particle: usize) {
        self.particles[particle].phase += 1;
    }
}

/// Every node and particle is its own process: each pass, every entity with work left tries to
/// run, in an order shuffled per pass. It checks its local phases, then sleeps or updates,
/// reading what has been published so far and writing only itself. Runs until every entity has
/// done `phases` phases past the lowest phase at the start (nodes keep running while particles
/// still need them). Records every operation with the whole state after it.
pub fn trace(start: &Sim, phases: u32) -> Vec<(Op, Sim)> {
    let base = start.nodes.iter().map(|n| n.phase).chain(start.particles.iter().map(|p| p.phase)).min().unwrap_or(0);
    let end = base + phases;
    let mut sim = start.clone();
    let mut ops = Vec::new();
    for pass in 0..64u64 {
        let particles_left = sim.particles.iter().any(|p| p.phase < end);
        if !particles_left && sim.nodes.iter().all(|n| n.phase >= end) {
            break;
        }
        let mut order: Vec<Entity> = (0..sim.nodes.len())
            .filter(|&i| particles_left || sim.nodes[i].phase < end)
            .map(Entity::Node)
            .chain((0..sim.particles.len()).filter(|&j| sim.particles[j].phase < end).map(Entity::Particle))
            .collect();
        order.sort_by_key(|e| {
            let k = match e {
                Entity::Node(i) => *i as u64,
                Entity::Particle(j) => 1000 + *j as u64,
            };
            mix(start.seed ^ mix(pass << 16 | k))
        });
        for entity in order {
            let published = sim.clone();
            let phase = match entity {
                Entity::Node(i) => sim.nodes[i].phase,
                Entity::Particle(j) => sim.particles[j].phase,
            };
            let mut record = |sim: &Sim, capability| ops.push((Op { capability, entity, phase }, sim.clone()));
            record(&sim, Capability::CheckLocalPhases);
            match entity {
                Entity::Node(i) if published.node_may_update(i) => {
                    sim.mutate_fields(&published, i);
                    record(&sim, Capability::MutateFields);
                    sim.resolve_particles(&published, i);
                    record(&sim, Capability::ResolveParticles);
                    sim.advance_phase(i);
                    record(&sim, Capability::AdvancePhase);
                }
                Entity::Particle(j) if published.particle_may_update(j) => {
                    sim.mutate_state_and_move(&published, j);
                    record(&sim, Capability::MutateStateAndMove);
                    sim.find_vicinity(j);
                    record(&sim, Capability::FindVicinity);
                    sim.publish_intention(j);
                    record(&sim, Capability::PublishIntention);
                    sim.advance_local_phase(j);
                    record(&sim, Capability::AdvanceLocalPhase);
                }
                _ => record(&sim, Capability::Sleep),
            }
        }
    }
    ops
}

pub(crate) fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
