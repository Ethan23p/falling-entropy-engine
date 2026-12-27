//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::Feedback;
use crate::{Field, Kind, Physics, Pos};

/// How far from itself a packet weighs up places to be, in cell separations: its locale's cells
/// answer for that much.
const SIGHT: f32 = 1.0;
/// The places it weighs up: this many ways, at each of these shares of `SIGHT`.
const WAYS: usize = 24;
const NEAR: [f32; 12] = [0.02, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

/// The farthest a packet moves in a phase, 1 / sqrt(3) cell separations: from anywhere in a region
/// that ends in the same region or an adjacent one, whose cell can take the packet up.
const FARTHEST: f32 = 0.577_35;
/// Losses closer than this are as good as each other.
const EVEN: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Matter is mass alone.
    pub mass: f32,
    pub position: Pos,
    /// A vector, like a joystick: how far it moves in a phase, and which way. It carries over from
    /// phase to phase.
    pub velocity: Pos,
    /// The place its cells last drew it toward.
    pub intention: Pos,
    pub phase: u32,
    /// For telling packets apart, nothing else.
    pub colour: u32,
}

impl Packet {
    /// A packet at rest.
    pub fn new(mass: f32, position: Pos, colour: u32) -> Packet {
        Packet { mass, position, velocity: Pos::default(), intention: position, phase: 0, colour }
    }

    /// The loss of being at `p`, by what its cells tell it: the local density there, plus its own
    /// mass times how high that is. Every cell signals the same gravity, so it counts once.
    pub fn loss(&self, p: Pos, feedback: &[&Feedback]) -> f32 {
        let (density, height) = self.loss_parts(p, feedback);
        density + height
    }

    /// The two parts of the loss at `p`: density's and gravity's.
    pub fn loss_parts(&self, p: Pos, feedback: &[&Feedback]) -> (f32, f32) {
        let of = |kind| fields(feedback).filter(move |f: &&Field| f.kind == kind);
        let density = of(Kind::Density).map(|f| f.at(p).max(0.0)).sum::<f32>() / 3.0;
        let height = of(Kind::Gravity).next().map_or(0.0, |f| f.slope * (p - self.position).dot(f.rises));
        (density, self.mass * height)
    }

    /// The packet's part of its cell's update. Of the places around it, the one with the least loss
    /// draws it, as hard as the loss falls on the way there; that adds to the velocity it already
    /// has. It moves by its velocity, and what a boundary cuts short comes back deflected.
    pub fn resolve(&self, feedback: &[&Feedback], physics: &Physics) -> Packet {
        let here = self.loss(self.position, feedback);
        let mut best = (here, self.position);
        for near in NEAR {
            for k in 0..WAYS {
                let (y, x) = (k as f32 / WAYS as f32 * std::f32::consts::TAU).sin_cos();
                let place = inside(self.position + Pos::new(x, y) * (near * SIGHT), feedback);
                let loss = self.loss(place, feedback);
                // Of places as good as each other, the nearest.
                let nearer = place.distance(self.position) < best.1.distance(self.position) - 1e-4;
                if loss < best.0 - EVEN || (nearer && loss < (best.0 + EVEN).min(here - EVEN)) {
                    best = (loss, place);
                }
            }
        }
        // How steeply the loss falls on the way there is how hard it is drawn.
        let (loss, intention) = best;
        let way = intention - self.position;
        let pull = way.unit() * ((here - loss) / way.length().max(EVEN) / self.mass);
        // Drag comes from what it moves through: none where there is nothing.
        let crowd = self.loss_parts(self.position, feedback).0;
        let mut velocity = self.velocity * (1.0 - physics.drag * crowd).max(0.0) + pull * (physics.pace * physics.pace);
        velocity = velocity.at_most(FARTHEST);
        // Contentment: in the dead zone, the magnitude reverts to zero.
        if velocity.length() < physics.contentment {
            velocity = Pos::default();
        }
        let mut position = self.position + velocity;
        for f in fields(feedback).filter(|f| f.kind == Kind::Boundary) {
            let past = f.at(position) - 1.0;
            if past > 0.0 {
                position -= f.rises * (past / f.slope);
                let into = velocity.dot(f.rises).max(0.0);
                velocity -= f.rises * (into * (2.0 - physics.friction));
            }
        }
        Packet { position, velocity, intention, phase: self.phase + 1, ..*self }
    }
}

fn fields<'a>(feedback: &'a [&Feedback]) -> impl Iterator<Item = &'a Field> {
    feedback.iter().flat_map(|f| &f.fields)
}

/// `p`, held to where every boundary field reads 1 at most: the hard constraint.
fn inside(mut p: Pos, feedback: &[&Feedback]) -> Pos {
    for f in fields(feedback).filter(|f| f.kind == Kind::Boundary) {
        p -= f.rises * ((f.at(p) - 1.0).max(0.0) / f.slope);
    }
    p
}
