//! How crowded nodes get: the most packets any node holds, and packets destroyed by the bound,
//! at each level: `cargo run -p v3 --release --example crowd -- [SIZE] [PASSES] [CAPACITY]`.
use v3::hosted::Rules;
use v3::play::{LEVELS, PlayField, count, packets_holding};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let size: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let passes: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(400);
    let capacity: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(v3::packet::CAPACITY);
    for kind in PlayField::ALL {
        for level in 0..LEVELS.len() {
            let mut world = packets_holding(kind, size, size, count(level, (size * size) as usize), 3, capacity);
            world.rules = Rules::default();
            let mut most = 0;
            for _ in 0..passes {
                world.pass();
                most = most.max(world.nodes.iter().map(|n| n.held.len()).max().unwrap_or(0));
            }
            println!(
                "{kind:?} level {level}: placed {}, most held {most}, destroyed {}",
                world.placed,
                world.destroyed()
            );
        }
    }
}
