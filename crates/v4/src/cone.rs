//! Masks, overlays and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints say where it ends, and the fields laid over it change the
//! odds. The packet has the final say: it picks by chance. A place past the end of the mask is one it
//! may well pick, and then it runs into what is there. Tipping the odds costs nothing and pushes nothing.

use std::sync::Arc;

use crate::cell::{Constraint, first_met};
use crate::density::{Share, first_over, first_saturated, saturation, shares, still};
use crate::packet::FARTHEST;
use crate::{Body, Constants, Feedback, Field, Impulse, Packet, Pos, Solid};

/// What a packet at rest has at most, in grants of gravity's: twice the energy of one, so it may still hop on it.
const RESTING: f32 = 2.0;

/// How many places in its cone a packet draws before it takes the likeliest.
const DRAWS: u32 = 16;
/// The first number it draws for its way by what it senses, after all of those, and how many rays it casts.
const SENSED: u32 = 3 * DRAWS;
const RAYS: u32 = 12;
/// How much denser than where the packet is a ray may still get, over what is too dense.
const HAIR: f32 = 0.002;
/// How much more the first of the strays leans than a native.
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

/// The density around a packet, as its cell perceives it: a value at every point, so between any two of them a way
/// toward less dense. A pile of fields, worked out only where the packet asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Senses {
    /// Whether it is a stray, which its cell directs out: there is no room for it with the natives, or it is in the
    /// spot of one.
    pub stray: bool,
    /// How soon it goes, among the strays around: 1 for the one that has been a stray for longest.
    pub priority: f32,
    pub fields: Arc<[Field]>,
    /// What nudges a native away from the others too close to it. It only makes ways toward them worth less: how dense it
    /// is, and how far the packet may go, is up to `fields`.
    pub nudges: Arc<[Field]>,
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

/// Everywhere a packet could go with what it has, whichever way: its cone with the mask over it, as rays from where it
/// is. It is no picture of them: a ray is worked out when it is asked about. The packet casts some, asks what each is
/// worth and picks one by chance, the likelier the more it is worth, and goes to its end. So whatever changes the
/// region changes what gets picked, and there is always something to pick.
pub struct Region<'a> {
    packet: Packet,
    /// Its naive heading.
    ahead: Pos,
    /// How far it could go in a phase.
    reach: f32,
    /// How strongly it leans toward less dense.
    lean: f32,
    /// The momentum it can go on, as an amount, and what drag takes of it for every cell it goes.
    held: f32,
    drag: f32,
    /// How dense it is where the packet is, over what is too dense, and which way that grows, and how fast.
    here: f32,
    grows: Pos,
    /// Whether nothing solid is near enough to count, and no field starts or ends within reach.
    plain: bool,
    fields: Vec<Share<'a>>,
    nudges: Vec<Share<'a>>,
    solid: Vec<Share<'a>>,
    /// Its capacity to turn. Its cell turns it, so that is all there is, right around too, unless there is no chance.
    turn: f32,
}

/// One way a packet could go, as far as that is open to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub to: Pos,
    /// The chance that the packet picks it.
    pub chance: f32,
}

impl<'a> Region<'a> {
    fn new(packet: &Packet, senses: &Senses, solid: Vec<Share<'a>>, constants: &Constants) -> Region<'a> {
        // What gravity grants one that is held up goes into its way out, if it was told to go.
        let has = if senses.stray { packet.granted() } else { *packet };
        let ahead = has.cone_with(packet.impulse) - packet.position;
        // A stray leans on it more, by its priority.
        let told = if senses.stray { MOST_LEAN * senses.priority } else { 1.0 };
        let fields: Vec<Share> = senses.fields.iter().map(|f| Share::of_cell(f.origin, *f, constants)).collect();
        let nudges = senses.nudges.iter().map(|f| Share::of_cell(f.origin, *f, constants)).collect();
        let (p, reach) = (packet.position, ahead.length());
        let plain = solid.iter().all(|s| s.out_of_reach(p, reach))
            && fields.iter().all(|s| s.out_of_reach(p, reach) || s.all_around(p, reach));
        let mut region = Region {
            packet: *packet,
            ahead: ahead.unit(),
            reach,
            lean: constants.easing * told,
            held: has.held(),
            drag: constants.drag_on(packet.mass) * packet.mass,
            here: 0.0,
            grows: Pos::default(),
            plain,
            fields,
            nudges,
            solid,
            turn: if constants.turn > 0.0 { 1.0 } else { 0.0 },
        };
        (region.here, region.grows) = (region.dense(p), region.gradient(p));
        region
    }

    /// How dense it is at `p`, over what is too dense.
    pub fn dense(&self, p: Pos) -> f32 {
        let cells = self.fields.iter().map(|f| f.at(p).max(0.0)).sum::<f32>();
        if self.plain { cells } else { cells + saturation(&self.solid, p).max(0.0) }
    }

    /// Which way the cells' density grows the most at `p`, and how fast.
    fn gradient(&self, p: Pos) -> Pos {
        self.fields.iter().filter(|f| f.at(p) > 0.0).fold(Pos::default(), |all, f| all + f.steepest(p))
    }

    /// How far it could go in a phase.
    pub fn reach(&self) -> f32 {
        self.reach
    }

    /// Where the ray that way ends: as far as the packet can afford to go, up to something solid, or to where it gets
    /// denser than the limit. If it is over the limit where the packet is, then to where it gets denser than there: by a
    /// hair, so that even at the bottom of a dip there is a little way to go.
    pub fn cast(&self, way: Pos) -> Pos {
        let p = self.packet.position;
        let tug = self.packet.impulse.dot(way);
        let affords = if self.drag > 0.0 {
            (tug + (tug * tug + 4.0 * self.drag * self.held).sqrt()) / (2.0 * self.drag)
        } else if tug < 0.0 {
            self.held / -tug
        } else {
            f32::MAX
        };
        let far = self.reach.min(affords);
        let limit = self.here.max(1.0) + HAIR;
        if !self.plain {
            let leg = Packet { intention: p + way * far, ..self.packet };
            let along = |met: Vec<Constraint>| met.iter().map(|c| c.along).fold(1.0, f32::min);
            let solid = along(end_of(&leg, &self.solid, 0.0));
            let shares = [&self.fields[..], &self.solid].concat();
            return p + way * (far * solid.min(along(first_over(&shares, &leg, limit))));
        }
        // With none of them starting or ending here, the fields add up to a hill that never curves upward, so a tangent
        // to it never oversteps.
        let (mut at, mut left, mut steep) = (0.0, limit - self.here, self.grows.dot(way));
        for _ in 0..8 {
            if steep <= 0.0 || left >= steep * (far - at) {
                return p + way * far;
            }
            at += left / steep;
            (left, steep) = (limit - self.dense(p + way * at), self.gradient(p + way * at).dot(way));
            if left < 1e-6 {
                break;
            }
        }
        p + way * at
    }

    /// What a ray to `to` is worth, as the logarithm of its odds. By the cone, the most straight ahead, and less the
    /// more of a turn it is. The mask makes it worth more the farther it goes, and the less dense it gets on the way.
    pub fn worth(&self, to: Pos) -> f32 {
        let way = to - self.packet.position;
        let long = way.length().max(1e-9);
        let nudged = |p: Pos| self.nudges.iter().map(|f| f.at(p).max(0.0)).sum::<f32>();
        let from = self.here + nudged(self.packet.position);
        let less = (from - self.dense(to) - nudged(to)) / self.reach.max(1e-9);
        let turn = straightness(way.dot(self.ahead) / long, std::f32::consts::PI, self.turn);
        self.lean * LEAN * less + turn + (long / self.reach.max(1e-9)).ln()
    }

    /// The rays it casts, straight ahead first, with the chance of each to be picked. The others go all around from an
    /// angle that chance turns, closest together near straight ahead, where its cone is. Each stands for the slice
    /// between it and the next, and counts for as much as that is wide.
    pub fn rays(&self) -> Vec<Ray> {
        const EACH: f32 = 2.0 / (RAYS - 1) as f32;
        let from = self.packet.chance(SENSED + 1);
        let around = (0..RAYS - 1).map(|n| (n as f32 + from) * EACH - 1.0).map(|s| {
            let (sin, cos) = (std::f32::consts::PI * s * s.abs()).sin_cos();
            let way = Pos::new(self.ahead.x * cos - self.ahead.y * sin, self.ahead.x * sin + self.ahead.y * cos);
            (way, s.abs())
        });
        let ends = std::iter::once((self.ahead, EACH * 0.25)).chain(around).map(|(way, wide)| (self.cast(way), wide));
        let mut all: Vec<Ray> = ends
            .filter(|(to, _)| *to != self.packet.position)
            .map(|(to, wide)| Ray { to, chance: self.worth(to) + wide.max(1e-6).ln() })
            .collect();
        let most = all.iter().map(|r| r.chance).fold(f32::NEG_INFINITY, f32::max);
        all.iter_mut().for_each(|r| r.chance = (r.chance - most).exp());
        let sum: f32 = all.iter().map(|r| r.chance).sum();
        all.iter_mut().for_each(|r| r.chance /= sum);
        all
    }

    /// Where the ray it picks ends. Shut in by something solid on every side, it is where it can be.
    fn pick(&self) -> Pos {
        let all = self.rays();
        let mut left = self.packet.chance(SENSED);
        let mut passed = |chance: f32| {
            left -= chance;
            left <= 0.0
        };
        all.iter().find(|r| passed(r.chance)).or(all.last()).map_or(self.packet.position, |r| r.to)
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
    fn affords(&self, way: Pos, impulse: Pos, constants: &Constants) -> bool {
        self.held() + (impulse - way * (constants.drag_on(self.mass) * self.mass)).dot(way) >= 0.0
    }

    /// The masks its cells give it, laid over one another, for looking at them the way it does.
    pub fn laid<'a>(&self, feedback: &'a [Feedback], constants: &Constants) -> Laid<'a> {
        let masks = masks(feedback);
        let cells = masks.iter().map(|m| m.by).collect();
        Laid { packet: *self, cells, shares: shares(&masks, constants) }
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        end_of(self, &self.laid(feedback, constants).shares, 0.0)
    }

    /// Picks where to go by chance, out of its cone with everything its cells lay over it. With no
    /// capacity to turn that is the likeliest place.
    fn pick(&self, shares: &[Share], constants: &Constants) -> Pos {
        let likeliest = self.cone_with(self.impulse);
        let ahead = likeliest - self.position;
        let draw = |n: u32| {
            // Drawn as often as `chance_of` says.
            let off = 1.0 - self.chance(3 * n).powf(constants.turn / (1.0 + constants.turn));
            let side = if self.chance(3 * n + 1) < 0.5 { -1.0 } else { 1.0 };
            let (sin, cos) = (side * off * std::f32::consts::FRAC_PI_2).sin_cos();
            self.position + Pos::new(ahead.x * cos - ahead.y * sin, ahead.x * sin + ahead.y * cos) * cos
        };
        let goes = |n: &u32, p: Pos| {
            self.affords(p - self.position, self.impulse, constants)
                && thinned(self.position, p, shares) > self.chance(3 * n + 2)
        };
        let draws = if constants.turn > 0.0 { DRAWS } else { 0 };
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

    /// Its region, where its cell lets it sense the density: None elsewhere.
    pub fn region<'a>(&self, feedback: &'a [Feedback], constants: &Constants) -> Option<Region<'a>> {
        let masks = masks(feedback);
        let senses = masks.iter().find_map(|m| m.senses.as_ref())?;
        let solid = masks.iter().flat_map(|m| still(&m.solids, &m.slate, m.by, constants)).collect();
        Some(Region::new(self, senses, solid, constants))
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        if let Some(region) = self.region(feedback, constants) {
            let picked = region.pick();
            return Path { picked, to: picked, eased: true, ..Path::default() };
        }
        let laid = self.laid(feedback, constants);
        let picked = self.pick(&laid.shares, constants);
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &laid.shares, 0.0);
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
            let mut then = end_of(&leg, &laid.shares, 1e-3);
            // It is up against what stopped it, which takes any push back into it: what is left goes along that.
            for c in &mut then {
                let along = |toward: Pos, by: &Constraint| toward - by.toward * toward.dot(by.toward).min(0.0);
                c.toward = stopped.iter().fold(c.toward, along).unit();
            }
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, self.impulse, constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, to, stopped, then, eased: false }
    }

    /// What it draws where two are alike in everything a cell goes by.
    pub(crate) fn lot(&self) -> f32 {
        self.chance(SENSED + RAYS)
    }

    /// A number from 0 to 1 that nothing else about the packet tells: a hash of its state and `salt`.
    fn chance(&self, salt: u32) -> f32 {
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
