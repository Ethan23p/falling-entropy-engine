//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::{Cell, Constraint, Feedback, Impulse, Obstruction, first_met};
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// What it bounced off in its last update, for the cells whose fields those are.
    pub bounces: [Bounce; 6],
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
            bounces: Default::default(),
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

    /// The hard constraints that hold: every one at the first point on the trajectory where any does.
    pub fn stopped_by(&self, feedback: &[Feedback]) -> Vec<Constraint> {
        first_met(feedback.iter().flat_map(|f| f.constraints.iter().copied()))
    }

    /// How it moves, a vector: magnitude and directionality, like a joystick. The momentum it holds
    /// sets it, so nothing changes a velocity except momentum gained or spent.
    pub fn velocity(&self) -> Pos {
        self.momentum * (1.0 / self.mass)
    }

    /// What it left with one of the packets making the field of the cell that way.
    pub(crate) fn left_with(&self, way: Pos, cell: &Cell, own: bool, with: &Packet) -> Pos {
        let left = self.bounces.iter().filter(|b| b.off == way).fold(Pos::default(), |a, b| a + b.left);
        if left == Pos::default() {
            return left;
        }
        let all: f32 = cell.moved.iter().map(|p| p.mass).sum();
        left * (with.mass / if own { all - self.mass } else { all })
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
    /// it, and on along that with the part of its movement not heading into it. What it holds changes
    /// only through what `Outcome` lists.
    pub fn resolve(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mut next = *self;
        let stopped = self.stopped_by(feedback);
        let met = stopped.first().map_or(self.intention, |c| c.point);
        let slide = feedback.iter().find_map(|f| f.slide.as_ref()).filter(|_| !stopped.is_empty());
        next.position = slide.map_or(met, |s| s.to);
        let covered = next.position - self.position;

        // The impulses push it over what it covered, and drag, the efficiency of movement, pushes
        // against that. Where it was already against what stops it, the part heading in covers
        // nothing, but they still turn it: its velocity takes them whole, and what they give for that
        // part is for the turning alone.
        let resting = !stopped.is_empty() && (met - self.position).length() <= ROUNDING;
        let refused = if resting { self.intention - met - covered } else { Pos::default() };
        let entered = self.impulse.dot(covered).max(-self.held());
        let turned = self.impulse.dot(refused);
        let against = covered * -(constants.drag * self.mass);
        let (given, mut turning) = next.push(self.impulse + against, covered + refused, constants);
        let moving = entered + turned - given;
        let arrived = next.momentum;

        // Whatever bounced off the field it was part of, a phase ago, as that field's cell shared it.
        let passed = feedback.iter().fold(Pos::default(), |a, f| a + f.passed);
        let swing = (next.momentum + passed * 0.5) * (1.0 / self.mass);
        let (mut exchanged, cost) = next.push(passed, swing, constants);
        turning += cost;

        // Whatever stopped it turns around the momentum heading into it. Several constraints at one
        // point push as one, each by how squarely it is met. A boundary doesn't budge, so it turns all
        // of it and gives nothing. A density field budges by the mass of the packets making it: the
        // packet turns less, and leaves the rest with them.
        // The packets behind a constraint, as the cell whose field it is describes them.
        let body = |c: &Constraint| match c.obstruction {
            Obstruction::Density(way) => feedback.iter().find(|f| f.by == way)?.body,
            Obstruction::Boundary => None,
        };
        let mut pushed = Pos::default();
        let mut left = Vec::new();
        for stopped in [&stopped, slide.map_or(&Vec::new(), |s| &s.stopped)] {
            // Its own field with nothing else in it has nobody to exchange with.
            let stopped: Vec<&Constraint> =
                stopped.iter().filter(|c| body(c).is_none_or(|body| body.mass > 0.0)).collect();
            let met = stopped.iter().map(|c| c.toward * next.momentum.dot(c.toward).max(0.0));
            let toward = met.fold(Pos::default(), |a, b| a + b).unit();
            let shares: Vec<f32> = stopped.iter().map(|c| next.momentum.dot(c.toward).max(0.0)).collect();
            let all: f32 = shares.iter().sum::<f32>().max(1e-12);
            // How readily what stopped it budges, and how fast it is already going that way.
            let (mut budges, mut going) = (0.0, 0.0);
            for (c, share) in stopped.iter().zip(&shares).filter(|(_, share)| **share > 0.0) {
                if let Some(body) = body(c) {
                    let share = share / all;
                    budges += share * share / body.mass;
                    going += share * body.momentum.dot(toward) / body.mass;
                }
            }
            let closing = next.momentum.dot(toward) / self.mass - going;
            let push = if budges.is_finite() && going.is_finite() {
                toward * (closing.max(0.0) * -2.0 / (1.0 / self.mass + budges))
            } else {
                Pos::default()
            };
            for (c, share) in stopped.iter().zip(&shares) {
                if let (Obstruction::Density(off), Some(_)) = (c.obstruction, body(c)) {
                    left.push(Bounce { off, left: push * (-share / all) });
                }
            }
            let swing = (next.momentum + push * 0.5) * (1.0 / self.mass);
            let (given, cost) = next.push(push, swing, constants);
            exchanged += given;
            turning += cost;
            pushed += push;
        }
        next.bounces = std::array::from_fn(|n| left.get(n).copied().unwrap_or_default());

        // Contentment: in the dead zone, the magnitude reverts to zero.
        let mut dropped = 0.0;
        if next.velocity().length() < constants.contentment * self.mass {
            dropped = next.held();
            next.momentum = Pos::default();
        }

        next.energy += turning + dropped;
        next.outcome =
            Outcome { covered, entered, turned, moving, arrived, pushed, passed, exchanged, turning, dropped };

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

/// Momentum a packet left with a density field it bounced off. It publishes that and is done: it
/// waits for no answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounce {
    /// The way to the cell whose field it is.
    pub off: Pos,
    pub left: Pos,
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
    /// Momentum from packets that bounced off the field it was part of.
    pub passed: Pos,
    /// The energy it got from exchanges with other packets' fields. Below zero where it gave.
    pub exchanged: f32,
    /// The energy spent on turning: every change of its velocity, whether it traveled or not.
    pub turning: f32,
    /// The energy burned by contentment.
    pub dropped: f32,
}
