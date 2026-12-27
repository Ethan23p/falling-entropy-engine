//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::Feedback;
use crate::{Field, Kind, Physics, Pos};

/// How far from itself a packet weighs up places to be, in cell separations: its locale's cells
/// answer for that much.
const SIGHT: f32 = 1.0;
/// The places it weighs up: this many ways, at each of these shares of `SIGHT`.
const WAYS: usize = 24;
const NEAR: [f32; 12] = [0.02, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Matter is mass alone.
    pub mass: f32,
    pub position: Pos,
    /// The move it made in its last phase.
    pub velocity: Pos,
    /// Where it was heading when it made that move.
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

    /// The packet's part of its cell's update: of the places around it, it heads for the one with
    /// the least loss, a stride at a time. Where it is already the best place, it stays.
    pub fn resolve(&self, feedback: &[&Feedback], physics: &Physics) -> Packet {
        let mut best = (self.loss(self.position, feedback) - 1e-5, self.position);
        for near in NEAR {
            for k in 0..WAYS {
                let (y, x) = (k as f32 / WAYS as f32 * std::f32::consts::TAU).sin_cos();
                let place = inside(self.position + Pos::new(x, y) * (near * SIGHT), feedback);
                let loss = self.loss(place, feedback);
                if loss < best.0 {
                    best = (loss, place);
                }
            }
        }
        let intention = best.1;
        let velocity = (intention - self.position).at_most(physics.stride);
        Packet { position: self.position + velocity, velocity, intention, phase: self.phase + 1, ..*self }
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
