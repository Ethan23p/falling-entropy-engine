//! Matter as the app shows it: a mass, and the colour that goes with it.

use v4::{Packet, Pos};

pub const YELLOW: f32 = 1.0;
pub const CYAN: f32 = 2.0;
pub const GREEN: f32 = 3.0;
pub const PINK: f32 = 4.0;
pub const VIOLET: f32 = 5.0;

/// Every mass with its name and colour, lightest first.
pub const MATTER: [(f32, &str, u32); 5] = [
    (YELLOW, "Yellow", 0xffd23e),
    (CYAN, "Cyan", 0x3cc8e0),
    (GREEN, "Green", 0x7ed956),
    (PINK, "Pink", 0xff7ac0),
    (VIOLET, "Violet", 0x9a7cfe),
];

/// The colour of a mass: that of the nearest one that has one.
pub fn colour(mass: f32) -> u32 {
    let nearest = MATTER.iter().min_by(|a, b| (a.0 - mass).abs().total_cmp(&(b.0 - mass).abs()));
    nearest.expect("there is matter").2
}

/// A packet in its colour, moving by cells per phase.
pub fn packet(mass: f32, at: Pos, velocity: Pos) -> Packet {
    Packet::new(mass, at, velocity, colour(mass))
}
