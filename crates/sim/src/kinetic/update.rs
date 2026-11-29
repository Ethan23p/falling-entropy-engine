//! A cell's update cycle: read, resolve, evaluate, evolve, propose, publish.
//!
//! Each phase every cell publishes its state, its seed, and at most one proposal it authored as a
//! target. The next phase, every member of a tripling (the origin and its two targets, which are
//! all neighbors of one another) reads the same published state, so each derives the origin's
//! choice independently with `choice`, and each executes the chosen proposal on its own side:
//! - **accepted**, when the target can take the particle: it transfers onward;
//! - **rejected**, when it can't: the particle deflects off the target, exchanging momentum by their
//!   mass ratio. A static neighbor can't author anything and has nothing to change, so it stands as
//!   a proposal that is always there and always rejected: the origin reflects off it on its own.
//!
//! A proposal ties up what it deals in: a target with a proposal out can't transfer away as origin
//! that phase (it can still deflect), and every member of its tripling sees that in its published
//! state. So targets, deducing from the origin's published state, and the origin, evaluating on its
//! live state, agree: a cell can't receive and leave at once, and a struck particle stays to be
//! struck. `Report::leak` counts any disagreement, and the tests hold it at zero.

use super::ledger::Ledger;
use super::physics::Physics;
use super::velocity::{HEADINGS, SECTOR, Side, Velocity, isqrt64};
use super::{SALT_EVALUATE, SALT_LEAN, SALT_LISTEN, SALT_PROPOSE, State};
use crate::Dir;
use crate::random::mix;

/// What one update measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// A proposal this cell's tripling deduced one way executed another on this side.
    pub leak: bool,
    /// This cell received a particle.
    pub received: bool,
    /// This cell's particle deflected, as origin.
    pub deflected: bool,
    /// The energy this update moved, by cause.
    pub ledger: Ledger,
}

/// How a proposal is executed, once chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The particle transfers into the target.
    Accepted,
    /// The particle deflects off the target.
    Rejected,
}

fn rotate(d: Dir, steps: usize) -> Dir {
    Dir::ALL[(d as usize + steps) % 6]
}

/// The proposal the target toward `d` of origin `o` stands for, if any, and how it would be
/// executed: accepted where it can take the particle, rejected where it holds a particle that
/// moves. A static target stands for a rejected one without authoring it.
fn proposal(physics: &Physics, o: &State, target: &State, d: Dir) -> Option<Verdict> {
    if target.material.is_static() {
        return Some(Verdict::Rejected);
    }
    if target.proposal != Some(d.opposite()) {
        return None;
    }
    if physics.transfers(o.material, target.material) {
        // A climb its speed can't pay for isn't taken.
        physics.climbs(o.material, o.velocity, d).then_some(Verdict::Accepted)
    } else if target.material.moves() {
        Some(Verdict::Rejected)
    } else {
        None
    }
}

/// The origin's choice, from its state and its tripling's published proposals: one of them,
/// weighted by how directly its heading points there and drawn with its seed, or none.
pub fn choice(physics: &Physics, o: &State, ccw: &State, cw: &State) -> Option<(Side, Verdict)> {
    // A cell with a proposal out has its particle or its capacity tied up in it. Tied up in being
    // struck, its particle can still deflect as origin this phase, but not transfer away; a cell
    // with capacity (air) may be receiving, so it makes no choice at all.
    let committed = o.proposal.is_some();
    if !o.material.moves() || committed {
        return None;
    }
    let open = |v: Option<Verdict>| v.filter(|&v| !(committed && v == Verdict::Accepted));
    let (a, b) = (o.velocity.ccw(), o.velocity.cw());
    let pa = open(proposal(physics, o, ccw, a));
    let pb = open(proposal(physics, o, cw, b));
    let w_ccw = if pa.is_some() { o.velocity.alignment(Side::Ccw) } else { 0 };
    let w_cw = if pb.is_some() { o.velocity.alignment(Side::Cw) } else { 0 };
    let total = w_ccw + w_cw;
    if total == 0 {
        return None;
    }
    if mix(o.seed ^ SALT_EVALUATE) % total < w_ccw { pa.map(|v| (Side::Ccw, v)) } else { pb.map(|v| (Side::Cw, v)) }
}

/// Whether a velocity landing precisely on a neighbor leans clockwise: one bit of the particle's
/// cell's seed, so every member of the tripling computes the same thing.
fn lean(s: &State) -> bool {
    mix(s.seed ^ SALT_LEAN) & 1 == 1
}

/// One cell's update: its next published state from its own published state and its neighbors'
/// (outside the lattice reads as bedrock), standing `height` half-cells above the floor.
pub fn next(me: State, seen: &[State; 6], physics: &Physics, height: i64) -> (State, Report) {
    let mut report = Report::default();
    // Read: the live state starts as my published state, its proposal settled below.
    let mut live = State { proposal: None, ..me };
    // Impulses on my particle this phase, summed: each is one side of a deflection.
    let mut dv = (0, 0);
    let mut struck = false;
    // My side's energy shares from deflections, summed.
    let mut share = 0i64;

    // Resolve: the proposal I authored last phase, as target. Deduce the origin's choice from its
    // published state and the other target's published proposal, and execute my side.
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
            match choice(physics, &o, &ccw, &cw) {
                Some((s, Verdict::Accepted)) if s == side => {
                    let mv = physics.moved(&o, at, &me, height, lean(&o));
                    live.material = o.material;
                    live.velocity = mv.arrived;
                    live.energy = live.energy.saturating_add(mv.target_gain);
                    // The move's books are kept on this side, once.
                    report.ledger.gravity += mv.gravity;
                    report.ledger.drag += mv.drag as i64;
                    report.ledger.limit += mv.limit as i64;
                    report.ledger.displaced += mv.displaced as i64;
                    report.received = true;
                }
                Some((s, Verdict::Rejected)) if s == side => {
                    let x = physics.deflected(&o, at, Some(&me), (lean(&o), lean(&me)));
                    dv = (dv.0 + x.target_dv.0, dv.1 + x.target_dv.1);
                    share += x.target_share;
                    struck = true;
                }
                _ => {}
            }
        }
    }

    // Evaluate: the proposals of my tripling, as origin.
    let (a, b) = (me.velocity.ccw(), me.velocity.cw());
    if let Some((side, verdict)) = choice(physics, &me, &seen[a as usize], &seen[b as usize]) {
        let d = me.velocity.target(side);
        let t = seen[d as usize];
        if report.received {
            // My live state no longer holds the particle these proposals were for: they disqualify.
            // A leak only where the target's side changed something.
            report.leak = verdict == Verdict::Accepted
                || physics.deflected(&me, d, (!t.material.is_static()).then_some(&t), (lean(&me), lean(&t))).target_dv
                    != (0, 0);
        } else if verdict == Verdict::Accepted {
            let mv = physics.moved(&me, d, &t, height - Physics::drop(d), lean(&me));
            live = State { energy: live.energy.saturating_add(mv.origin_gain), ..mv.left };
            if live.material.moves() {
                // Air into vacuum: an air appeared in my cell.
                report.ledger.spawned +=
                    physics.kinetic(live.material, live.velocity) as i64 + physics.potential(live.material, height);
            }
            report.leak |= struck;
        } else {
            let x = physics.deflected(&me, d, (!t.material.is_static()).then_some(&t), (lean(&me), lean(&t)));
            dv = (dv.0 + x.origin_dv.0, dv.1 + x.origin_dv.1);
            share += x.origin_share;
            report.deflected = true;
        }
    }
    // The apex: a particle in flight whose speed can no longer pay for a climb toward either of its
    // targets, and that nothing else moved, turns over: gravity reverses its rise, its speed kept, as
    // a ball tossed up comes back down. A particle packed in, with no room toward either target, isn't
    // in flight: its rise is a push it's waiting to pass on, and it keeps it.
    let (a, b) = (me.velocity.ccw(), me.velocity.cw());
    if !report.received
        && !struck
        && !report.deflected
        && live.material == me.material
        && me.material.moves()
        && me.velocity.momentum > 0
        && !physics.climbs(me.material, me.velocity, a)
        && !physics.climbs(me.material, me.velocity, b)
        && [a, b].iter().any(|&d| physics.transfers(me.material, seen[d as usize].material))
    {
        let h = (HEADINGS as i32 / 2 - me.velocity.heading as i32).rem_euclid(HEADINGS as i32);
        live.velocity = Velocity { heading: h as u16, ..me.velocity };
    }
    if struck || report.deflected {
        let before = physics.kinetic(me.material, me.velocity) as i64;
        if dv != (0, 0) {
            live.velocity = live.velocity.impelled(dv.0, dv.1, lean(&me));
        }
        let held = live.energy as i64;
        let mut settled = 0;
        if report.deflected && !struck && physics.slip(live.material) < 256 {
            // The rest point: a deflection too weak to beat gravity settles, heading down.
            let moving = physics.kinetic(live.material, live.velocity) as i64;
            live.velocity = physics.settled(live.velocity, lean(&me));
            settled = moving - physics.kinetic(live.material, live.velocity) as i64;
        }
        // Free-flowing energy takes what my shares assumed and my kinetic energy did not show:
        // drag's part, and the difference where two deflections met on my particle or it settled.
        let mut after = physics.kinetic(live.material, live.velocity) as i64;
        // Where impulses met on my particle (struck and deflecting at once), their sum can ask for
        // more kinetic energy than my shares and my free-flowing energy hold. My particle takes
        // only the motion that's paid for: its momentum falls to what the energy affords.
        let affordable = before + share + live.energy as i64;
        if after > affordable {
            let m = physics.mass(live.material).max(1) as i64;
            let momentum = isqrt64(affordable.max(0) / m);
            report.ledger.trimmed += after - affordable;
            live.velocity.momentum = momentum as u8;
            after = physics.kinetic(live.material, live.velocity) as i64;
        }
        // Where the shares took more than my particle and my free-flowing energy held (two
        // deflections each taking from the same motion), the books are short: count it.
        report.ledger.shortfall += (after - affordable).max(0);
        live.energy = (affordable - after).max(0) as u32;
        report.ledger.settled += settled;
        report.ledger.impact += live.energy as i64 - held - settled;
    }

    // Evolve: no natural proposals yet.

    // Propose: author one proposal to a neighbor whose tripling includes me: to take its particle
    // where I have room for it, or, holding a particle that moves, to be struck by it where it is
    // closing on me. Selected by how directly it points at me, times its mass.
    // A particle that can move on doesn't tie itself up: it proposes only while its own tripling
    // offers it nowhere to transfer (a climb it can't pay for counts as nowhere).
    let open = live.material.moves()
        && [live.velocity.ccw(), live.velocity.cw()].iter().any(|&d| {
            physics.transfers(live.material, seen[d as usize].material)
                && physics.climbs(live.material, live.velocity, d)
        });
    if !live.material.is_static() && !open {
        // Every other phase or so, by my seed, my particle listens for strikes; otherwise it's free
        // to act as origin, so a crowd that's always being struck still moves.
        let listen = mix(me.seed ^ SALT_LISTEN) & 1 == 1;
        let mut weights = [0u32; 6];
        for d in Dir::ALL {
            let n = &seen[d as usize];
            if !n.material.moves() {
                continue;
            }
            let at = d.opposite(); // me, relative to the neighbor
            if let Some(side) = n.velocity.side_of(at)
                && (physics.transfers(n.material, live.material)
                    || (listen && live.material.moves() && physics.closing(n.velocity, live.velocity, at) > 0))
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
