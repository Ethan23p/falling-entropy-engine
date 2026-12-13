//! Render (view): a passive observer. It watches every node update, grabs the IDs of the node's
//! local particles, and folds their state into one colour for the node. When every node of a
//! phase is accounted for, that phase's frame is complete and can be displayed.

use crate::capability::mix;
use crate::{Capability, Entity, Op, Sim};

/// The colour of a node with no local particles.
pub const EMPTY: u32 = 0x161a22;

/// Accumulate colours, for one node as it updates: it picks a winner among its local particles,
/// at random (seeded by its ID and phase), and takes the winner's colour. Empty without any.
pub fn fold(sim: &Sim, node: usize) -> u32 {
    winner(sim, node).map_or(EMPTY, |j| sim.particles[j].color)
}

/// The local particle a node's colour comes from.
pub fn winner(sim: &Sim, node: usize) -> Option<usize> {
    let n = &sim.nodes[node];
    let local: Vec<usize> =
        n.particles.iter().filter_map(|id| sim.particles.iter().position(|p| p.id == *id)).collect();
    if local.is_empty() {
        return None;
    }
    let k = mix(n.id.0 as u64 ^ (n.phase as u64) << 40) % local.len() as u64;
    Some(local[k as usize])
}

/// One frame: every node's colour for a phase.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub phase: u32,
    pub colors: Vec<u32>,
}

/// Display in renderer: watches a trace and returns each phase's frame once every node of that
/// phase has been folded, in the order they complete.
pub fn frames(trace: &[(Op, Sim)]) -> Vec<Frame> {
    let Some(first) = trace.first() else {
        return Vec::new();
    };
    let nodes = first.1.nodes.len();
    let mut pending: Vec<(u32, Vec<Option<u32>>)> = Vec::new();
    let mut done = Vec::new();
    for (op, after) in trace {
        let Entity::Node(i) = op.entity else {
            continue;
        };
        if op.capability != Capability::ResolveParticles {
            continue;
        }
        let k = match pending.iter().position(|f| f.0 == op.phase) {
            Some(k) => k,
            None => {
                pending.push((op.phase, vec![None; nodes]));
                pending.len() - 1
            }
        };
        pending[k].1[i] = Some(fold(after, i));
        if pending[k].1.iter().all(Option::is_some) {
            let (phase, colors) = pending.remove(k);
            done.push(Frame { phase, colors: colors.into_iter().map(|c| c.expect("folded")).collect() });
        }
    }
    done
}
