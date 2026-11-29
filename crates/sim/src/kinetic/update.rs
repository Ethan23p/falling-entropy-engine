//! A cell's update cycle: read, resolve, evaluate, evolve, propose, publish.
//!
//! Each phase every cell publishes its state, its seed, and at most one proposal it authored as a
//! target. The next phase, every member of a tripling (the origin and its two targets, which are
//! all neighbors of one another) reads the same published state, so each derives the origin's
//! choice independently with `choice`: the origin to give its particle, the chosen target to receive
//! it, the other to let its proposal go.
//!
//! Targets deduce from the origin's published state; the origin evaluates on its live state. The two
//! differ only when the origin's own resolve changed it (a cell holding air received a particle):
//! then the origin's proposals no longer qualify and it rejects them, while the target that deduced
//! acceptance from published state receives the published air. That is the model's leak; `Report`
//! counts it.

use super::physics::Physics;
use super::velocity::{SECTOR, Side};
use super::{SALT_EVALUATE, SALT_LEAN, SALT_PROPOSE, State};
use crate::Dir;
use crate::random::mix;

/// What one update measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// This cell, as origin, rejected a proposal its targets deduce it accepted.
    pub leak: bool,
    /// This cell received a particle.
    pub received: bool,
}

fn rotate(d: Dir, steps: usize) -> Dir {
    Dir::ALL[(d as usize + steps) % 6]
}

/// Whether the target toward `d` of the origin `o` proposed to it, viably: its published proposal
/// names the origin, and it can take the origin's particle.
fn proposed(physics: &Physics, o: &State, target: &State, d: Dir) -> bool {
    target.proposal == Some(d.opposite()) && physics.transfers(o.material, target.material)
}

/// The origin's choice, from its state and its tripling's published proposals: the target it gives
/// its particle to, weighted by how directly its heading points there and drawn with its seed, or
/// none when neither target proposed viably.
pub fn choice(physics: &Physics, o: &State, ccw: &State, cw: &State) -> Option<Side> {
    let (a, b) = (o.velocity.ccw(), o.velocity.cw());
    let w_ccw = if proposed(physics, o, ccw, a) { o.velocity.alignment(Side::Ccw) } else { 0 };
    let w_cw = if proposed(physics, o, cw, b) { o.velocity.alignment(Side::Cw) } else { 0 };
    let total = w_ccw + w_cw;
    if total == 0 {
        return None;
    }
    if mix(o.seed ^ SALT_EVALUATE) % total < w_ccw { Some(Side::Ccw) } else { Some(Side::Cw) }
}

/// Whether the origin's particle leaning clockwise breaks a tie: one bit of its seed, so every member
/// of the tripling computes the same move.
fn lean(o: &State) -> bool {
    mix(o.seed ^ SALT_LEAN) & 1 == 1
}

/// One cell's update: its next published state from its own published state and its neighbors'
/// (outside the lattice reads as bedrock).
pub fn next(me: State, seen: &[State; 6], physics: &Physics) -> (State, Report) {
    let mut report = Report::default();
    // Read: the live state starts as my published state, its proposal settled below.
    let mut live = State { proposal: None, ..me };

    // Resolve: the proposal I authored last phase, as target. Deduce the origin's choice from its
    // published state and the other target's published proposal.
    if let Some(d) = me.proposal {
        let o = seen[d as usize];
        let at = d.opposite(); // where I am, relative to the origin
        if let Some(side) = o.velocity.side_of(at) {
            // The other target is my neighbor too: for unit steps around a hexagon,
            // e[i+1] - e[i] = e[i+2] and e[i-1] - e[i] = e[i-2].
            let other = match side {
                Side::Ccw => seen[rotate(at, 2) as usize],
                Side::Cw => seen[rotate(at, 4) as usize],
            };
            let (ccw, cw) = match side {
                Side::Ccw => (me, other),
                Side::Cw => (other, me),
            };
            if choice(physics, &o, &ccw, &cw) == Some(side) {
                let mv = physics.moved(&o, at, &me, lean(&o));
                live.material = o.material;
                live.velocity = mv.arrived;
                live.energy = live.energy.saturating_add(mv.target_gain);
                report.received = true;
            }
        }
    }

    // Evaluate: the proposals citing me as origin, from my tripling.
    let (a, b) = (me.velocity.ccw(), me.velocity.cw());
    if let Some(side) = choice(physics, &me, &seen[a as usize], &seen[b as usize]) {
        if report.received {
            // My live state no longer holds the particle these proposals were for: they disqualify.
            report.leak = true;
        } else {
            let d = me.velocity.target(side);
            let mv = physics.moved(&me, d, &seen[d as usize], lean(&me));
            live = State { energy: live.energy.saturating_add(mv.origin_gain), ..mv.left };
        }
    }

    // Evolve: no natural proposals yet.

    // Propose: with capacity, author one proposal to a neighbor whose tripling includes me and whose
    // particle could transfer here, selected by how directly it points at me, times its mass.
    if physics.has_capacity(live.material) {
        let mut weights = [0u32; 6];
        for d in Dir::ALL {
            let n = &seen[d as usize];
            if let Some(side) = n.velocity.side_of(d.opposite())
                && physics.transfers(n.material, live.material)
            {
                weights[d as usize] = n.velocity.alignment(side) * physics.mass(n.material).max(1);
            }
        }
        debug_assert!(weights.iter().all(|&w| w <= SECTOR * 16));
        if let Some(i) = crate::selection::select(&weights, mix(me.seed ^ SALT_PROPOSE)) {
            live.proposal = Some(Dir::ALL[i]);
        }
    }

    // Publish: the seed advances.
    live.seed = mix(me.seed);
    (live, report)
}
