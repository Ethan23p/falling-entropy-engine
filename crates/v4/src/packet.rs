//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::{Constraint, Feedback, Impulse, Obstruction};
use crate::cone::{eased, masks};
use crate::{Constants, Pos};

/// The farthest a packet means to move in a phase, 1 / sqrt(3) cell separations: from anywhere in a
/// region that ends in the same region or an adjacent one, whose cell can take the packet up.
pub(crate) const FARTHEST: f32 = 0.577_35;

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
    /// What converts into movement and into changes in velocity, and which way. Gravity grants it.
    pub momentum: Pos,
    /// What its cells' fields push it with, gravity's being the same every phase. It gives only as
    /// far as the packet moves.
    pub impulse: Pos,
    /// Where it means to be next phase: the likeliest place in its cone. The cells answer it before it moves.
    pub intention: Pos,
    /// The cells that answer it.
    pub locale: Locale,
    /// Free-flowing, like heat: what friction has taken.
    pub energy: f32,
    /// What it bounced off in its last update, for the cells whose fields those are: one for each cell of its
    /// locale, with everything it left there.
    pub bounces: [Bounce; 3],
    /// What its last update came to.
    pub outcome: Outcome,
    pub phase: u32,
    /// How many others in its cell are the same in every way that counts: what the cell tells two such
    /// packets apart by, so that they never do the same.
    pub twin: u32,
    /// What it drew when it last contended for a spot: the higher claim stays. It keeps it while
    /// `claimed`, the phases it has left of its priority.
    pub claim: u32,
    pub claimed: u32,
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
            twin: 0,
            claim: 0,
            claimed: 0,
            colour,
        }
    }

    /// The same packet, read from somewhere its cell is `by` away.
    pub fn shifted(self, by: Pos) -> Packet {
        let locale = Locale(self.locale.0.map(|way| way.map(|w| w + by)));
        Packet { position: self.position + by, intention: self.intention + by, locale, ..self }
    }

    /// How it moves, a vector: magnitude and directionality, like a joystick. It is
    /// exactly correlated with momentum: a change in velocity is momentum converted.
    pub fn velocity(&self) -> Pos {
        self.momentum * (1.0 / self.mass)
    }

    /// What it left with the field of the cell that way.
    pub(crate) fn left_with(&self, way: Pos) -> Impact {
        self.bounces.iter().filter(|b| b.off == way).fold(Impact::default(), |a, b| a + b.left)
    }

    /// A way of its own to go, by chance, out of one in the very same place.
    pub(crate) fn any_way(&self) -> Pos {
        let (sin, cos) = (self.claim() as f32 / u32::MAX as f32 * std::f32::consts::TAU).sin_cos();
        Pos::new(cos, sin)
    }

    /// Its momentum as an amount: what there is to convert into movement and changes in velocity.
    pub fn held(&self) -> f32 {
        0.5 * self.momentum.dot(self.momentum) / self.mass
    }

    /// The one way a velocity changes, whatever does it. The energy a push gives is the push times
    /// the movement it acted over: none where nothing moved, and less than none where the movement
    /// went against the push. The change itself is a conversion, turning, straight from the old
    /// velocity to the new one, through the center for a full turn. By itself it costs nothing; in an
    /// exchange with another entity `friction` takes that share of its energy: next to nothing for a
    /// small one, four times the packet's momentum for a full turn. Returns what was given and what
    /// the turning came to.
    fn push(&mut self, by: Pos, movement: Pos, friction: f32) -> (f32, Turned) {
        if by == Pos::default() {
            return (0.0, Turned::default());
        }
        let given = by.dot(movement).max(-self.held());
        (given, self.turn(by, given, friction))
    }

    /// Takes up a push and the energy it gives.
    fn turn(&mut self, by: Pos, given: f32, friction: f32) -> Turned {
        let before = self.momentum;
        let held = self.held() + given;
        let after = (self.momentum + by).unit() * (2.0 * self.mass * held).sqrt();
        let change = after - self.momentum;
        let cost = (friction * 0.5 * change.dot(change) / self.mass).min(held);
        self.momentum = after.unit() * (2.0 * self.mass * (held - cost)).sqrt();
        // Going straight from the old velocity to the new one, what it still had where it had the least is what
        // it kept all along. The rest of what it now has went into the change.
        let change = self.momentum - before;
        let nearest = (-before.dot(change) / change.dot(change).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        let least = before + change * nearest;
        let kept = 0.5 * least.dot(least) / self.mass;
        Turned { cost, kept, change: Pos::new(change.x.abs(), change.y.abs()) * (1.0 / self.mass) }
    }

    /// The packet's part of its cell's update. It goes where it picks in its cone, as far as its cells'
    /// masks let it. Which place that was costs nothing: what it holds changes only by the movement it
    /// covered and by what it ran into, as `Outcome` lists.
    pub fn resolve(&self, feedback: &[Feedback], constants: &Constants) -> Packet {
        let mut next = *self;
        let path = self.path(feedback, constants);
        // The tax on momentum exchanged with another entity: with whatever it bounces off, and with whatever
        // bounced off its field. What gravity grants, drag and its own turns are no such exchange.
        let friction = constants.friction_on(self.mass);
        next.position = path.to;
        let covered = next.position - self.position;

        // Where it veered, the way it picked is the way it now goes: a change of velocity that gives it nothing
        // and costs it nothing.
        let mut veering = Turned::default();
        if path.veered {
            let way = (path.picked - self.position) * self.mass - self.impulse * 0.5;
            veering = next.turn(way.unit() * next.momentum.length() - next.momentum, 0.0, 0.0);
        }

        // The impulses push it over what it covered, and drag, the efficiency of movement, pushes
        // against that. Where it covered nothing they still turn it, but give nothing: at rest what it
        // has left goes into turning, and what holds it up takes friction from that.
        let mut entered = self.impulse.dot(covered).max(-next.held());
        let against = covered * -(constants.burn * constants.drag * self.mass);
        let by = self.impulse + against;
        let (moving, turning) = if constants.standing {
            // As far as it meant to go down and was refused, it is granted what it takes to push down with as much as
            // one grant gives from a standstill. More than that never builds up, so it has nothing to hop with.
            let meant = path.picked - self.position;
            let down = meant.dot(self.impulse) > 0.0;
            let refused = if down { 1.0 - covered.dot(meant) / meant.dot(meant) } else { 0.0 };
            let moved = by.dot(covered).max(-next.held());
            let grant = refused.clamp(0.0, 1.0) * 0.5 * self.impulse.dot(self.impulse) / self.mass;
            let granted = (grant - next.held() - moved).max(0.0);
            let moving = entered - moved;
            entered += granted;
            (moving, next.turn(by, moved + granted, 0.0))
        } else {
            let (given, turning) = next.push(by, covered, 0.0);
            (entered - given, turning)
        };
        let mut turning = turning + veering;
        let arrived = next.momentum;

        // Whatever bounced off the field it was part of, a phase ago, as that field's cell shared it.
        let passed = feedback.iter().fold(Impact::default(), |a, f| a + f.passed);
        let mut exchanged = passed.energy;
        if passed.energy > 0.0 {
            turning += next.turn(passed.push, passed.energy, friction);
        }

        // Whatever stopped it turns around the momentum heading into it. Several constraints at one
        // point push as one, each by how squarely it is met. A boundary doesn't budge, so it turns all
        // of it and gives nothing. A density field budges by its mass: the packet turns less, and
        // leaves the energy that costs it with the field. Its bounce is the same whatever else bounces
        // off that field, and the field takes in the sum.
        // The mass behind a constraint, as the cell whose field it is says.
        let masks = masks(feedback);
        let body = |c: &Constraint| match c.obstruction {
            Obstruction::Density(way) => masks.iter().find(|m| m.by == way)?.body,
            Obstruction::Boundary => None,
        };
        let mut pushed = Pos::default();
        let mut left: [Bounce; 3] =
            std::array::from_fn(|n| Bounce { off: self.locale.0[n].unwrap_or_default(), left: Impact::default() });
        for stopped in [&path.stopped, &path.then] {
            // Its own field with nothing else in it has nobody to exchange with.
            let stopped: Vec<&Constraint> =
                stopped.iter().filter(|c| body(c).is_none_or(|body| body.mass > 0.0)).collect();
            let met = stopped.iter().map(|c| c.toward * next.momentum.dot(c.toward).max(0.0));
            let toward = met.fold(Pos::default(), |a, b| a + b).unit();
            let shares: Vec<f32> = stopped.iter().map(|c| next.momentum.dot(c.toward).max(0.0)).collect();
            let all: f32 = shares.iter().sum::<f32>().max(1e-12);
            // How readily what stopped it budges, and how fast it is already moving out of the way.
            // That is all a packet knows of it: not what else is bouncing off it.
            let (mut budges, mut going) = (0.0, 0.0);
            for (c, share) in stopped.iter().zip(&shares).filter(|(_, share)| **share > 0.0) {
                if let Some(body) = body(c) {
                    budges += (share / all).powi(2) / body.mass;
                    going += share / all * body.momentum.dot(toward) / body.mass;
                }
            }
            let heading = (next.momentum.dot(toward) / self.mass - going.max(0.0)).max(0.0);
            let push = toward * (heading * -2.0 / (1.0 / self.mass + budges));
            let swing = (next.momentum + push * 0.5) * (1.0 / self.mass);
            let (given, cost) = next.push(push, swing, friction);
            let fields: f32 = stopped.iter().zip(&shares).filter(|(c, _)| body(c).is_some()).map(|(_, s)| s).sum();
            for (c, share) in stopped.iter().zip(&shares) {
                if let (Obstruction::Density(off), Some(_), true) = (c.obstruction, body(c), *share > 0.0) {
                    let energy = -given * share / fields;
                    let bounce = left.iter_mut().find(|b| b.off == off).expect("only its locale answers a packet");
                    bounce.left = bounce.left + Impact { push: push * (-share / all), energy, weight: Pos::default() };
                }
            }
            exchanged += given;
            turning += cost;
            pushed += push;
        }

        // The tug of gravity on it, with the weight of whatever rests on it. As far as its way is refused,
        // it leaves that with what refuses it: a push with no energy, since nothing was covered. What one
        // thing in the way doesn't take, the next one does.
        let weight = self.impulse + passed.weight;
        let mut rest = weight;
        for stopped in [&path.stopped, &path.then] {
            let stopped: Vec<(&Constraint, f32)> = stopped
                .iter()
                .filter(|c| body(c).is_none_or(|body| body.mass > 0.0))
                .map(|c| (c, rest.dot(c.toward).max(0.0)))
                .collect();
            let all: f32 = stopped.iter().map(|(_, share)| share).sum();
            let toward = stopped.iter().fold(Pos::default(), |a, (c, share)| a + c.toward * *share).unit();
            let meant = (path.picked - self.position).dot(toward);
            if all <= 0.0 || meant <= 0.0 {
                continue;
            }
            let refused = (1.0 - covered.dot(toward) / meant).clamp(0.0, 1.0);
            let taken = toward * (rest.dot(toward) * refused);
            for (c, share) in &stopped {
                if let (Obstruction::Density(off), Some(_)) = (c.obstruction, body(c)) {
                    let bounce = left.iter_mut().find(|b| b.off == off).expect("only its locale answers a packet");
                    bounce.left.weight += taken * (share / all);
                }
            }
            rest -= taken;
        }
        next.bounces = left;

        // Contentment: in the dead zone, the magnitude reverts to zero.
        let mut dropped = 0.0;
        if next.velocity().length() < constants.contentment * self.mass {
            dropped = next.held();
            next.momentum = Pos::default();
        }

        // What it all converted into. What it handed on changes others' velocities.
        let handed = passed.energy - exchanged;
        let kept = self.held().min(turning.kept).min(next.held());
        let across = |v: Pos| if v == Pos::default() { along(self.momentum) } else { along(v) };
        let movement = across(covered) * kept + Pos::new(0.0, (-entered).max(0.0));
        let change = across(turning.change) * (next.held() - kept + handed).max(0.0);

        next.energy += turning.cost + dropped;
        next.outcome = Outcome {
            covered,
            entered,
            moving,
            arrived,
            pushed,
            passed: passed.push,
            bears: weight - rest,
            exchanged,
            turning: turning.cost,
            changed: turning.change,
            brought: self.held() + passed.energy,
            movement,
            change,
            burned: moving + turning.cost + dropped,
            eased: 0.0,
            dropped,
        };

        // The impulses laid over its masks, each kind once, however many cells signal it.
        next.impulse = Pos::default();
        let all: Vec<&Impulse> = masks.iter().flat_map(|m| &m.overlays).collect();
        for (n, i) in all.iter().enumerate() {
            if !all[..n].iter().any(|o| o.kind == i.kind) {
                next.impulse += i.momentum;
            }
        }
        next.intention = next.cone_with(next.impulse, constants).0;
        // In contention it keeps its claim, or draws one. After that it has it for a while longer.
        next.claim = self.claim();
        let contended = masks.iter().any(|m| m.contended);
        next.claimed = if contended { 1 + constants.priority as u32 } else { self.claimed.saturating_sub(1) };
        next.phase += 1;
        // Out of a spot it shares: on top of its own movement, and no momentum of its own.
        let apart = masks
            .iter()
            .fold(Pos::default(), |all, m| all + m.apart)
            .at_most(constants.room.min(FARTHEST - covered.length()).max(0.0));
        if apart != Pos::default() {
            let by = eased(next.position, apart, &masks, constants);
            // With no way out it stays, and the other is the one to move from now on.
            if by.dot(apart.unit()) < 0.5 * apart.length() {
                next.claim = u32::MAX;
            }
            next.position += by;
            next.intention += by;
            next.outcome.covered += by;
            next.outcome.eased = -self.impulse.dot(by);
        }
        next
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

/// Momentum a packet left with a density field it bounced off. It publishes that and is done: it
/// waits for no answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounce {
    /// The way to the cell whose field it is.
    pub off: Pos,
    pub left: Impact,
}

/// What passes from a packet to a field, and from there to the packets making it: energy, and which
/// way it pushes. Impacts add up, however many there are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Impact {
    pub push: Pos,
    pub energy: f32,
    /// The weight of what rests on the field. It has no energy, and no rule reads it.
    pub weight: Pos,
}

impl std::ops::Add for Impact {
    type Output = Impact;
    fn add(self, o: Impact) -> Impact {
        Impact { push: self.push + o.push, energy: self.energy + o.energy, weight: self.weight + o.weight }
    }
}

impl std::ops::Mul<f32> for Impact {
    type Output = Impact;
    fn mul(self, k: f32) -> Impact {
        Impact { push: self.push * k, energy: self.energy * k, weight: self.weight * k }
    }
}

/// What a packet's last update came to: how far it went, and where its energy came from and went.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The way it actually moved.
    pub covered: Pos,
    /// The energy its impulses gave over that. Below zero where it moved against them.
    pub entered: f32,
    /// The energy spent on moving: it became movement, and is gone.
    pub moving: f32,
    /// The momentum it arrived with, before anything in the way turned it.
    pub arrived: Pos,
    /// Momentum from whatever was in the way.
    pub pushed: Pos,
    /// Momentum from packets that bounced off the field it was part of.
    pub passed: Pos,
    /// The weight it leaves with whatever holds it up: the tug of gravity on it, and what rests on it.
    /// None while it falls freely.
    pub bears: Pos,
    /// The energy it got from exchanges with other packets' fields. Below zero where it gave.
    pub exchanged: f32,
    /// The energy friction took, from every exchange of momentum with another entity.
    pub turning: f32,
    /// How much its velocity changed, across and down, every change counted whichever way it went.
    pub changed: Pos,
    /// The momentum it came into this phase with, as an amount, with what packets bouncing off its field left it.
    pub brought: f32,
    /// What that, and what gravity gave, converted into, across and down. Movement: what kept its way, and what
    /// climbing took. Change in velocity: what now goes another way than it did, and what went on to others.
    /// Either is there again in the next phase, but for climbing. With `burned` that is all of it.
    pub movement: Pos,
    pub change: Pos,
    /// What resistance took, for good: drag, friction and contentment.
    pub burned: f32,
    /// What getting out of a spot it shared took: the height it gained by that, as energy.
    pub eased: f32,
    /// The energy burned by contentment.
    pub dropped: f32,
}
