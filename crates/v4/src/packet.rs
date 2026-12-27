//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::{Constraint, Feedback, Impulse};
use crate::{Constants, Pos};

/// The farthest a packet means to move in a phase, 1 / sqrt(3) cell separations: from anywhere in a
/// region that ends in the same region or an adjacent one, whose cell can take the packet up.
const FARTHEST: f32 = 0.577_35;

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
    /// Where it means to be next phase. The cells answer it before it moves.
    pub intention: Pos,
    /// The cells that answer it.
    pub locale: Locale,
    /// Free-flowing, like heat: the momentum it has burned.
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
        let (locale, outcome) = Default::default();
        Packet { mass, position, momentum: velocity * mass, intention, locale, energy: 0.0, outcome, phase: 0, colour }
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

    /// The packet's part of its cell's update. It moves toward its intention until something stops
    /// it, and what it holds changes only through what `Outcome` lists.
    pub fn resolve(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mut next = *self;
        let stopped = self.stopped_by(feedback);
        next.position = stopped.first().map_or(self.intention, |c| c.point);

        // Moving costs momentum, for as much of the way as it moved. Drag: the efficiency of movement.
        let path = self.intention.distance(self.position);
        let moved = if path > 0.0 { next.position.distance(self.position) / path } else { 0.0 };
        let moving = self.momentum * (constants.drag * moved);
        next.momentum -= moving;

        // Whatever stopped it stops all the momentum heading into it, and reflects a share back the
        // other way: the push is both, so the velocity swings through zero. Friction, the efficiency
        // of the transfer, burns the rest. Several constraints at one point push as one, each by how
        // squarely it is met.
        let met = stopped.iter().map(|c| c.toward * next.momentum.dot(c.toward).max(0.0));
        let toward = met.fold(Pos::default(), |a, b| a + b).unit();
        let into = next.momentum.dot(toward).max(0.0);
        let pushed = toward * -(into * (2.0 - constants.friction));
        let arrived = next.momentum.length();
        next.momentum += pushed;
        let mut burned = (arrived - next.momentum.length()).max(0.0);

        // Impulses: each kind once, however many cells signal it.
        let left = next.momentum.length();
        let mut granted = Pos::default();
        let all: Vec<&Impulse> = feedback.iter().flat_map(|f| &f.impulses).collect();
        for (n, i) in all.iter().enumerate() {
            if !all[..n].iter().any(|o| o.kind == i.kind) {
                granted += i.momentum;
            }
        }
        next.momentum += granted;
        let entered = next.momentum.length() - left;

        // Contentment: in the dead zone, the magnitude reverts to zero.
        if next.velocity().length() < constants.contentment * self.mass {
            burned += next.momentum.length();
            next.momentum = Pos::default();
        }

        next.energy += burned;
        next.outcome = Outcome { granted, entered, moving, pushed, burned };
        next.intention = next.position + next.velocity().at_most(FARTHEST);
        next.phase += 1;
        next
    }
}

/// Where a packet's momentum came from and went in its last update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// What the impulses granted: gravity's, every phase.
    pub granted: Pos,
    /// How much more the packet held for it. Less than granted, or below zero, where the grant went
    /// against the way the packet was heading.
    pub entered: f32,
    /// Spent on moving: it became movement, and is gone.
    pub moving: Pos,
    /// What whatever was in the way pushed back with.
    pub pushed: Pos,
    /// Burned into energy, by friction or contentment.
    pub burned: f32,
}
