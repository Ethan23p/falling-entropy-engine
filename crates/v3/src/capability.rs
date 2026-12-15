//! The capabilities, one function each, so the packet pass is a sequence of them:
//! - node: check local phases, then sleep, or update: resolve local particles' state & publish
//!   feedback, mutate fields (its mix, and its colour as render takes it), advance phase;
//! - particle (a packet): check local phases, then sleep, or update: mutate state & move, publish
//!   new intention (its claim: the nodes nearest it are its new vicinity), advance local phase;
//! - node: find local particles: keep the stepped packets that claim it.
//!
//! A packet doesn't find its nodes: its claim is enough, and the nodes find it. Each function is
//! the very piece [`World::pass`] runs.
//!
//! [`trace`] runs them pass by pass, every entity in turn, and records every operation with the
//! state after it. Packets have no identity: the trace follows each one as an observer would,
//! by where its step takes it.

use crate::packet::{Packet, Stepped, World};

/// One capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    CheckLocalPhases,
    Sleep,
    ResolveParticles,
    MutateFields,
    AdvancePhase,
    MutateStateAndMove,
    PublishIntention,
    AdvanceLocalPhase,
    FindLocalParticles,
}

impl Capability {
    pub const ALL: [Capability; 9] = [
        Capability::CheckLocalPhases,
        Capability::Sleep,
        Capability::ResolveParticles,
        Capability::MutateFields,
        Capability::AdvancePhase,
        Capability::MutateStateAndMove,
        Capability::PublishIntention,
        Capability::AdvanceLocalPhase,
        Capability::FindLocalParticles,
    ];

    /// Who runs it: (nodes, particles).
    pub fn users(self) -> (bool, bool) {
        match self {
            Capability::CheckLocalPhases | Capability::Sleep => (true, true),
            Capability::ResolveParticles
            | Capability::MutateFields
            | Capability::AdvancePhase
            | Capability::FindLocalParticles => (true, false),
            _ => (false, true),
        }
    }
}

/// The entity running an operation: a node by its place, a particle by the observer's count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    Node(usize),
    Particle(usize),
}

/// One operation: a capability run by an entity at its phase, in a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub capability: Capability,
    pub entity: Entity,
    pub phase: u32,
    pub pass: u32,
}

/// The state after an operation: the world, and where the observer finds each particle it
/// follows (none once destroyed).
#[derive(Clone, Debug)]
pub struct Moment {
    pub world: World,
    pub particles: Vec<Option<Packet>>,
}

/// Every copy of `from` in the world becomes `to`.
fn replace(world: &mut World, from: Packet, to: Packet) {
    for n in &mut world.nodes {
        for p in n.held.iter_mut().filter(|p| **p == from) {
            *p = to;
        }
    }
}

/// Runs `passes` passes of `start` operation by operation. Each turn reads what was published
/// when it began, as [`World::pass`] does, so the trace ends where the passes do.
pub fn trace(start: &World, passes: u32) -> Vec<(Op, Moment)> {
    let mut live = start.clone();
    let mut particles: Vec<Option<Packet>> = start.packets().into_iter().map(Some).collect();
    let mut out = Vec::new();
    for pass in 0..passes {
        let record = |out: &mut Vec<(Op, Moment)>, live: &World, particles: &[Option<Packet>], op: Op| {
            out.push((op, Moment { world: live.clone(), particles: particles.to_vec() }));
        };
        // The nodes' turn.
        let published = live.clone();
        let edges = published.physics.edges();
        for i in (0..published.nodes.len()).filter(|&i| published.nodes[i].present) {
            let op = |capability| Op { capability, entity: Entity::Node(i), phase: published.nodes[i].phase, pass };
            record(&mut out, &live, &particles, op(Capability::CheckLocalPhases));
            if !published.node_ready(i) {
                record(&mut out, &live, &particles, op(Capability::Sleep));
                continue;
            }
            live.nodes[i].feedback = published.resolve(&edges, i);
            record(&mut out, &live, &particles, op(Capability::ResolveParticles));
            (live.nodes[i].mix, live.nodes[i].color) = published.fold(i);
            record(&mut out, &live, &particles, op(Capability::MutateFields));
            live.nodes[i].phase += 1;
            record(&mut out, &live, &particles, op(Capability::AdvancePhase));
        }
        // The packets' turn: each steps from the state the nodes published.
        let published = live.clone();
        for j in 0..particles.len() {
            let Some(p) = particles[j] else { continue };
            let op = |capability| Op { capability, entity: Entity::Particle(j), phase: p.phase, pass };
            record(&mut out, &live, &particles, op(Capability::CheckLocalPhases));
            if published.packet_lost(&p) {
                for n in &mut live.nodes {
                    n.held.retain(|q| *q != p);
                }
                particles[j] = None;
                continue;
            }
            if !published.packet_ready(&p) {
                record(&mut out, &live, &particles, op(Capability::Sleep));
                continue;
            }
            let moved = published.move_packet(&p);
            replace(&mut live, p, moved);
            particles[j] = Some(moved);
            record(&mut out, &live, &particles, op(Capability::MutateStateAndMove));
            let intended = published.publish_intention(&p, moved);
            replace(&mut live, moved, intended);
            particles[j] = Some(intended);
            record(&mut out, &live, &particles, op(Capability::PublishIntention));
            let advanced = Packet { phase: p.phase + 1, ..intended };
            replace(&mut live, intended, advanced);
            particles[j] = Some(advanced);
            record(&mut out, &live, &particles, op(Capability::AdvanceLocalPhase));
        }
        // The nodes find the packets claiming them, each copy kept beside the claim it was held under.
        let stepped: Stepped = published
            .nodes
            .iter()
            .map(|n| {
                n.held
                    .iter()
                    .filter(|p| !published.packet_lost(p))
                    .map(|p| (*p, if published.packet_ready(p) { published.step(p) } else { *p }))
                    .collect()
            })
            .collect();
        let found: Vec<Vec<Packet>> = (0..live.nodes.len()).map(|i| live.remember(i, &stepped)).collect();
        for (i, held) in found.into_iter().enumerate().filter(|(i, _)| published.nodes[*i].present) {
            live.nodes[i].held = held;
            let op = Op {
                capability: Capability::FindLocalParticles,
                entity: Entity::Node(i),
                phase: live.nodes[i].phase,
                pass,
            };
            record(&mut out, &live, &particles, op);
        }
    }
    out
}
