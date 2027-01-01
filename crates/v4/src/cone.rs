//! Masks, overlays and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints say where it ends, and the fields laid over it change the
//! odds. The packet has the final say: it picks by chance. A place past the end of the mask is one it
//! may well pick, and then it runs into what is there. Tipping the odds costs nothing and pushes nothing.

use crate::strays::Senses;
use std::sync::Arc;

use crate::cell::{Constraint, first_met};
use crate::density::{Share, first_saturated, saturation, shares};
use crate::packet::FARTHEST;
use crate::{Body, Constants, Feedback, Field, Impulse, Packet, Pos, Solid};

/// How many places in its cone a packet draws before it takes the likeliest.
const DRAWS: u32 = 16;
/// The numbers it draws after all of those.
pub(crate) const SENSED: u32 = 3 * DRAWS;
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
    /// Its density field, as it is: with the packet in it, if it is one of its own.
    pub density: Field,
    /// The impulses its fields lay over the mask, each a plain linear gradient: a place farther along one
    /// costs less to go to, and is likelier.
    pub overlays: Vec<Impulse>,
    /// What the packet senses of the density around it, where that matters.
    pub senses: Option<Senses>,
    /// What its density field stands for, to this packet. None if it stands as firm as a boundary.
    pub body: Option<Body>,
}

impl Mask {
    pub(crate) fn shifted(&self, by: Pos) -> Mask {
        Mask { by: self.by + by, density: self.density.shifted(by), ..self.clone() }
    }
}

/// The masks a packet has been given, laid over one another: a pile of gradients. The ones that can be in its way add up
/// to how saturated a place is, and the impulses, gravity's for now, lie over all of it. It answers with the same
/// functions that decide where the packet goes. There is no map behind it: a place is worked out when it is asked about.
pub struct Laid<'a> {
    packet: Packet,
    pub(crate) masks: Vec<&'a Mask>,
    /// All the impulses, each kind once, however many cells signal it.
    impulse: Pos,
    /// The way to each cell a mask is from, in the order of their shares, which come first.
    cells: Vec<Pos>,
    pub(crate) shares: Vec<Share<'a>>,
}

impl<'a> Laid<'a> {
    pub(crate) fn new(packet: &Packet, feedback: &'a [Feedback], constants: &Constants) -> Laid<'a> {
        let masks: Vec<&Mask> = feedback.iter().filter_map(|f| f.mask.as_ref()).collect();
        let all: Vec<&Impulse> = masks.iter().flat_map(|m| &m.overlays).collect();
        let first = |(n, i): (usize, &&Impulse)| !all[..n].iter().any(|o| o.kind == i.kind);
        let once = all.iter().enumerate().filter(|(n, i)| first((*n, i)));
        Laid {
            packet: *packet,
            impulse: once.fold(Pos::default(), |sum, (_, i)| sum + i.momentum),
            cells: masks.iter().map(|m| m.by).collect(),
            shares: shares(&masks, constants),
            masks,
        }
    }

    /// What its impulses push the packet with.
    pub fn impulse(&self) -> Pos {
        self.impulse
    }

    /// What it senses, where its cell lets it.
    pub(crate) fn senses(&self) -> Option<&'a Senses> {
        self.masks.iter().find_map(|m| m.senses.as_ref())
    }

    /// Which way it gets denser at the packet, and how fast, in shares of what is too dense: everything around it is one
    /// landscape, and this is its slope there.
    pub fn slope(&self) -> Pos {
        let p = self.packet.position;
        let near = self.shares.iter().filter(|s| s.at(p) > 0.0).map(|s| s.steepest(p));
        let own = self.senses().into_iter().flat_map(|s| s.fields.iter()).filter(|f| f.at(p) > 0.0);
        near.chain(own.map(|f| (f.origin - p).unit() * f.slope)).fold(Pos::default(), |all, s| all + s)
    }

    /// Whether its cell directs it out.
    pub(crate) fn stray(&self) -> bool {
        self.senses().is_some_and(|s| s.stray)
    }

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
pub(crate) fn end_of(leg: &Packet, shares: &[Share], graze: f32) -> Vec<Constraint> {
    first_met(first_saturated(shares, leg, graze).into_iter())
}

/// What the density laid over the masks leaves of the odds of going to `p`: the more it is over what is too dense
/// there than here, the less. Somewhere dense, but not too dense, is as likely as anywhere.
fn thinned(from: Pos, p: Pos, shares: &[Share]) -> f32 {
    let over = |p: Pos| (saturation(shares, p) - 1.0).max(0.0);
    1.0 / (1.0 + LEAN * (over(p) - over(from)).max(0.0))
}

impl Packet {
    /// Its cone, from its own state: everywhere it could get to in a phase with the energy it has, in a world with
    /// nothing in it. Moving somewhere and the change of velocity that takes are together all of that energy, so the
    /// cone is the circle from where it is to its naive heading, which this gives. With more energy it holds every place
    /// that it holds with less.
    pub fn cone(&self) -> Pos {
        self.cone_with(Pos::default())
    }

    /// Its cone with the impulses laid over it: its likeliest place is just where they would push the packet.
    pub fn cone_with(&self, impulse: Pos) -> Pos {
        self.position + ((self.momentum + impulse * 0.5) * (1.0 / self.mass)).at_most(FARTHEST)
    }

    /// How far it could go in the direction `way`, of length 1, with `impulse` laid over its cone.
    pub fn reach(&self, way: Pos, impulse: Pos) -> f32 {
        (self.cone_with(impulse) - self.position).dot(way).max(0.0)
    }

    /// Its chance of going the way to `p`, however far that is, with `impulse` laid over its cone: 1 straight ahead,
    /// falling with how much of a turn it is to 0 where it couldn't afford to go. The less its capacity to turn, the
    /// sooner it falls.
    pub fn chance_of(&self, p: Pos, impulse: Pos, constants: &Constants) -> f32 {
        let (way, ahead) = (p - self.position, self.cone_with(impulse) - self.position);
        let cos = way.unit().dot(ahead.unit());
        if way.length() > self.reach(way.unit(), impulse) + 1e-6 || cos <= 0.0 {
            return 0.0;
        }
        straightness(cos, std::f32::consts::FRAC_PI_2, constants.turn).exp()
    }

    /// Whether it has the momentum to move by `way`: moving costs, and so does going against its impulses.
    pub(crate) fn affords(&self, way: Pos, impulse: Pos, constants: &Constants) -> bool {
        self.held() + (impulse - way * (constants.drag_on(self.mass) * self.mass)).dot(way) >= 0.0
    }

    /// The masks its cells give it, laid over one another.
    pub fn laid<'a>(&self, feedback: &'a [Feedback], constants: &Constants) -> Laid<'a> {
        Laid::new(self, feedback, constants)
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        end_of(self, &Laid::new(self, feedback, constants).shares, 0.0)
    }

    /// Picks where to go by chance, out of its cone with everything its cells lay over it. With no
    /// capacity to turn that is the likeliest place.
    pub(crate) fn pick(&self, mask: &Laid, constants: &Constants) -> Pos {
        let likeliest = self.cone_with(mask.impulse);
        let ahead = likeliest - self.position;
        let draw = |n: u32| {
            // Drawn as often as `chance_of` says.
            let off = 1.0 - self.chance(3 * n).powf(constants.turn / (1.0 + constants.turn));
            let side = if self.chance(3 * n + 1) < 0.5 { -1.0 } else { 1.0 };
            let (sin, cos) = (side * off * std::f32::consts::FRAC_PI_2).sin_cos();
            self.position + Pos::new(ahead.x * cos - ahead.y * sin, ahead.x * sin + ahead.y * cos) * cos
        };
        let goes = |n: &u32, p: Pos| {
            self.affords(p - self.position, mask.impulse, constants)
                && thinned(self.position, p, &mask.shares) > self.chance(3 * n + 2)
        };
        let draws = if constants.turn > 0.0 { DRAWS } else { 0 };
        (0..draws).map(|n| (n, draw(n))).find(|(n, p)| goes(n, *p)).map_or(likeliest, |(_, p)| p)
    }

    /// What it draws where two are alike in everything a cell goes by.
    pub(crate) fn lot(&self) -> f32 {
        self.chance(SENSED + 1)
    }

    /// A number from 0 to 1 that nothing else about the packet tells: a hash of its state and `salt`.
    pub(crate) fn chance(&self, salt: u32) -> f32 {
        let (p, m) = (self.position, self.momentum);
        let state = [p.x.to_bits(), p.y.to_bits(), m.x.to_bits(), m.y.to_bits(), self.phase, self.twin, salt];
        (hash(state) >> 8) as f32 / (1 << 24) as f32
    }
}

/// The odds of a way by the cosine of how much of a turn it is, as their logarithm: they fall evenly to nothing at
/// `most`, and by the less capacity to turn there is, the more often over.
fn straightness(cos: f32, most: f32, turn: f32) -> f32 {
    (1.0 - cos.clamp(-1.0, 1.0).acos() / most).max(1e-6).ln() / turn.max(1e-6)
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
