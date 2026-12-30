//! Masks, overlays and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints say where it ends, and the fields laid over it change the
//! odds. The packet has the final say: it picks by chance. A place past the end of the mask is one it
//! may well pick, and then it runs into what is there. Tipping the odds costs nothing and pushes nothing.

use std::sync::Arc;

use crate::cell::{Constraint, first_met};
use crate::density::{Share, first_saturated, saturation, shares, still};
use crate::packet::FARTHEST;
use crate::{Body, Constants, Feedback, Field, Impulse, Packet, Pos, Solid};

/// How many places in its cone a packet draws before it takes the likeliest.
const DRAWS: u32 = 16;

/// How much less likely a place is by how much more it is too dense.
const LEAN: f32 = 2.0;

/// What a cell tells one packet about where it can go: all of it the cell's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    /// The way to the cell whose it is.
    pub by: Pos,
    /// What is solid near a packet it caches, positioned from its center.
    pub solids: Arc<[Solid]>,
    /// The slate in its region and its neighbours', to a packet it caches.
    pub slate: Arc<[Pos]>,
    /// Its density field, with the packet's own mass left out.
    pub density: Field,
    /// Where the other packets in its region mean to be, of those that go before this one: it is less likely to go
    /// there.
    pub taken: Vec<Pos>,
    /// Whether this packet is in the same spot as one of its packets.
    pub contended: bool,
    /// How far this packet is to move out of the ones that stay where they are.
    pub apart: Pos,
    /// Whether its cell is overfull, and this is the one to go somewhere less dense, by the movement it has.
    pub spare: bool,
    /// The impulses its fields lay over the mask, each a plain linear gradient: a place farther along one
    /// costs less to go to, and is likelier.
    pub overlays: Vec<Impulse>,
    /// What its density field stands for, to this packet. None if it stands as firm as a boundary.
    pub body: Option<Body>,
}

impl Mask {
    pub(crate) fn shifted(&self, by: Pos) -> Mask {
        Mask {
            by: self.by + by,
            density: self.density.shifted(by),
            taken: self.taken.iter().map(|p| *p + by).collect(),
            ..self.clone()
        }
    }
}

/// The path a packet takes in a phase: as far as the masks go, and from there along what stops it, with
/// the part of the movement that isn't heading into it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    /// Where it picked to go.
    pub picked: Pos,
    /// Whether that was to get out of an overfull cell: then the way it picked is the way it goes on in.
    pub veered: bool,
    /// Where it gets to.
    pub to: Pos,
    /// What stops it on the way there.
    pub stopped: Vec<Constraint>,
    /// What stops it again, as it moves along that.
    pub then: Vec<Constraint>,
}

/// Where the masks end on `leg`: every hard constraint at the first point where any holds. One that it heads into
/// by less than `graze` of its length doesn't.
fn end_of(leg: &Packet, shares: &[Share], graze: f32) -> Vec<Constraint> {
    first_met(first_saturated(shares, leg, graze).into_iter())
}

/// What the density laid over the masks leaves of the odds of going to `p`: the more it is over what is too dense
/// there than here, the less. Somewhere dense, but not too dense, is as likely as anywhere.
fn thinned(from: Pos, p: Pos, shares: &[Share]) -> f32 {
    let over = |p: Pos| (saturation(shares, p) - 1.0).max(0.0);
    1.0 / (1.0 + LEAN * (over(p) - over(from)).max(0.0))
}

/// How far a packet at `from` gets out of the way: as far as it is asked to, up to anything that holds still.
pub(crate) fn eased(from: Pos, by: Pos, masks: &[&Mask], constants: &Constants) -> Pos {
    let shares: Vec<Share> = masks.iter().flat_map(|m| still(&m.solids, &m.slate, m.by, constants)).collect();
    let leg = |by: Pos| Packet { position: from, intention: from + by, ..Packet::default() };
    let Some(c) = first_met(first_saturated(&shares, &leg(by), 0.0).into_iter()).first().copied() else { return by };
    let so_far = c.point - from;
    let along = by - so_far;
    let along = along - c.toward * along.dot(c.toward).max(0.0);
    let beside = Packet { position: c.point, intention: c.point + along, ..Packet::default() };
    if first_saturated(&shares, &beside, 1e-3).is_empty() { so_far + along } else { so_far }
}

pub(crate) fn masks(feedback: &[Feedback]) -> Vec<&Mask> {
    feedback.iter().filter_map(|f| f.mask.as_ref()).collect()
}

impl Packet {
    /// Its cone, from its own state: everywhere it could get to in a phase by a change of velocity it can
    /// afford. That is all within some distance (the second) of its naive heading (the first): at most
    /// `Constants::turn`, and at most all it has. So the faster it is, the farther and narrower its cone.
    pub fn cone(&self, constants: &Constants) -> (Pos, f32) {
        self.cone_with(Pos::default(), constants)
    }

    /// Its cone with the impulses laid over it. What a change of velocity costs grows with its square,
    /// and a linear gradient takes off that: together that is the same cone with its likeliest place
    /// farther along, just where the impulses would push the packet.
    pub fn cone_with(&self, impulse: Pos, constants: &Constants) -> (Pos, f32) {
        let likeliest = ((self.momentum + impulse * 0.5) * (1.0 / self.mass)).at_most(FARTHEST);
        (self.position + likeliest, constants.turn.min(likeliest.length()))
    }

    /// Its chance of going to `p` with `impulse` laid over its cone: 1 at the likeliest place, falling with
    /// what the change would cost to 0 where it couldn't afford to go.
    pub fn chance_of(&self, p: Pos, impulse: Pos, constants: &Constants) -> f32 {
        let (likeliest, reach) = self.cone_with(impulse, constants);
        if reach <= 0.0 || !self.affords(p - self.position, impulse, constants) {
            0.0
        } else {
            (1.0 - (p.distance(likeliest) / reach).powi(2)).max(0.0)
        }
    }

    /// Whether it has the momentum to move by `way`: moving costs, and so does going against its impulses.
    fn affords(&self, way: Pos, impulse: Pos, constants: &Constants) -> bool {
        self.held() + (impulse - way * (constants.burn * constants.drag * self.mass)).dot(way) >= 0.0
    }

    /// What density leaves of its chance of going to `p`, and 0 where the mask ends before it.
    pub fn leave_of(&self, p: Pos, feedback: &[Feedback], constants: &Constants) -> f32 {
        let masks = masks(feedback);
        let shares = shares(&masks, constants);
        let open = end_of(&Packet { intention: p, ..*self }, &shares, 0.0).is_empty();
        if open { thinned(self.position, p, &shares) } else { 0.0 }
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        let masks = masks(feedback);
        end_of(self, &shares(&masks, constants), 0.0)
    }

    /// Picks where to go by chance, out of its cone with everything its cells lay over it. With no
    /// capacity to turn that is the likeliest place.
    fn pick(&self, masks: &[&Mask], shares: &[Share], constants: &Constants) -> (Pos, bool) {
        let (likeliest, reach) = self.cone_with(self.impulse, constants);
        let draw = |n: u32| {
            // Drawn as often as `chance_of` says.
            let far = reach * (1.0 - (1.0 - self.chance(3 * n)).sqrt()).sqrt();
            let (sin, cos) = (self.chance(3 * n + 1) * std::f32::consts::TAU).sin_cos();
            likeliest + Pos::new(cos, sin) * far
        };
        // Where one that goes first means to be: the nearer to that, the less likely.
        let taken = |p: Pos| {
            masks.iter().flat_map(|m| &m.taken).map(|q| (p.distance(*q) / constants.room).min(1.0)).fold(1.0, f32::min)
        };
        let goes = |n: &u32, p: Pos| {
            self.affords(p - self.position, self.impulse, constants)
                && thinned(self.position, p, shares) * taken(p) > self.chance(3 * n + 2)
        };
        if let Some(p) = self.veer(likeliest - self.position, masks, shares, constants).filter(|p| taken(*p) > 0.5) {
            return (p, true);
        }
        let draws = if reach > 0.0 { DRAWS } else { 0 };
        let picked = (0..draws).map(|n| (n, draw(n))).find(|(n, p)| goes(n, *p)).map_or(likeliest, |(_, p)| p);
        (picked, false)
    }

    /// Out of an overfull cell: the same movement, `way`, turned to where it is less dense, if it is the one that
    /// cell picked. It adds no movement: it only chooses, by chance, the less dense the likelier, out of the ways
    /// no farther off its heading than `Constants::veer`.
    fn veer(&self, way: Pos, masks: &[&Mask], shares: &[Share], constants: &Constants) -> Option<Pos> {
        if !masks.iter().any(|m| m.spare) {
            return None;
        }
        let turned = |n: u32| {
            let (sin, cos) = ((self.chance(3 * n + 1) * 2.0 - 1.0) * constants.veer.to_radians()).sin_cos();
            let by = Pos::new(way.x * cos - way.y * sin, way.x * sin + way.y * cos);
            let p = self.position + by;
            self.affords(by, self.impulse, constants).then(|| (n, p, saturation(shares, p)))
        };
        let places: Vec<(u32, Pos, f32)> = (0..DRAWS).filter_map(turned).collect();
        let most = places.iter().map(|(_, _, s)| *s).fold(f32::MIN, f32::max);
        let least = places.iter().map(|(_, _, s)| *s).fold(f32::MAX, f32::min);
        let odds = |s: f32| (most - s) / (most - least).max(1e-9);
        places.iter().find(|(n, _, s)| odds(*s) > self.chance(3 * n + 2)).map(|(_, p, _)| *p)
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        let masks = masks(feedback);
        let shares = shares(&masks, constants);
        let (picked, veered) = self.pick(&masks, &shares, constants);
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &shares, 0.0);
        let Some(from) = stopped.first().map(|c| c.point) else {
            return Path { picked, veered, to: picked, ..Path::default() };
        };
        let rest = picked - from;
        // Along one of them, where that doesn't head into another: between two there may be no way on.
        let beside = |c: &Constraint| rest - c.toward * rest.dot(c.toward).max(0.0);
        let clear = |way: &Pos| stopped.iter().all(|c| way.dot(c.toward) <= 1e-3 * way.length());
        let ways = stopped.iter().map(beside).filter(|way| way.length() > 1e-6 && clear(way));
        let along = ways.max_by(|a, b| a.length().total_cmp(&b.length())).and_then(|way| {
            let leg = Packet { position: from, intention: from + way, ..*self };
            // Only what the movement heads into can stop it, not what it is moving along.
            let then = end_of(&leg, &shares, 1e-3);
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, self.impulse, constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, veered, to, stopped, then }
    }

    /// Whether it goes before `other` where they contend for a spot. One that was in contention lately goes before one
    /// that wasn't, and keeps the claim it drew then; otherwise it is by chance. Every cell that asks finds the
    /// same: it goes by nothing that depends on who reads it.
    pub(crate) fn goes_before(&self, other: &Packet) -> bool {
        let claim = |p: &Packet| (p.claimed > 0, p.claim());
        let apart = self.position - other.position;
        claim(self).cmp(&claim(other)).then(apart.y.total_cmp(&0.0)).then(apart.x.total_cmp(&0.0)).is_gt()
    }

    /// The claim it keeps while it has one, or the one it would draw now.
    pub(crate) fn claim(&self) -> u32 {
        let m = self.momentum;
        let state = [self.mass.to_bits(), m.x.to_bits(), m.y.to_bits(), self.energy.to_bits(), self.phase, self.twin];
        if self.claimed > 0 { self.claim } else { hash(state) }
    }

    /// A number from 0 to 1 that nothing else about the packet tells: a hash of its state and `salt`.
    fn chance(&self, salt: u32) -> f32 {
        let (p, m) = (self.position, self.momentum);
        let state = [p.x.to_bits(), p.y.to_bits(), m.x.to_bits(), m.y.to_bits(), self.phase, self.twin, salt];
        (hash(state) >> 8) as f32 / (1 << 24) as f32
    }
}

fn hash<const N: usize>(state: [u32; N]) -> u32 {
    let mix = |h: u32, v: u32| {
        let h = (h ^ v).wrapping_mul(0x9e37_79b1);
        let h = (h ^ h >> 15).wrapping_mul(0x85eb_ca77);
        h ^ h >> 13
    };
    state.into_iter().fold(0x2545_f491, mix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Physics;

    /// Numbers from 0 to 1 by a fixed pattern.
    fn numbers(k: u32) -> impl FnMut() -> f32 {
        let mut n = k.wrapping_mul(0x9e37_79b1) | 1;
        move || {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            (n >> 8) as f32 / (1 << 24) as f32
        }
    }

    const FINE: usize = 1000;

    #[test]
    fn evaluate_where_it_gets_too_dense_is_exact() {
        let mut met = 0;
        for k in 0..3000 {
            let mut r = numbers(k);
            let field = |r: &mut dyn FnMut() -> f32| {
                let value = 0.5 + 6.0 * r();
                let origin = Pos::new(r() * 2.0 - 1.0, r() * 2.0 - 1.0);
                (origin, Field { value, slope: value, origin, ..Field::local_density([]) })
            };
            let known = [0, 1, 2].map(|_| field(&mut r));
            let from = Pos::new(r() * 3.0 - 1.5, r() * 3.0 - 1.5);
            let way = Pos::new(r() - 0.5, r() - 0.5).unit() * 0.57;
            let limit = 0.4 + r();
            let density = |t: f32| known.iter().map(|(_, f)| f.at(from + way * t).max(0.0)).sum::<f32>() / 3.0;
            if density(0.0) > limit {
                continue;
            }
            let leg = Packet::new(1.0, from, way, 0);
            let first = (0..=FINE).map(|n| n as f32 / FINE as f32).find(|&t| density(t) > limit + 1e-4);
            let constants = Constants { dense: limit, ..Physics::new(2, 2).constants };
            let shares = known.map(|(way, f)| Share::of_cell(way, f, &constants));
            let got = first_saturated(&shares, &leg, 0.0);
            match first {
                Some(t) => {
                    met += 1;
                    let c = got.first().unwrap_or_else(|| panic!("{k}: missed it at {t}"));
                    assert!(c.along <= t + 1e-3 && (density(c.along) - limit).abs() < 1e-3, "{k}: {} for {t}", c.along);
                }
                None => assert!(got.is_empty() || (density(got[0].along) - limit).abs() < 1e-3, "{k}: {got:?}"),
            }
        }
        assert!(met > 50, "{met}");
    }
}
