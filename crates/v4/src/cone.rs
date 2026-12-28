//! Masks, overlays and probabilistic pathfinding. A packet has a cone of potentialities, worked out from its
//! own state: where it could get to in a phase, and how likely it is to go there. The cells of its
//! locale each give it a mask: hard constraints say where it ends, and the fields laid over it change the
//! odds. The packet has the final say: it picks by chance. A place past the end of the mask is one it
//! may well pick, and then it runs into what is there. Tipping the odds costs nothing and pushes nothing.

use crate::cell::{Constraint, Obstruction, boundary, first_met, first_too_dense, inside};
use crate::packet::FARTHEST;
use crate::{Body, Constants, Feedback, Field, Impulse, Packet, Pos};

/// How many places in its cone a packet draws before it takes the likeliest.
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
            edges: self.edges.iter().map(|f| f.shifted(by)).collect(),
            density: self.density.shifted(by),
            others: self.others.iter().map(|(is, will)| (*is + by, *will + by)).collect(),
            ..self.clone()
        }
    }

    /// Where `leg` meets the play field's boundary in this cell. A side ends where the cell's region
    /// does: past that it is another cell's to say.
    fn ends<'a>(&'a self, leg: &'a Packet) -> impl Iterator<Item = Constraint> + 'a {
        let mine = |c: &Constraint| inside(c.point, self.by, &self.sides, self.edges.iter());
        self.edges.iter().filter_map(|f| boundary(f, leg)).filter(mine)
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

/// Where the masks end on `leg`: every hard constraint at the first point where any holds.
fn end_of(
    leg: &Packet,
    masks: &[&Mask],
    constants: &Constants,
    holds: impl Fn(&Constraint) -> bool,
) -> Vec<Constraint> {
    let fields: Vec<(Pos, Field)> = masks.iter().map(|m| (m.by, m.density)).collect();
    let others = masks.iter().flat_map(|m| m.others.iter().map(|(is, will)| (m.by, *is, *will)));
    let mut all: Vec<Constraint> = masks.iter().flat_map(|m| m.ends(leg)).collect();
    all.extend(too_near(others, leg, constants.room));
    all.extend(first_too_dense(&fields, leg, constants.dense));
    first_met(all.into_iter().filter(holds))
}

/// What the density laid over the masks leaves of the odds of going to `p`. It is one gradient: the denser,
/// the more opaque, until it saturates to 1 at `Constants::dense`, well before the fields' origins. That is
/// where the mask ends, so a place past it isn't less likely: the packet runs into what is there.
fn thinned(from: Pos, p: Pos, masks: &[&Mask], constants: &Constants) -> f32 {
    let clear = |p: Pos| 1.0 - masks.iter().map(|m| m.density.at(p).max(0.0)).sum::<f32>() / 3.0 / constants.dense;
    let (here, there) = (clear(from), clear(p));
    if there <= 0.0 || there >= here { 1.0 } else { there / here }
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
        let open = end_of(&Packet { intention: p, ..*self }, &masks, constants, |_| true).is_empty();
        if open { thinned(self.position, p, &masks, constants) } else { 0.0 }
    }

    /// The hard constraints on the way to the likeliest place in its cone.
    pub fn stopped_by(&self, feedback: &[Feedback], constants: &Constants) -> Vec<Constraint> {
        end_of(self, &masks(feedback), constants, |_| true)
    }

    /// Picks where to go by chance, out of its cone with everything its cells lay over it. With no
    /// capacity to turn that is the likeliest place.
    fn pick(&self, masks: &[&Mask], constants: &Constants) -> Pos {
        let (likeliest, reach) = self.cone_with(self.impulse, constants);
        let draw = |n: u32| {
            // Drawn as often as `chance_of` says.
            let far = reach * (1.0 - (1.0 - self.chance(3 * n)).sqrt()).sqrt();
            let (sin, cos) = (self.chance(3 * n + 1) * std::f32::consts::TAU).sin_cos();
            likeliest + Pos::new(cos, sin) * far
        };
        let goes = |n: &u32, p: Pos| {
            self.affords(p - self.position, self.impulse, constants)
                && thinned(self.position, p, masks, constants) > self.chance(3 * n + 2)
        };
        let draws = if reach > 0.0 { DRAWS } else { 0 };
        (0..draws).map(|n| (n, draw(n))).find(|(n, p)| goes(n, *p)).map_or(likeliest, |(_, p)| p)
    }

    /// Where it goes this phase. What it picks may be past where the masks end: it goes as far as they do,
    /// and on along what stops it, until something else is in the way, if it can afford to.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        let masks = masks(feedback);
        let picked = self.pick(&masks, constants);
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &masks, constants, |_| true);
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
            let then = end_of(&leg, &masks, constants, |c| c.toward.dot(way.unit()) > 1e-3);
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, self.impulse, constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, to, stopped, then }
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
