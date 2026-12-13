//! Times passes on the full play field: `cargo run -p v3 --release --example bench [-- LEVEL]`.
use std::time::Instant;
use v3::Sim;
use v3::play::{PlayField, SIZE, count, physics, seeds};

fn main() {
    let level = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(3);
    let physics = physics(PlayField::Bolt, SIZE.0, SIZE.1);
    let t = Instant::now();
    let seeded = seeds(&physics, count(level, (SIZE.0 * SIZE.1) as usize), 1);
    let mut sim = Sim::new(physics, 1, |_| 0);
    for (p, c) in seeded {
        sim.add_wanderer(p, c);
    }
    println!("build {:?} for {} nodes, {} particles", t.elapsed(), sim.nodes.len(), sim.particles.len());
    let mut colors = vec![0; sim.nodes.len()];
    let t = Instant::now();
    for _ in 0..2 {
        sim.pass_drawing(&mut colors);
    }
    println!("{:?} per pass", t.elapsed() / 2);
}
