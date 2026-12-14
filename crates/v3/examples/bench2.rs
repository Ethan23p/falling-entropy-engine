//! Times v03.02 passes on the full field: `cargo run -p v3 --release --example bench2 [-- LEVEL]`.
use std::time::Instant;
use v3::play::{PlayField, SIZE, count, world};

fn main() {
    let level = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(3);
    let t = Instant::now();
    let mut w = world(PlayField::Bolt, SIZE.0, SIZE.1, count(level, (SIZE.0 * SIZE.1) as usize), 1);
    println!("build {:?} for {} nodes, {} particles", t.elapsed(), w.nodes(), w.total());
    let t = Instant::now();
    for _ in 0..10 {
        w.pass();
    }
    println!("{:?} per pass", t.elapsed() / 10);
}
