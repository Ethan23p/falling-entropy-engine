//! Masks, fields and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints cut parts of the cone out, and fields laid over the rest
//! change the odds. The packet has the final say: it picks by chance.

use crate::cell::{Constraint, Obstruction, boundary, first_too_dense, inside};
use crate::{Constants, Feedback, Field, Packet, Pos};

/// How many places in its cone a packet draws before it takes all of it to be cut out.
const DRAWS: u32 = 16;

/// What a cell tells one packet about where it can go: all of it the cell's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    /// The way to the cell whose it is.
    pub by: Pos,
    /// The ways to its neighbours, from there.
    pub sides: Vec<Pos>,
    /// Its boundary fields.
    pub edges: Vec<Field>,
    /// Its density field, with the packet's own mass left out.
    pub density: Field,
    /// Where each of the other packets in its region is, and where it means to be.
    pub others: Vec<(Pos, Pos)>,
}

impl Mask {
    pub(crate) fn shifted(&self, by: Pos) -> Mask {
        Mask {
            by: self.by + by,
            sides: self.sides.clone(),
            edges: self.edges.iter().map(|f| f.shifted(by)).collect(),
            density: self.density.shifted(by),
            others: self.others.iter().map(|(is, will)| (*is + by, *will + by)).collect(),
        }
    }

    /// Whether the packet would meet the play field's boundary in this cell on its way.
    fn ends(&self, leg: &Packet) -> bool {
        let mine = |c: &Constraint| inside(c.point, self.by, &self.sides, self.edges.iter());
        self.edges.iter().filter_map(|f| boundary(f, leg)).any(|c| mine(&c))
    }
}

/// How opaque the masks are where `leg` leads, 0 to 1. Hard constraints cut it out, at 0. Over what is left
/// lies the density field: the way to somewhere denser is as much less likely as it is denser there.
fn opacity(leg: &Packet, masks: &[&Mask], constants: &Constants) -> f32 {
    let fields: Vec<(Pos, Field)> = masks.iter().map(|m| (m.by, m.density)).collect();
    let others = || masks.iter().flat_map(|m| m.others.iter().map(|(is, will)| (m.by, *is, *will)));
    let cut = masks.iter().any(|m| m.ends(leg))
        || !too_near(others(), leg, constants.room).is_empty()
        || !first_too_dense(&fields, leg, constants.dense).is_empty();
    if cut {
        return 0.0;
    }
    let room = |p: Pos| constants.dense + fields.iter().map(|(_, f)| f.at(p).max(0.0)).sum::<f32>() / 3.0;
    let (here, there) = (room(leg.position), room(leg.intention));
    if there > here { here / there } else { 1.0 }
}

/// Where `leg` would come too near one of `others`: where that one is, where it means to be, or halfway,
/// since something may stop it on the way. Each comes with the way to the cell whose it is. The way out is
/// always open: a packet that is already that near one is only refused the way nearer.
pub(crate) fn too_near(others: impl Iterator<Item = (Pos, Pos, Pos)>, leg: &Packet, room: f32) -> Vec<Constraint> {
    let path = leg.intention - leg.position;
    let far = path.dot(path);
    if room <= 0.0 || far <= 0.0 {
        return Vec::new();
    }
    let meets = |cell: Pos, spot: Pos, room: f32| {
        // Where the path comes within `room` of the spot, if it is on the way there.
        let to = spot - leg.position;
        let (ahead, over) = (to.dot(path), to.dot(to) - room * room);
        let under = ahead * ahead - far * over;
        if ahead <= 0.0 || under <= 0.0 {
            return None;
        }
        let along = ((ahead - under.sqrt()) / far).max(0.0);
        let point = leg.position + path * along;
        let toward = (spot - point).unit();
        (along < 1.0).then_some(Constraint { obstruction: Obstruction::Density(cell), point, toward, along })
    };
    let each = |(cell, is, will): (Pos, Pos, Pos)| {
        // Going along with one that is already near is fine, closing in on it isn't.
        let apart = room.min(leg.position.distance(is) - 1e-4).max(0.0);
        [meets(cell, is, room), meets(cell, (is + will) * 0.5, apart), meets(cell, will, apart)]
    };
    others.flat_map(each).flatten().collect()
}

fn masks(feedback: &[Feedback]) -> Vec<&Mask> {
    feedback.iter().filter_map(|f| f.mask.as_ref()).collect()
}

impl Packet {
    /// Its cone: everywhere it could get to in a phase by a change of velocity it can afford. That is all
    /// within some distance (the second) of its naive heading (the first): at most `Constants::turn`, and at
    /// most all it has. So the faster it is, the farther and narrower its cone; one that is slow could
    /// go nearly any way, but hardly at all.
    pub fn cone(&self, constants: &Constants) -> (Pos, f32) {
        let heading = self.movement();
        (self.position + heading, constants.turn.min(heading.length()))
    }

    /// Its chance of going to `p`, before any cell has its say: 1 at its naive heading, falling with what
    /// the change would cost to 0 where it couldn't afford to go.
    pub fn chance_of(&self, p: Pos, constants: &Constants) -> f32 {
        let (heading, reach) = self.cone(constants);
        if reach <= 0.0 || !self.affords(p - self.position, constants) {
            0.0
        } else {
            (1.0 - (p.distance(heading) / reach).powi(2)).max(0.0)
        }
    }

    /// Whether it has the momentum to move by `way`: moving costs, and so does going against its impulses.
    fn affords(&self, way: Pos, constants: &Constants) -> bool {
        self.held() + (self.impulse - way * (constants.drag * self.mass)).dot(way) >= 0.0
    }

    /// What its cells leave of its chance of going to `p`: 0 where they cut it out, less where it gets denser.
    pub fn leave_of(&self, p: Pos, feedback: &[Feedback], constants: &Constants) -> f32 {
        opacity(&Packet { intention: p, ..*self }, &masks(feedback), constants)
    }

    /// Picks where to go by chance, out of its cone, as its cells leave it, and what turning there cost. An
    /// unforced step is chance alone: its momentum goes on as it was. Where it draws a place that its
    /// cells keep it from, its hand is forced, and it turns to the next it draws. Nothing if all it drew were
    /// cut out.
    pub(crate) fn pick(&self, feedback: &[Feedback], constants: &Constants) -> Option<(Packet, f32)> {
        let masks = masks(feedback);
        let (heading, reach) = self.cone(constants);
        let mut forced = false;
        for n in 0..DRAWS {
            // Drawn as often as `chance_of` says.
            let far = reach * (1.0 - (1.0 - self.chance(3 * n)).sqrt()).sqrt();
            let (sin, cos) = (self.chance(3 * n + 1) * std::f32::consts::TAU).sin_cos();
            let mut next = Packet { intention: heading + Pos::new(cos, sin) * far, ..*self };
            if !self.affords(next.intention - next.position, constants) {
                continue;
            }
            if opacity(&next, &masks, constants) > self.chance(3 * n + 2) {
                let cost = if forced { next.turn_from(heading, constants) } else { 0.0 };
                return Some((next, cost));
            }
            forced = true;
        }
        None
    }

    /// Turns by as much as its intention is turned from `heading`. Returns what that cost.
    fn turn_from(&mut self, heading: Pos, constants: &Constants) -> f32 {
        let (from, to) = ((heading - self.position).unit(), (self.intention - self.position).unit());
        let (cos, sin) = (from.dot(to), from.x * to.y - from.y * to.x);
        let m = self.momentum;
        self.turn(Pos::new(m.x * cos - m.y * sin, m.x * sin + m.y * cos) - m, 0.0, constants)
    }

    /// A number from 0 to 1 that nothing else about the packet tells: a hash of its state and `salt`.
    fn chance(&self, salt: u32) -> f32 {
        let (p, m) = (self.position, self.momentum);
        let state = [p.x.to_bits(), p.y.to_bits(), m.x.to_bits(), m.y.to_bits(), self.phase, self.twin, salt];
        let mix = |h: u32, v: u32| {
            let h = (h ^ v).wrapping_mul(0x9e37_79b1);
            let h = (h ^ h >> 15).wrapping_mul(0x85eb_ca77);
            h ^ h >> 13
        };
        (state.into_iter().fold(0x2545_f491, mix) >> 8) as f32 / (1 << 24) as f32
    }
}
