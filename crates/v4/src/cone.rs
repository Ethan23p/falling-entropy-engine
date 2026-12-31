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

/// What a packet at rest has at most, in grants of gravity's: twice the energy of one, so it may still hop on it.
const RESTING: f32 = 2.0;

/// How many places in its cone a packet draws before it takes the likeliest.
const DRAWS: u32 = 16;
/// The first number it draws for its way by what it senses, after all of those, and how many ways it looks at.
const SENSED: u32 = 3 * DRAWS;
const WAYS: u32 = 24;
/// The most that being told to leave counts for.
const MOST_LEAN: f32 = 4.0;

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
    /// The impulses its fields lay over the mask, each a plain linear gradient: a place farther along one
    /// costs less to go to, and is likelier.
    pub overlays: Vec<Impulse>,
    /// What the packet senses of the density around it, where that matters.
    pub senses: Option<Senses>,
    /// What its density field stands for, to this packet. None if it stands as firm as a boundary.
    pub body: Option<Body>,
}

/// The density around a packet, as its cell perceives it: a value at every point, so between any two of them a way
/// toward less dense. A pile of fields, worked out only where the packet asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Senses {
    /// Whether the packet is somewhere too dense already. Then density isn't in its way, and only tips its odds.
    pub inside: bool,
    /// Whether its cell has told it to move: it is too many there, or in another one's spot.
    pub unwanted: bool,
    pub fields: Arc<[Field]>,
    /// The ways to the neighbours that reject it: with it they would be denser than its own cell is.
    pub rejects: Arc<[Pos]>,
}

impl Mask {
    pub(crate) fn shifted(&self, by: Pos) -> Mask {
        Mask { by: self.by + by, density: self.density.shifted(by), ..self.clone() }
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
    /// Whether it went by the density it senses: then its momentum follows the way it picked.
    pub eased: bool,
}

/// The masks a packet has been given, laid over one another. It answers with the same functions that decide
/// where the packet goes. There is no map behind it: a place is worked out when it is asked about.
pub struct Laid<'a> {
    packet: Packet,
    /// The way to each cell a mask is from, in the order of their shares, which come first.
    cells: Vec<Pos>,
    shares: Vec<Share<'a>>,
}

impl Laid<'_> {
    /// The way to each cell a mask is from, the packet's own first.
    pub fn cells(&self) -> &[Pos] {
        &self.cells
    }

    /// What the density field of the `n`th cell adds to how saturated `p` is.
    pub fn cell(&self, n: usize, p: Pos) -> f32 {
        self.shares[n].at(p).max(0.0)
    }

    /// What everything that holds still adds: edges, solids and slate.
    pub fn still(&self, p: Pos) -> f32 {
        saturation(&self.shares[self.cells.len()..], p)
    }

    /// How saturated `p` is by all of them together. At 1 it is too dense.
    pub fn saturation(&self, p: Pos) -> f32 {
        saturation(&self.shares, p)
    }

    /// What density leaves of the odds of picking `p`: all of them, unless it is too dense there.
    pub fn odds(&self, p: Pos) -> f32 {
        thinned(self.packet.position, p, &self.shares)
    }

    /// Where the mask ends on the straight way to `p`. None if `p` is open to the packet.
    pub fn end(&self, p: Pos) -> Option<Pos> {
        end_of(&Packet { intention: p, ..self.packet }, &self.shares, 0.0).first().map(|c| c.point)
    }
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
        self.held() + (impulse - way * (constants.drag_on(self.mass) * self.mass)).dot(way) >= 0.0
    }

    /// The masks its cells give it, laid over one another, for looking at them the way it does.
    pub fn laid<'a>(&self, feedback: &'a [Feedback], constants: &Constants) -> Laid<'a> {
        let masks = masks(feedback);
        Laid { packet: *self, cells: masks.iter().map(|m| m.by).collect(), shares: shares(&masks, constants) }
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        let masks = masks(feedback);
        end_of(self, &shares(&masks, constants), 0.0)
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

    /// The packet with what gravity grants it this phase, if that is more than it has: what its cell turns toward its
    /// way out. Never more than one grant, however long it has been held up.
    pub(crate) fn granted(&self) -> Packet {
        if self.held() >= 0.5 * self.impulse.dot(self.impulse) / self.mass {
            return *self;
        }
        Packet { momentum: self.impulse, ..*self }
    }

    /// Whether it has next to nothing but what gravity grants it.
    pub(crate) fn resting(&self) -> bool {
        self.held() <= RESTING * 0.5 * self.impulse.dot(self.impulse) / self.mass
    }

    /// Picks where to go out of its whole cone, by the density it senses there. The cone is everywhere it could go
    /// with what it has, whichever way: likeliest straight ahead, and the less likely the more of a turn it takes. It
    /// is about the way, not how far: what is behind something solid is cut out with it. The mask over it tips the
    /// odds by how steeply it gets less dense that way. Nowhere denser than here is left, nor any cell that rejects it,
    /// so nothing ever gets denser by this. None if everything is cut out: then it is held up.
    fn sense(&self, senses: &Senses, solid: &[Share], constants: &Constants) -> Option<Pos> {
        // What gravity grants one that is held up goes into its way out, if it was told to go.
        let has = if senses.unwanted { self.granted() } else { *self };
        let part = 1.0 / (3.0 * constants.dense);
        let dense =
            |p: Pos| senses.fields.iter().map(|f| f.at(p).max(0.0)).sum::<f32>() * part + saturation(solid, p).max(0.0);
        let ahead = has.cone_with(self.impulse, constants).0 - self.position;
        let (here, far) = (dense(self.position), ahead.length());
        // One it was told to leave leans on it more, the longer it has been told.
        let lean = constants.easing * if senses.unwanted { 1.0 + self.score as f32 } else { 1.0 }.min(MOST_LEAN);
        let odds = |way: Pos| {
            let p = self.position + way;
            let leg = Packet { intention: p, ..*self };
            let less = here - dense(p);
            // Every place is in the region of the cell it is nearest to.
            let rejected = senses.rejects.iter().any(|c| p.distance(*c) < p.length());
            if less <= 0.0
                || rejected
                || !has.affords(way, self.impulse, constants)
                || !end_of(&leg, solid, 0.0).is_empty()
            {
                return None;
            }
            let turn = (way - ahead).length() / constants.turn.max(1e-6);
            Some((p, lean * LEAN * less / far - turn))
        };
        let any = |n: u32| {
            let (sin, cos) = (self.chance(SENSED + n) * std::f32::consts::TAU).sin_cos();
            odds(Pos::new(cos, sin) * far)
        };
        let all: Vec<(Pos, f32)> = odds(ahead).into_iter().chain((1..WAYS).filter_map(any)).collect();
        let most = all.iter().map(|(_, o)| *o).fold(f32::NEG_INFINITY, f32::max);
        let share = |o: f32| (o - most).exp();
        let mut left = self.chance(SENSED) * all.iter().map(|(_, o)| share(*o)).sum::<f32>();
        let mut passed = |o: f32| {
            left -= share(o);
            left <= 0.0
        };
        all.iter().find(|(_, o)| passed(*o)).or(all.last()).map(|(p, _)| *p)
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        let masks = masks(feedback);
        if let Some(senses) = masks.iter().find_map(|m| m.senses.as_ref()) {
            let solid: Vec<Share> = masks.iter().flat_map(|m| still(&m.solids, &m.slate, m.by, constants)).collect();
            if let Some(picked) = self.sense(senses, &solid, constants) {
                let open = senses.inside
                    || end_of(&Packet { intention: picked, ..*self }, &shares(&masks, constants), 0.0).is_empty();
                if open {
                    return Path { picked, to: picked, eased: true, ..Path::default() };
                }
            }
        }
        let shares = shares(&masks, constants);
        let picked = self.pick(&shares, constants);
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &shares, 0.0);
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
            let then = end_of(&leg, &shares, 1e-3);
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, self.impulse, constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, to, stopped, then, eased: false }
    }

    /// What it draws where two are alike in everything a cell goes by.
    pub(crate) fn lot(&self) -> f32 {
        self.chance(SENSED + WAYS)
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
