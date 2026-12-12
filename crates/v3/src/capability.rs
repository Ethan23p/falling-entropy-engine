//! The capabilities, one function each, so a node's or particle's update is a sequence of them:
//! - node: check local phases, then sleep, or update: mutate fields, resolve local particles'
//!   state & publish feedback, advance phase;
//! - particle: check local phases, then sleep, or update: mutate state & move, find & publish new
//!   nodes within vicinity, publish new intention, advance local phase.
//!
//! [`trace`] runs them over a few phases and records every operation with the state after it.

use crate::{Feedback, Pos, Sim};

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

    /// Node: find each local particle and read its state, aggregate their intentions, resolve them
    /// (interactions, violations), and publish feedback for local particles.
    pub fn resolve_particles(&mut self, published: &Sim, node: usize) {
        self.observe(published, node);
        let n = &self.nodes[node];
        let feedback = n
            .intentions
            .iter()
            .map(|i| Feedback {
                node: n.id,
                particle: i.particle,
                phase: i.phase,
                position: self.physics.resolve(i.target),
            })
            .collect();
        self.nodes[node].feedback = feedback;
    }

    /// Node: advance phase (self).
    pub fn advance_phase(&mut self, node: usize) {
        self.nodes[node].phase += 1;
    }

    /// Particle: aggregate feedback from local nodes at its phase, resolve it, mutate and evolve
    /// state (age), change position.
    pub fn mutate_state_and_move(&mut self, published: &Sim, particle: usize) {
        let p = &self.particles[particle];
        let feedback: Vec<Feedback> = p
            .nodes
            .iter()
            .filter_map(|id| published.node_index(*id))
            .flat_map(|n| published.nodes[n].feedback.iter().filter(|f| f.particle == p.id && f.phase == p.phase))
            .copied()
            .collect();
        let p = &mut self.particles[particle];
        p.feedback = feedback;
        if let Some(to) = combine(&p.feedback) {
            p.position = to;
        }
        p.age += 1;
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

/// Proposals combine: the mean of the proposed positions.
pub(crate) fn combine(feedback: &[Feedback]) -> Option<Pos> {
    if feedback.is_empty() {
        return None;
    }
    let n = feedback.len() as f32;
    let (x, y) = feedback.iter().fold((0.0, 0.0), |(x, y), f| (x + f.position.x, y + f.position.y));
    Some(Pos::new(x / n, y / n))
}

/// Runs every node, then every particle, round after round, until each has done `phases` phases
/// past the lowest phase at the start. Each entity reads the state published before its round's
/// half and writes only itself. Records every operation with the whole state after it.
pub fn trace(start: &Sim, phases: u32) -> Vec<(Op, Sim)> {
    let base = start.nodes.iter().map(|n| n.phase).chain(start.particles.iter().map(|p| p.phase)).min().unwrap_or(0);
    let end = base + phases;
    let mut sim = start.clone();
    let mut ops = Vec::new();
    for _round in 0..64 {
        let done = sim.nodes.iter().all(|n| n.phase >= end) && sim.particles.iter().all(|p| p.phase >= end);
        if done {
            break;
        }
        let published = sim.clone();
        for i in 0..sim.nodes.len() {
            let phase = sim.nodes[i].phase;
            if phase >= end {
                continue;
            }
            let mut record = |sim: &Sim, capability| {
                ops.push((Op { capability, entity: Entity::Node(i), phase }, sim.clone()));
            };
            record(&sim, Capability::CheckLocalPhases);
            if !published.node_may_update(i) {
                record(&sim, Capability::Sleep);
                continue;
            }
            sim.mutate_fields(&published, i);
            record(&sim, Capability::MutateFields);
            sim.resolve_particles(&published, i);
            record(&sim, Capability::ResolveParticles);
            sim.advance_phase(i);
            record(&sim, Capability::AdvancePhase);
        }
        let published = sim.clone();
        for j in 0..sim.particles.len() {
            let phase = sim.particles[j].phase;
            if phase >= end {
                continue;
            }
            let mut record = |sim: &Sim, capability| {
                ops.push((Op { capability, entity: Entity::Particle(j), phase }, sim.clone()));
            };
            record(&sim, Capability::CheckLocalPhases);
            if !published.particle_may_update(j) {
                record(&sim, Capability::Sleep);
                continue;
            }
            sim.mutate_state_and_move(&published, j);
            record(&sim, Capability::MutateStateAndMove);
            sim.find_vicinity(j);
            record(&sim, Capability::FindVicinity);
            sim.publish_intention(j);
            record(&sim, Capability::PublishIntention);
            sim.advance_local_phase(j);
            record(&sim, Capability::AdvanceLocalPhase);
        }
    }
    ops
}
