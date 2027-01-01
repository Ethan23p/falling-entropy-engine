//! Over-dense cells ease their packets out: a cell keeps its natives and directs the strays. The idea is Ethan's; it isn't
//! on the board, and the score, the lean and the nudges are how we made it work. So it is kept apart from the rest of the
//! model. All of it reaches a packet through its mask, as `Senses`.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::cone::{Laid, SENSED};
use crate::{Cell, Constants, Field, Neighbour, Packet, Pos};

/// As high as a stray's score counts. Past that they are all alike.
pub const MOST_STRAY: u32 = 7;

/// What a packet at rest has at most, in grants of gravity's: twice the energy of one, so it may still hop on it.
const RESTING: f32 = 2.0;

/// The density around a packet, as its cell perceives it: a value at every point, so between any two of them a way
/// toward less dense. A pile of fields, worked out only where the packet asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Senses {
    /// Whether it is a stray, which its cell directs out: there is no room for it with the natives, or it is in the
    /// spot of one.
    pub stray: bool,
    /// How soon it goes, among the strays around: 1 for the one that has been a stray for longest.
    pub priority: f32,
    /// Little fields of its own, in shares of what is too dense: what nudges a native away from the others too close to
    /// it, and the spot it shares with a better native.
    pub fields: Arc<[Field]>,
}

impl Cell {
    /// How far from its center of mass one of its packets could be a phase from now. The closest and slowest make the
    /// best natives.
    fn roams(&self, packet: &Packet) -> f32 {
        packet.position.distance(self.density().origin) + packet.velocity().length()
    }

    /// Which packets are strays, in the order this cell has them cached, given those that share a spot with a better
    /// native. The rest are its natives.
    ///
    /// It aims for as much mass as its limit has room for, and picks its natives up to that, the best ones first. One
    /// is a stray when there is no room for all of it with the natives picked already. A packet by itself stays, however
    /// heavy it is. The cell never tries to get denser.
    pub(crate) fn strays(&self, neighbours: &[Neighbour], beside: &[Option<Pos>], constants: &Constants) -> Vec<bool> {
        let mut strays: Vec<bool> = beside.iter().map(Option::is_some).collect();
        let mine = Field::local_density(&self.cached);
        let around: f32 = neighbours.iter().map(|n| n.cell.density().shifted(n.way).at(mine.origin).max(0.0)).sum();
        let room = 3.0 * constants.full * constants.dense - around;
        if mine.value <= room {
            return strays;
        }
        let mut all: Vec<(usize, &Packet)> = self.cached.iter().enumerate().filter(|(k, _)| !strays[*k]).collect();
        all.sort_by(|(_, a), (_, b)| self.roams(a).total_cmp(&self.roams(b)).then(a.lot().total_cmp(&b.lot())));
        let mut kept = 0.0;
        for (k, p) in all {
            strays[k] = kept > 0.0 && kept + p.mass > room;
            kept += if strays[k] { 0.0 } else { p.mass };
        }
        strays
    }

    /// Where the packet is that this one shares a spot with, if that is the better native: two inside each other are
    /// never both natives. Whichever cells they are in, both work it out from the same published state, so exactly one
    /// of the two is a stray.
    pub(crate) fn beside(&self, neighbours: &[Neighbour], packet: &Packet, constants: &Constants) -> Option<Pos> {
        let mine = self.roams(packet);
        let near = |n: Neighbour| {
            let stays = move |q: &&Packet| {
                (q.position + n.way).distance(packet.position) < constants.apart && {
                    let by_lot = n.cell.roams(q).total_cmp(&mine).then_with(|| q.lot().total_cmp(&packet.lot()));
                    by_lot.then(q.twin.cmp(&packet.twin)) == Ordering::Less
                }
            };
            n.cell.cached.iter().find(stays).map(|q| q.position + n.way)
        };
        self.and(neighbours).find_map(near)
    }

    /// What nudges one of its natives: a little field around each of the others closer to it than their set distance,
    /// only in its own mask. The distance goes by mass: at `Constants::spacing` 1, it is how far apart packets are when
    /// they fill a cell to what it has room for, evenly. Strays don't count, they are on their way out.
    fn nudges(&self, k: usize, strays: &[bool], constants: &Constants) -> Vec<Field> {
        let (packet, room) = (&self.cached[k], 3.0 * constants.full * constants.dense);
        let half = |p: &Packet| 0.5 * constants.spacing * (p.mass / room).sqrt();
        let others = self.cached.iter().enumerate().filter(|(n, _)| *n != k && !strays[*n]);
        let nudge = |(_, q): (usize, &Packet)| {
            let far = half(q) + half(packet);
            let value = constants.nudge;
            let near = value > 0.0 && q.position.distance(packet.position) < far;
            near.then(|| Field { value, slope: value / far, origin: q.position, ..Field::local_density([]) })
        };
        others.filter_map(nudge).collect()
    }

    /// What one of its packets senses of the density around it: every density field this cell reads, just as they are,
    /// with the packet in them, and never flattened, however dense it is. Only where that matters: in a place that is too
    /// dense, for a stray, and for a native too close to another.
    pub(crate) fn senses(
        &self,
        neighbours: &[Neighbour],
        k: usize,
        strays: &[bool],
        beside: Option<Pos>,
        constants: &Constants,
    ) -> Option<Senses> {
        let (packet, stray) = (&self.cached[k], strays[k]);
        let nudges = if stray { Vec::new() } else { self.nudges(k, strays, constants) };
        // A native at rest is where it belongs. One on the move still reads which way it gets less dense.
        if !stray && nudges.is_empty() && packet.resting(self.impulse_on(packet)) {
            return None;
        }
        let here =
            self.and(neighbours).map(|n| n.cell.density().shifted(n.way).at(packet.position).max(0.0)).sum::<f32>();
        let inside = here >= 3.0 * constants.full * constants.dense;
        if !inside && !stray && nudges.is_empty() {
            return None;
        }
        // One more little field, only for this packet: the spot that is taken.
        let value = 1.0;
        let spot = |p| Field { value, slope: value / constants.apart, origin: p, ..Field::local_density([]) };
        let fields: Vec<Field> = nudges.into_iter().chain(beside.map(spot)).collect();
        // Which of the strays goes first is between it and those around: the ones that have been strays for longest.
        let most = self.and(neighbours).flat_map(|n| &n.cell.cached).map(|q| q.score).max().unwrap_or(0);
        let priority = (1 + packet.score) as f32 / (1 + most) as f32;
        Some(Senses { stray, priority, fields: fields.into() })
    }
}

impl Packet {
    /// Its momentum turned toward less dense: the more the steeper the slope of the density is where it is, and never past
    /// straight down it. There is as much of it as before. If it heads straight up the slope, chance picks the side.
    pub(crate) fn headed(&self, mask: &Laid, constants: &Constants) -> Pos {
        let (slope, ahead) = (mask.slope(), self.momentum.unit());
        let down = slope.unit() * -1.0;
        let priority = mask.senses().map_or(0.0, |s| s.priority);
        let side = ahead.x * down.y - ahead.y * down.x;
        let all = side.abs().atan2(ahead.dot(down));
        let side = if side.abs() > 1e-4 { side } else { self.chance(SENSED) - 0.5 };
        let by = all.min(constants.easing * priority * slope.length()) * side.signum();
        let (sin, cos) = by.sin_cos();
        Pos::new(ahead.x * cos - ahead.y * sin, ahead.x * sin + ahead.y * cos) * self.momentum.length()
    }

    /// The packet with what gravity grants it this phase, if that is more than it has: what its cell turns toward its
    /// way out. Never more than one grant, however long it has been held up.
    pub(crate) fn granted(&self, impulse: Pos) -> Packet {
        if self.held() >= 0.5 * impulse.dot(impulse) / self.mass {
            return *self;
        }
        Packet { momentum: impulse, ..*self }
    }

    /// Whether it has next to nothing but what gravity grants it.
    pub(crate) fn resting(&self, impulse: Pos) -> bool {
        self.held() <= RESTING * 0.5 * impulse.dot(impulse) / self.mass
    }

    /// Its score after a phase: one more for one it was a stray, one less for one it wasn't.
    pub(crate) fn scored(&self, stray: bool) -> u32 {
        if stray { (self.score + 1).min(MOST_STRAY) } else { self.score.saturating_sub(1) }
    }
}
