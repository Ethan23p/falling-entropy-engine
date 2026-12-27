//! Packets, the physics bodies: matter with a position of its own, moving between fields.

use crate::cell::{Constraint, Feedback, Ledger, Obstruction, Press};
use crate::{Physics, Pos, TRAVEL};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Matter is mass alone.
    pub mass: f32,
    pub position: Pos,
    /// A vector, like a joystick: magnitude and directionality.
    pub velocity: Pos,
    /// Where it means to be next phase.
    pub intention: Pos,
    /// Free-flowing, like heat: what the packet has burned.
    pub energy: f32,
    pub phase: u32,
    /// For telling packets apart, nothing else.
    pub colour: u32,
}

/// Everything a packet worked out from its feedback, in the order it worked it out.
#[derive(Clone, Debug)]
pub struct Resolved {
    /// The hard constraint that stopped it: the first one along its trajectory.
    pub constraint: Option<Constraint>,
    /// Its impulses, added up.
    pub impulse: Pos,
    /// Its velocity off the constraint, before the impulses.
    pub deflected: Pos,
    /// Did it come to rest in its dead zone?
    pub content: bool,
    pub packet: Packet,
    /// What it pressed into the density field that stopped it.
    pub press: Option<Press>,
    pub ledger: Ledger,
}

impl Packet {
    /// A packet at `position`, meaning to move by all its velocity.
    pub fn new(mass: f32, position: Pos, velocity: Pos, colour: u32) -> Packet {
        let intention = position + velocity.at_most(TRAVEL);
        Packet { mass, position, velocity, intention, energy: 0.0, phase: 0, colour }
    }

    pub fn momentum(&self) -> Pos {
        self.velocity * self.mass
    }

    /// Its intended trajectory.
    pub fn trajectory(&self) -> Pos {
        self.intention - self.position
    }

    /// The packet's part of its cell's update. It moves along its intention as far as its hard
    /// constraints allow, deflects off the one that stopped it, takes up its impulses, and settles
    /// on its next intention. Every move was checked by the cells before it is made: an impulse
    /// changes the next intention, never the move being made.
    pub fn resolve(&self, feedback: &[&Feedback], physics: &Physics) -> Resolved {
        let mut ledger = Ledger::default();

        // Set hard constraints: every cell's counts the same, and the first one met holds.
        let constraint =
            feedback.iter().filter_map(|f| f.constraint).reduce(|a, b| if b.along < a.along { b } else { a });

        // Aggregate impulses: each cell gives its own share, so they add up.
        let mut impulse = Pos::default();
        for i in feedback.iter().flat_map(|f| &f.impulses) {
            impulse += i.momentum;
            if i.source == crate::Source::Gravity {
                ledger.granted += i.momentum;
            }
        }

        // Compute the new state: move, and burn for the distance.
        let mut packet = *self;
        packet.position = constraint.map_or(self.intention, |c| c.point);
        let speed = self.velocity.length();
        if speed > 0.0 {
            let travelled = packet.position.distance(self.position) / speed;
            let burned = self.velocity * (physics.drag_share() * travelled.min(1.0));
            packet.velocity -= burned;
            packet.burn(burned, &mut ledger);
        }

        // Deflect off what stopped it: an exchange between the packet and the mass the obstruction
        // stands for, split by mass, coming apart slower than they came together by friction.
        let mut press = None;
        if let Some(c) = constraint {
            let closing = (packet.velocity - c.velocity).dot(c.toward).max(0.0);
            let theirs = if c.mass.is_finite() { c.mass / (c.mass + self.mass) } else { 1.0 };
            let keep = physics.keep(self.mass);
            let given = closing * theirs * (1.0 + keep);
            packet.velocity -= c.toward * given;
            packet.energy += self.mass * closing * theirs * (1.0 - keep);
            let momentum = c.toward * (self.mass * given);
            match c.obstruction {
                Obstruction::Boundary => ledger.absorbed += momentum,
                Obstruction::Density(cell) => press = Some(Press { cell, momentum }),
            }
        }
        let deflected = packet.velocity;
        packet.velocity += impulse * (1.0 / self.mass);

        // Contentment: inside the dead zone, the magnitude reverts to zero.
        let content = packet.velocity.length() < physics.content_under(self.mass);
        if content {
            packet.burn(packet.velocity, &mut ledger);
            packet.velocity = Pos::default();
        }

        packet.intention = packet.position + packet.velocity.at_most(TRAVEL);
        packet.phase += 1;
        Resolved { constraint, impulse, deflected, content, packet, press, ledger }
    }

    /// Books `velocity`, already taken off the packet, as burned into its energy.
    fn burn(&mut self, velocity: Pos, ledger: &mut Ledger) {
        ledger.burned += velocity * self.mass;
        self.energy += velocity.length() * self.mass;
    }
}
