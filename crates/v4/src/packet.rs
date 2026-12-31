//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::Pos;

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
    /// Where it means to be next phase: the likeliest place in its cone, with the mask laid over it. The cells answer it before it moves.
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
    /// Its tag, which goes with it from cell to cell: one more for every phase it is a stray, up to `MOST_STRAY`, and one
    /// less for every phase it isn't. Of the strays around, the one with the most goes first.
    pub score: u32,
    /// For telling packets apart, nothing else.
    pub colour: u32,
}

impl Packet {
    pub fn new(mass: f32, position: Pos, velocity: Pos, colour: u32) -> Packet {
        let intention = position + velocity.at_most(FARTHEST);
        let (locale, outcome) = Default::default();
        Packet {
            mass,
            position,
            momentum: velocity * mass,
            intention,
            locale,
            energy: 0.0,
            bounces: Default::default(),
            outcome,
            phase: 0,
            twin: 0,
            score: 0,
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

    /// Its momentum as an amount: what there is to convert into movement and changes in velocity.
    pub fn held(&self) -> f32 {
        0.5 * self.momentum.dot(self.momentum) / self.mass
    }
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
    /// The energy burned by contentment.
    pub dropped: f32,
}
