//! Render (view): a passive observer. It watches every node update, grabs the IDs of the node's
//! local particles, and folds their state into one colour for the node. When every node of a
//! phase is accounted for, that phase's frame is complete and can be displayed.

use crate::{Capability, Entity, Op, Sim};

/// The colour of a node with no local particles.
pub const EMPTY: u32 = 0x161a22;

/// Accumulate colours, for one node as it updates: it picks a winner among its local particles,
/// at random, and takes the winner's colour. Empty without any.
pub fn fold(sim: &Sim, node: usize) -> u32 {
    winner(sim, node).map_or(EMPTY, |j| sim.particles[j].color)
}

/// The local particle a node's colour comes from: the one with the highest [`key`] at the
/// node's phase, so the pick is random and doesn't depend on the order particles are seen.
pub fn winner(sim: &Sim, node: usize) -> Option<usize> {
    let n = &sim.nodes[node];
    n.particles
        .iter()
        .filter_map(|id| sim.particles.iter().position(|p| p.id == *id))
        .max_by_key(|&j| key(node, n.phase, j))
}

/// How many particles a [`key`] can tell apart.
pub const MOST_PARTICLES: usize = 1 << 21;

/// A node's random draw for one local particle at its phase: never 0, and the particle's index
/// in the low 21 bits, so the highest key names its winner by itself. `sand`'s GPU mirror
/// draws the same.
pub fn key(node: usize, phase: u32, particle: usize) -> u32 {
    let draw = hash(hash(node as u32 ^ hash(phase)) ^ particle as u32);
    0x8000_0000 | (draw & 0x7fe0_0000) | (particle as u32 & 0x1f_ffff)
}

/// The particle a key names.
pub fn keyed(key: u32) -> usize {
    (key & 0x1f_ffff) as usize
}

/// PCG's output hash: 32 bits in, 32 well-mixed bits out.
pub fn hash(x: u32) -> u32 {
    let s = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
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
