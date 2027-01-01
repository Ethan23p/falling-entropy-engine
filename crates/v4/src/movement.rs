//! Packet movement. A packet's cells give it their masks, and it lays them over its cone: everywhere it could go. It
//! intends to go somewhere in there, encounters what is in the way, deflects, and follows the path that leaves it. All it
//! has converts into that movement and into changes in velocity. Inside a too dense cell, the cell turns its heading first.

use crate::cell::{Constraint, Feedback, Obstruction};
use crate::cone::{Laid, end_of};
use crate::packet::{Bounce, Impact, Outcome};
use crate::{Body, Constants, Packet, Pos};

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

impl Laid<'_> {
    /// The mass that makes the density field of the cell this way.
    fn body_of(&self, way: Pos) -> Option<Body> {
        self.masks.iter().find(|m| m.by == way)?.body
    }

    /// The mass behind a constraint, as the cell whose field it is says. None behind a boundary.
    fn body(&self, c: &Constraint) -> Option<Body> {
        match c.obstruction {
            Obstruction::Density(way) => self.body_of(way),
            Obstruction::Boundary => None,
        }
    }
}

impl Packet {
    /// Packet movement: the packet's part of its cell's update. Which place it picked costs nothing: what it has changes
    /// only by the movement it covered and by what it ran into, as `Outcome` lists.
    pub fn resolve(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mask = self.laid(feedback, constants);
        let passed = feedback.iter().fold(Impact::default(), |a, f| a + f.passed);

        let mut moving = Moving::new(self);
        moving.turn(&mask, constants);
        let path = moving.now.path_in(&mask, constants);
        moving.go(&path);
        moving.travel(&mask, &path, constants);
        moving.take_up(&passed);
        moving.deflect(&mask, &path, constants);
        let bears = moving.lean_on(mask.impulse() + passed.weight, &mask, &path);
        moving.settle(constants);

        let outcome = moving.outcome(&passed, bears);
        let mut next = Packet { energy: self.energy + moving.turning.cost + moving.dropped, outcome, ..moving.now };
        next.intention = next.cone_with(mask.impulse());
        next.score = self.scored(mask.stray());
        next.phase += 1;
        next
    }

    /// The packet as its cell turns it, where that is too dense: what it goes on with this phase.
    pub fn turned(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mut moving = Moving::new(self);
        moving.turn(&self.laid(feedback, constants), constants);
        Packet { bounces: self.bounces, ..moving.now }
    }

    /// Where it goes this phase, and what it encounters on the way.
    pub fn path(&self, feedback: &[Feedback], constants: &Constants) -> Path {
        self.turned(feedback, constants).path_in(&self.laid(feedback, constants), constants)
    }

    fn path_in(&self, mask: &Laid, constants: &Constants) -> Path {
        let intended = self.pick(mask, constants);
        self.encounter(intended, mask, constants)
    }

    /// The path to where it intends to go, which may be past where the mask ends: it goes as far as that, and on along
    /// what stops it, until something else is in the way, if it can afford to.
    fn encounter(&self, picked: Pos, mask: &Laid, constants: &Constants) -> Path {
        let leg = Packet { intention: picked, ..*self };
        let stopped = end_of(&leg, &mask.shares, 0.0);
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
            let mut then = end_of(&leg, &mask.shares, 1e-3);
            // It is up against what stopped it, which takes any push back into it: what is left goes along that.
            for c in &mut then {
                let along = |toward: Pos, by: &Constraint| toward - by.toward * toward.dot(by.toward).min(0.0);
                c.toward = stopped.iter().fold(c.toward, along).unit();
            }
            let to = then.first().map_or(leg.intention, |c| c.point);
            self.affords(to - self.position, mask.impulse(), constants).then_some((to, then))
        });
        let (to, then) = along.unwrap_or((from, Vec::new()));
        Path { picked, to, stopped, then }
    }

    /// Takes up a push and the energy it gives, less the `tax` on it.
    fn turn(&mut self, by: Pos, given: f32, tax: f32) -> Turned {
        let before = self.momentum;
        let held = self.held() + given;
        let after = (self.momentum + by).unit() * (2.0 * self.mass * held).sqrt();
        let cost = tax.min(held);
        self.momentum = after.unit() * (2.0 * self.mass * (held - cost)).sqrt();
        // Going straight from the old velocity to the new one, what it still had where it had the least is what
        // it kept all along. The rest of what it now has went into the change.
        let change = self.momentum - before;
        let nearest = (-before.dot(change) / change.dot(change).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        let least = before + change * nearest;
        let kept = 0.5 * least.dot(least) / self.mass;
        Turned { cost, kept, change: Pos::new(change.x.abs(), change.y.abs()) * (1.0 / self.mass) }
    }
}

/// A packet on its way through a phase, and the account of what it came to.
struct Moving {
    was: Packet,
    now: Packet,
    covered: Pos,
    /// The energy gravity gave it, what drag took, and what it got from others or gave them.
    entered: f32,
    drag: f32,
    exchanged: f32,
    turning: Turned,
    arrived: Pos,
    pushed: Pos,
    dropped: f32,
    /// How much of its way down it was refused, from 0 to 1.
    refused: f32,
}

impl Moving {
    fn new(packet: &Packet) -> Moving {
        let off = |n: usize| packet.locale.0[n].unwrap_or_default();
        let bounces = std::array::from_fn(|n| Bounce { off: off(n), left: Impact::default() });
        Moving {
            was: *packet,
            now: Packet { bounces, ..*packet },
            covered: Pos::default(),
            entered: 0.0,
            drag: 0.0,
            exchanged: 0.0,
            turning: Turned::default(),
            arrived: Pos::default(),
            pushed: Pos::default(),
            dropped: 0.0,
            refused: 0.0,
        }
    }

    /// Inside a too dense cell, the cell's repulsive force turns its heading toward less dense (`Packet::headed`). That
    /// is an exchange with the cell itself, so friction taxes the change. No other packet in there is pushed by it.
    fn turn(&mut self, mask: &Laid, constants: &Constants) {
        if mask.senses().is_none() {
            return;
        }
        let granted = if mask.stray() { self.was.granted(mask.impulse()) } else { self.was };
        let by = granted.headed(mask, constants) - granted.momentum;
        let mass = self.was.mass;
        self.now.momentum = granted.momentum;
        self.entered += granted.held() - self.was.held();
        self.turning += self.now.turn(by, 0.0, constants.friction_on(mass) * 0.5 * by.dot(by) / mass);
    }

    /// It goes where the path ends.
    fn go(&mut self, path: &Path) {
        self.now.position = path.to;
        self.covered = path.to - self.was.position;
    }

    /// It moves, gravity pushes it, and drag, the efficiency of movement, pushes against that. Gravity is a constant
    /// force: it gives by the distance covered, and where the packet is held up it pushes all the same, with what one
    /// impulse gives from a standstill. More than that never builds up.
    fn travel(&mut self, mask: &Laid, path: &Path, constants: &Constants) {
        let (impulse, covered, mass) = (mask.impulse(), self.covered, self.was.mass);
        let gives = impulse.dot(covered).max(-self.now.held());
        let by = impulse + covered * -(constants.drag_on(mass) * mass);
        let moved = by.dot(covered).max(-self.now.held());
        let meant = path.picked - self.was.position;
        let down = meant.dot(impulse) > 0.0;
        let refused = if down { 1.0 - covered.dot(meant) / meant.dot(meant) } else { 0.0 };
        let turned = self.now.momentum + impulse;
        self.refused = refused.clamp(0.0, 1.0);
        let push = self.refused * 0.5 * turned.dot(turned).min(impulse.dot(impulse)) / mass;
        let falling = self.now.momentum.dot(impulse) > 0.0;
        let held_up = if falling { 0.0 } else { (push - self.now.held() - moved).max(0.0) };
        self.entered += gives + held_up;
        self.drag = gives - moved;
        self.turning += self.now.turn(by, moved + held_up, 0.0);
        self.arrived = self.now.momentum;
    }

    /// Takes up what bounced off the field it was part of, a phase ago, as that field's cell shared it. It was taxed on
    /// its way there.
    fn take_up(&mut self, passed: &Impact) {
        self.exchanged += passed.energy;
        if passed.energy > 0.0 {
            self.turning += self.now.turn(passed.push, passed.energy, 0.0);
        }
    }

    /// Whatever stopped it turns around the momentum heading into it. Several constraints at one
    /// point push as one, each by how squarely it is met. A boundary doesn't budge, so it turns all
    /// of it and gives nothing. A density field budges by its mass: the packet turns less, and
    /// leaves the energy that costs it with the field. Its bounce is the same whatever else bounces
    /// off that field, and the field takes in the sum.
    fn deflect(&mut self, mask: &Laid, path: &Path, constants: &Constants) {
        for stopped in [&path.stopped, &path.then] {
            // Its own field with nothing else in it has nobody to exchange with.
            let stopped: Vec<&Constraint> =
                stopped.iter().filter(|c| mask.body(c).is_none_or(|body| body.mass > 0.0)).collect();
            let met = stopped.iter().map(|c| c.toward * self.now.momentum.dot(c.toward).max(0.0));
            let toward = met.fold(Pos::default(), |a, b| a + b).unit();
            let shares: Vec<f32> = stopped.iter().map(|c| self.now.momentum.dot(c.toward).max(0.0)).collect();
            let all: f32 = shares.iter().sum::<f32>().max(1e-12);
            // How readily what stopped it budges, and how fast it is already moving out of the way.
            // That is all a packet knows of it: not what else is bouncing off it.
            let (mut budges, mut going) = (0.0, 0.0);
            for (c, share) in stopped.iter().zip(&shares).filter(|(_, share)| **share > 0.0) {
                if let Some(body) = mask.body(c) {
                    budges += (share / all).powi(2) / body.mass;
                    going += share / all * body.momentum.dot(toward) / body.mass;
                }
            }
            // What holds it up turns the tug of gravity in what heads into it right back: that tug goes on down as weight
            // (`lean_on`). Only what heads in beyond that pushes on the field, which budges. A field already moving
            // out of the way holds nothing up.
            let heading = (self.now.momentum.dot(toward) / self.now.mass).max(0.0);
            let tug =
                if going > 0.0 { 0.0 } else { self.refused * mask.impulse().dot(toward).max(0.0) / self.now.mass };
            let tug = heading.min(tug);
            let beyond = (heading - tug - going.max(0.0)).max(0.0);
            let given = toward * (beyond * -2.0 / (1.0 / self.now.mass + budges));
            let push = given - toward * (2.0 * tug * self.now.mass);
            let swing = (self.now.momentum + push * 0.5) * (1.0 / self.now.mass);
            let fields: f32 = stopped.iter().zip(&shares).filter(|(c, _)| mask.body(c).is_some()).map(|(_, s)| s).sum();
            // The tax on the exchange, once, as the momentum crosses between the two: what goes over and what comes
            // back each pay their part of it. Nothing else pays friction: not what gravity grants, not the
            // packet's own turns, and not whoever takes up what went over.
            let held = self.now.held();
            let over = if fields > 0.0 { (-push.dot(swing)).clamp(0.0, held) } else { 0.0 };
            let tax = (constants.friction_on(self.now.mass) * 0.5 * push.dot(push) / self.now.mass).min(held);
            let part = if held > 0.0 { tax * over / held } else { 0.0 };
            let mut cost = self.now.turn(push, -over, tax - part);
            cost.cost += part;
            let handed = over - part;
            for (c, share) in stopped.iter().zip(&shares) {
                if let (Obstruction::Density(off), Some(_), true) = (c.obstruction, mask.body(c), *share > 0.0) {
                    let energy = handed * share / fields;
                    let bounce =
                        self.now.bounces.iter_mut().find(|b| b.off == off).expect("only its locale answers a packet");
                    bounce.left = bounce.left + Impact { push: given * (-share / all), energy, weight: Pos::default() };
                }
            }
            self.exchanged -= handed;
            self.turning += cost;
            self.pushed += push;
        }
    }

    /// The weight on it, its own and whatever rests on it. As far as its way is refused, it leaves that with what refuses
    /// it: a push with no energy, since nothing was covered. What one thing in the way doesn't take, the next one does.
    /// Returns what it bears.
    fn lean_on(&mut self, weight: Pos, mask: &Laid, path: &Path) -> Pos {
        let mut rest = weight;
        for stopped in [&path.stopped, &path.then] {
            let stopped: Vec<(&Constraint, f32)> = stopped
                .iter()
                .filter(|c| mask.body(c).is_none_or(|body| body.mass > 0.0))
                .map(|c| (c, rest.dot(c.toward).max(0.0)))
                .collect();
            let all: f32 = stopped.iter().map(|(_, share)| share).sum();
            let toward = stopped.iter().fold(Pos::default(), |a, (c, share)| a + c.toward * *share).unit();
            let meant = (path.picked - self.was.position).dot(toward);
            if all <= 0.0 || meant <= 0.0 {
                continue;
            }
            let refused = (1.0 - self.covered.dot(toward) / meant).clamp(0.0, 1.0);
            let taken = toward * (rest.dot(toward) * refused);
            for (c, share) in &stopped {
                if let (Obstruction::Density(off), Some(_)) = (c.obstruction, mask.body(c)) {
                    let bounce =
                        self.now.bounces.iter_mut().find(|b| b.off == off).expect("only its locale answers a packet");
                    bounce.left.weight += taken * (share / all);
                }
            }
            rest -= taken;
        }
        weight - rest
    }

    /// Contentment: in the dead zone, the magnitude reverts to zero.
    fn settle(&mut self, constants: &Constants) {
        if self.now.velocity().length() < constants.contentment * self.now.mass {
            self.dropped = self.now.held();
            self.now.momentum = Pos::default();
        }
    }

    /// What it all converted into. What it handed on changes others' velocities.
    fn outcome(&self, passed: &Impact, bears: Pos) -> Outcome {
        let (was, turning) = (&self.was, &self.turning);
        let handed = passed.energy - self.exchanged;
        let kept = was.held().min(turning.kept).min(self.now.held());
        let across = |v: Pos| if v == Pos::default() { along(was.momentum) } else { along(v) };
        Outcome {
            covered: self.covered,
            entered: self.entered,
            moving: self.drag,
            arrived: self.arrived,
            pushed: self.pushed,
            passed: passed.push,
            bears,
            exchanged: self.exchanged,
            turning: turning.cost,
            changed: turning.change,
            brought: was.held() + passed.energy,
            movement: across(self.covered) * kept + Pos::new(0.0, (-self.entered).max(0.0)),
            change: across(turning.change) * (self.now.held() - kept + handed).max(0.0),
            burned: self.drag + turning.cost + self.dropped,
            dropped: self.dropped,
        }
    }
}

/// One change of velocity: what it cost, what of its momentum kept its way, and how much it changed.
#[derive(Clone, Copy)]
struct Turned {
    cost: f32,
    kept: f32,
    change: Pos,
}

impl Default for Turned {
    fn default() -> Turned {
        Turned { cost: 0.0, kept: f32::INFINITY, change: Pos::default() }
    }
}

impl std::ops::Add for Turned {
    type Output = Turned;
    fn add(self, o: Turned) -> Turned {
        Turned { cost: self.cost + o.cost, kept: self.kept.min(o.kept), change: self.change + o.change }
    }
}

impl std::ops::AddAssign for Turned {
    fn add_assign(&mut self, o: Turned) {
        *self = *self + o;
    }
}

/// How the energy of something along `v` divides over the two directions, which goes with the squares.
fn along(v: Pos) -> Pos {
    let all = v.dot(v);
    if all > 0.0 { Pos::new(v.x * v.x / all, v.y * v.y / all) } else { Pos::default() }
}
