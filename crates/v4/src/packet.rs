//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::{Constraint, Feedback, Impulse};
use crate::{Constants, Pos};

/// The farthest a packet means to move in a phase, 1 / sqrt(3) cell separations: from anywhere in a
/// region that ends in the same region or an adjacent one, whose cell can take the packet up.
const FARTHEST: f32 = 0.577_35;

/// Travel shorter than this is rounding in a position, not travel.
const ROUNDING: f32 = 1e-5;

/// The three cells around a packet, each as the way there from the cell caching it: itself, then the
/// others nearest first. A packet at the end of a column has two.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Locale(pub [Option<Pos>; 3]);

impl Locale {
    pub fn cells(&self) -> impl Iterator<Item = Pos> + '_ {
        self.0.iter().flatten().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Matter is mass alone.
    pub mass: f32,
    /// What the position field of the cell caching it reads where the packet is.
    pub position: Pos,
    /// What it holds to spend, and which way. Gravity grants it, moving costs it.
    pub momentum: Pos,
    /// What its cells' fields push it with, gravity's being the same every phase. It gives only as
    /// far as the packet moves.
    pub impulse: Pos,
    /// Where it means to be next phase. The cells answer it before it moves.
    pub intention: Pos,
    /// The cells that answer it.
    pub locale: Locale,
    /// Free-flowing, like heat: what it has spent on turning.
    pub energy: f32,
    /// What its last update came to.
    pub outcome: Outcome,
    pub phase: u32,
    /// For telling packets apart, nothing else.
    pub colour: u32,
}

impl Packet {
    pub fn new(mass: f32, position: Pos, velocity: Pos, colour: u32) -> Packet {
        let intention = position + velocity.at_most(FARTHEST);
        let (impulse, locale, outcome) = Default::default();
        Packet {
            mass,
            position,
            momentum: velocity * mass,
            impulse,
            intention,
            locale,
            energy: 0.0,
            outcome,
            phase: 0,
            colour,
        }
    }

    /// The same packet, read from somewhere its cell is `by` away.
    pub fn shifted(self, by: Pos) -> Packet {
        let locale = Locale(self.locale.0.map(|way| way.map(|w| w + by)));
        Packet { position: self.position + by, intention: self.intention + by, locale, ..self }
    }

    /// The hard constraints that hold: every one at the first point on the trajectory where any
    /// does. Several cells may report the same one.
    pub fn stopped_by(&self, feedback: &[Feedback]) -> Vec<Constraint> {
        let all = || feedback.iter().flat_map(|f| &f.constraints);
        let first = all().map(|c| c.along).fold(f32::INFINITY, f32::min);
        let mut out: Vec<Constraint> = Vec::new();
        for c in all().filter(|c| c.along <= first + 1e-4) {
            if !out.iter().any(|o| o.obstruction == c.obstruction && o.toward.dot(c.toward) > 0.99) {
                out.push(*c);
            }
        }
        out
    }

    /// How it moves, a vector: magnitude and directionality, like a joystick. The momentum it holds
    /// sets it, so nothing changes a velocity except momentum gained or spent.
    pub fn velocity(&self) -> Pos {
        self.momentum * (1.0 / self.mass)
    }

    /// The energy it holds by being on the move.
    pub fn held(&self) -> f32 {
        0.5 * self.momentum.dot(self.momentum) / self.mass
    }

    /// The one way a velocity changes, whatever does it. The energy a push gives is the push times
    /// the movement it acted over: none where nothing moved, and less than none where the movement
    /// went against the push. What it holds then is its velocity. The change itself is movement too,
    /// turning, straight from the old velocity to the new one, through the center for a full turn.
    /// It costs a share of its own energy (friction): next to nothing for a small one, four times
    /// what the packet held for a full turn. Returns what was given and what the turning cost.
    fn push(&mut self, by: Pos, movement: Pos, constants: &Constants) -> (f32, f32) {
        if by == Pos::default() {
            return (0.0, 0.0);
        }
        let given = by.dot(movement).max(-self.held());
        let held = self.held() + given;
        let after = (self.momentum + by).unit() * (2.0 * self.mass * held).sqrt();
        let change = after - self.momentum;
        let turning = (constants.friction * 0.5 * change.dot(change) / self.mass).min(held);
        self.momentum = after.unit() * (2.0 * self.mass * (held - turning)).sqrt();
        (given, turning)
    }

    /// The packet's part of its cell's update. It moves toward its intention until something stops
    /// it, and what it holds changes only through what `Outcome` lists.
    pub fn resolve(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mut next = *self;
        let stopped = self.stopped_by(feedback);
        next.position = stopped.first().map_or(self.intention, |c| c.point);
        let covered = next.position - self.position;

        // The impulses push it over what it covered, and drag, the efficiency of movement, pushes
        // against that. Where it covers nothing they still turn it: its velocity takes them whole,
        // and what they give is for the turning alone.
        let (mut entered, mut turned, mut moving) = (0.0, 0.0, 0.0);
        let mut turning;
        if stopped.is_empty() || covered.length() > ROUNDING {
            entered = self.impulse.dot(covered).max(-self.held());
            let against = (self.intention - self.position) * -(constants.drag * self.mass);
            let (given, cost) = next.push(self.impulse + against, covered, constants);
            (moving, turning) = (entered - given, cost);
        } else {
            let swing = (self.momentum + self.impulse * 0.5) * (1.0 / self.mass);
            (turned, turning) = next.push(self.impulse, swing, constants);
        }
        let arrived = next.momentum;

        // Whatever stopped it reflects the momentum heading into it, and doesn't move, so it gives
        // nothing. Several constraints at one point push as one, each by how squarely it is met.
        let met = stopped.iter().map(|c| c.toward * next.momentum.dot(c.toward).max(0.0));
        let toward = met.fold(Pos::default(), |a, b| a + b).unit();
        let pushed = toward * (next.momentum.dot(toward).max(0.0) * -2.0);
        turning += next.push(pushed, Pos::default(), constants).1;

        // Contentment: in the dead zone, the magnitude reverts to zero.
        let mut dropped = 0.0;
        if next.velocity().length() < constants.contentment * self.mass {
            dropped = next.held();
            next.momentum = Pos::default();
        }

        next.energy += turning + dropped;
        next.outcome = Outcome { covered, entered, turned, moving, arrived, pushed, turning, dropped };

        // Its next intention takes in the impulses, each kind once, however many cells signal it.
        // They change its velocity evenly over the phase, so it means to go halfway between the
        // velocity it has and the one it would have.
        next.impulse = Pos::default();
        let all: Vec<&Impulse> = feedback.iter().flat_map(|f| &f.impulses).collect();
        for (n, i) in all.iter().enumerate() {
            if !all[..n].iter().any(|o| o.kind == i.kind) {
                next.impulse += i.momentum;
            }
        }
        let movement = (next.momentum + next.impulse * 0.5) * (1.0 / self.mass);
        next.intention = next.position + movement.at_most(FARTHEST);
        next.phase += 1;
        next
    }
}

/// What a packet's last update came to: how far it went, and where its energy came from and went.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The way it actually moved.
    pub covered: Pos,
    /// The energy its impulses gave over that. Below zero where it moved against them.
    pub entered: f32,
    /// The energy its impulses gave to turn it where it covered nothing. No position shows it.
    pub turned: f32,
    /// The energy spent on moving: it became movement, and is gone.
    pub moving: f32,
    /// The momentum it arrived with, before anything in the way turned it.
    pub arrived: Pos,
    /// Momentum from whatever was in the way.
    pub pushed: Pos,
    /// The energy spent on turning: every change of its velocity, whether it traveled or not.
    pub turning: f32,
    /// The energy burned by contentment.
    pub dropped: f32,
}
