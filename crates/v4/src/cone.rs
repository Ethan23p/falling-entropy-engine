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
/// The first number it draws for its way out of an over-dense cell, after all of those.
const EASED: u32 = 3 * DRAWS;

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
    /// If the packet's cell is over-dense and would rather have it elsewhere: the bias it gives its mask.
    pub way_out: Option<WayOut>,
    /// What its density field stands for, to this packet. None if it stands as firm as a boundary.
    pub body: Option<Body>,
}

/// How an over-dense cell biases the mask of one of its packets toward somewhere less dense. The packet still
/// decides for itself: it picks, by chance, out of everywhere it could end up with what it has.
#[derive(Clone, Debug, PartialEq)]
pub struct WayOut {
    /// How likely it is to take it.
    pub odds: f32,
    /// Every density field its cell reads, with the packet's own mass left out.
    pub fields: Arc<[Field]>,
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
    /// Whether it took the way out that its over-dense cell gave it.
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

    /// The way out of its over-dense cell, if it takes it. With what it has it could end up anywhere this far from
    /// where it is, whichever way, the likelier the nearer to where it was heading, down to next to nothing right
    /// behind it. That is cut down to where it is less dense than here, with nothing solid on the way, and biased: the
    /// less dense a place, the likelier. So it never leads anywhere denser.
    fn eased(&self, masks: &[&Mask], constants: &Constants) -> Option<Pos> {
        let out = masks.iter().find_map(|m| m.way_out.as_ref())?;
        if self.chance(EASED) >= out.odds {
            return None;
        }
        let solid: Vec<Share> = masks.iter().flat_map(|m| still(&m.solids, &m.slate, m.by, constants)).collect();
        let part = 1.0 / (3.0 * constants.dense);
        let dense =
            |p: Pos| out.fields.iter().map(|f| f.at(p).max(0.0)).sum::<f32>() * part + saturation(&solid, p).max(0.0);
        let likeliest = self.cone_with(self.impulse, constants).0;
        let (here, far) = (dense(self.position), likeliest.distance(self.position));
        let place = |n: u32| {
            let (sin, cos) = (self.chance(EASED + 3 * n + 1) * std::f32::consts::TAU).sin_cos();
            let p = self.position + Pos::new(cos, sin) * (far * self.chance(EASED + 3 * n + 2).sqrt());
            let (less, leg) = (here - dense(p), Packet { intention: p, ..*self });
            let open = less > 0.0 && self.affords(p - self.position, self.impulse, constants);
            (open && end_of(&leg, &solid, 0.0).is_empty())
                .then(|| (n, p, less * (1.0 - p.distance(likeliest) / (2.0 * far)).max(0.0)))
        };
        let places: Vec<(u32, Pos, f32)> = (0..DRAWS).filter_map(place).collect();
        let most = places.iter().map(|(_, _, odds)| *odds).fold(0.0, f32::max);
        places.iter().find(|(n, _, odds)| odds / most > self.chance(EASED + 3 * n + 3)).map(|(_, p, _)| *p)
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        let masks = masks(feedback);
        if let Some(picked) = self.eased(&masks, constants) {
            return Path { picked, to: picked, eased: true, ..Path::default() };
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
        self.chance(EASED + 3 * DRAWS + 1)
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
