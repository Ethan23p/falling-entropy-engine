//! Masks, overlays and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints say where it ends, and the fields laid over it change the
//! odds. The packet has the final say: it picks by chance. A place past the end of the mask is one it
//! may well pick, and then it runs into what is there. Tipping the odds costs nothing and pushes nothing.

use std::sync::Arc;

use crate::cell::{Constraint, Obstruction, first_met};
use crate::density::{Share, first_saturated, saturation, shares};
use crate::packet::FARTHEST;
use crate::{Body, Constants, Feedback, Field, Impulse, Packet, Pos, Solid};

/// How many places in its cone a packet draws before it takes the likeliest.
const DRAWS: u32 = 16;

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
    /// Where each of the other packets in its region is, and how far its way goes that this packet keeps off: to
    /// where it means to be, or nowhere if this packet goes first.
    pub others: Vec<(Pos, Pos)>,
    /// Whether this packet's way comes too near that of one of them.
    pub contended: bool,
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
            others: self.others.iter().map(|(is, will)| (*is + by, *will + by)).collect(),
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
    /// Where it gets to.
    pub to: Pos,
    /// What stops it on the way there.
    pub stopped: Vec<Constraint>,
    /// What stops it again, as it moves along that.
    pub then: Vec<Constraint>,
}

/// Where the masks end on `leg`: every hard constraint at the first point where any holds. One that it heads into
/// by less than `graze` of its length doesn't.
fn end_of(leg: &Packet, masks: &[&Mask], shares: &[Share], constants: &Constants, graze: f32) -> Vec<Constraint> {
    let others = masks.iter().flat_map(|m| m.others.iter().map(|(is, will)| (m.by, *is, *will)));
    let mut all = too_near(others, leg, constants.room);
    all.retain(|c| c.toward.dot(leg.intention - leg.position) > graze * leg.intention.distance(leg.position));
    all.extend(first_saturated(shares, leg, graze));
    first_met(all.into_iter())
}

/// What the density laid over the masks leaves of the odds of going to `p`. It is one gradient: the denser,
/// the more opaque, until it is saturated. That is where the mask ends, so a place past it isn't less likely: the
/// packet runs into what is there.
fn thinned(from: Pos, p: Pos, shares: &[Share]) -> f32 {
    let clear = |p: Pos| 1.0 - saturation(shares, p);
    let (here, there) = (clear(from), clear(p));
    if there <= 0.0 || there >= here { 1.0 } else { there / here }
}

/// Where `leg` would come too near one of `others`: where that one is, or anywhere on its way to where it means
/// to be, since something may stop it there. Each comes with the way to the cell whose it is. The way out is
/// always open: a packet that is already that near one is only refused the way nearer.
pub(crate) fn too_near(others: impl Iterator<Item = (Pos, Pos, Pos)>, leg: &Packet, room: f32) -> Vec<Constraint> {
    let path = leg.intention - leg.position;
    if room <= 0.0 || path.dot(path) <= 0.0 {
        return Vec::new();
    }
    let meets = |cell: Pos, met: Option<(f32, Pos)>| {
        let (along, near) = met?;
        let point = leg.position + path * along;
        let toward = (near - point).unit();
        Some(Constraint { obstruction: Obstruction::Density(cell), point, toward, along })
    };
    let each = |(cell, is, will): (Pos, Pos, Pos)| {
        // Going along with one that is already near is fine, closing in on it isn't.
        let apart = room.min(leg.position.distance(is) - 1e-4).max(0.0);
        [
            meets(cell, near_a_spot(leg.position, path, is, room)),
            meets(cell, near_a_way(leg.position, path, (is, will), apart)),
        ]
    };
    others.flat_map(each).flatten().collect()
}

/// How far along `path` from `from` it comes within `room` of `spot`, if it does: a ray against a circle.
fn near_a_spot(from: Pos, path: Pos, spot: Pos, room: f32) -> Option<(f32, Pos)> {
    let far = path.dot(path);
    let to = spot - from;
    let (ahead, over) = (to.dot(path), to.dot(to) - room * room);
    let under = ahead * ahead - far * over;
    if ahead <= 0.0 || under <= 0.0 {
        return None;
    }
    let along = ((ahead - under.sqrt()) / far).max(0.0);
    (along < 1.0).then_some((along, spot))
}

/// The same for anywhere on a straight way from one place to another, with the place on it that it comes near.
fn near_a_way(from: Pos, path: Pos, (a, b): (Pos, Pos), room: f32) -> Option<(f32, Pos)> {
    let way = b - a;
    let long = way.dot(way);
    if long < 1e-10 {
        return near_a_spot(from, path, b, room);
    }
    let nearest = |p: Pos| ((p - a).dot(way) / long).clamp(0.0, 1.0);
    let near = a + way * nearest(from);
    if from.distance(near) <= room {
        // Already that near: only the way nearer is refused.
        return ((near - from).dot(path) > 0.0).then_some((0.0, near));
    }
    // It comes within `room` of one of the ends first, or of the way between them, which is straight.
    let ends = [near_a_spot(from, path, a, room), near_a_spot(from, path, b, room)];
    let out = Pos::new(-way.y, way.x).unit();
    let out = if (from - a).dot(out) < 0.0 { out * -1.0 } else { out };
    let (high, sinks) = ((from - a).dot(out) - room, -path.dot(out));
    let along = high / sinks;
    let at = (from + path * along - a).dot(way) / long;
    let beside = (high >= 0.0 && sinks > 0.0 && along < 1.0 && at > 0.0 && at < 1.0).then_some((along, a + way * at));
    ends.into_iter().chain([beside]).flatten().min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Whether the ways of two packets come within `room` of each other: the same asked of either.
pub(crate) fn contend(a: &Packet, b: &Packet, room: f32) -> bool {
    let to_way = |p: Pos, (from, to): (Pos, Pos)| {
        let way = to - from;
        let along = ((p - from).dot(way) / way.dot(way).max(1e-12)).clamp(0.0, 1.0);
        p.distance(from + way * along)
    };
    let (one, other) = ((a.position, a.intention), (b.position, b.intention));
    let side = |p: Pos, (from, to): (Pos, Pos)| (to - from).x * (p - from).y - (to - from).y * (p - from).x;
    let cross = side(one.0, other) * side(one.1, other) < 0.0 && side(other.0, one) * side(other.1, one) < 0.0;
    let ends = [to_way(one.0, other), to_way(one.1, other), to_way(other.0, one), to_way(other.1, one)];
    room > 0.0 && (cross || ends.into_iter().any(|d| d < room))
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
        self.held() + (impulse - way * (constants.drag * self.mass)).dot(way) >= 0.0
    }

    /// What density leaves of its chance of going to `p`, and 0 where the mask ends before it.
    pub fn leave_of(&self, p: Pos, feedback: &[Feedback], constants: &Constants) -> f32 {
        let masks = masks(feedback);
        let shares = shares(&masks, constants);
        let open = end_of(&Packet { intention: p, ..*self }, &masks, &shares, constants, 0.0).is_empty();
        if open { thinned(self.position, p, &shares) } else { 0.0 }
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        let masks = masks(feedback);
        end_of(self, &masks, &shares(&masks, constants), constants, 0.0)
    }

    /// Picks where to go by chance, out of its cone with everything its cells lay over it. With no
    /// capacity to turn that is the likeliest place.
    fn pick(&self, shares: &[Share], constants: &Constants) -> Pos {
        let (likeliest, reach) = self.cone_with(self.impulse, constants);
        let draw = |n: u32| {
            // Drawn as often as `chance_of` says.
            let far = reach * (1.0 - (1.0 - self.chance(3 * n)).sqrt()).sqrt();
            let (sin, cos) = (self.chance(3 * n + 1) * std::f32::consts::TAU).sin_cos();
            likeliest + Pos::new(cos, sin) * far
        };
        let goes = |n: &u32, p: Pos| {
            self.affords(p - self.position, self.impulse, constants)
                && thinned(self.position, p, shares) > self.chance(3 * n + 2)
        };
        let draws = if reach > 0.0 { DRAWS } else { 0 };
        (0..draws).map(|n| (n, draw(n))).find(|(n, p)| goes(n, *p)).map_or(likeliest, |(_, p)| p)
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        let masks = masks(feedback);
        let shares = shares(&masks, constants);
        let picked = self.pick(&shares, constants);
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &masks, &shares, constants, 0.0);
        let Some(from) = stopped.first().map(|c| c.point) else {
            return Path { picked, to: picked, ..Path::default() };
        };
        let rest = picked - from;
        // Along one of them, where that doesn't head into another: between two there may be no way on.
        let beside = |c: &Constraint| rest - c.toward * rest.dot(c.toward).max(0.0);
        let clear = |way: &Pos| stopped.iter().all(|c| way.dot(c.toward) <= 1e-3 * way.length());
        let ways = stopped.iter().map(beside).filter(|way| way.length() > 1e-6 && clear(way));
        let along = ways.max_by(|a, b| a.length().total_cmp(&b.length())).and_then(|way| {
            let leg = Packet { position: from, intention: from + way, ..*self };
            // Only what the movement heads into can stop it, not what it is moving along.
            let then = end_of(&leg, &masks, &shares, constants, 1e-3);
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, self.impulse, constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, to, stopped, then }
    }

    /// Whether it goes before `other` where their ways contend. One that was in contention lately goes before one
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

    #[test]
    fn evaluate_room_holds_all_along_the_way_of_another() {
        let mut met = 0;
        for k in 0..3000 {
            let mut r = numbers(k);
            let mut spot = || Pos::new(r() - 0.5, r() - 0.5);
            let (a, b, from) = (spot(), spot(), spot() * 2.0);
            let path = spot().unit() * 0.57;
            let room = 0.1;
            let far = |t: f32| {
                let p = from + path * t;
                (0..=100).map(|n| p.distance(a + (b - a) * (n as f32 / 100.0))).fold(f32::MAX, f32::min)
            };
            if far(0.0) <= room {
                continue;
            }
            let first = (0..=1000).map(|n| n as f32 / 1000.0).find(|&t| far(t) < room - 1e-4);
            let got = near_a_way(from, path, (a, b), room);
            assert!(first.is_none() || got.is_some(), "{k}: missed it at {first:?}");
            if let Some((along, near)) = got {
                met += 1;
                assert!((far(along) - room).abs() < 2e-3, "{k}: {} at {along}", far(along));
                assert!((near.distance(from + path * along) - room).abs() < 1e-3, "{k}");
            }
        }
        assert!(met > 50, "{met}");
    }
}
