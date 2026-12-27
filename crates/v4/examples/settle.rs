//! Prints how a pour of heavy (2) and light (1) packets settles: heights, speeds, energy and the books, by phase.
//! `cargo run --release -p v4 --example settle`

use v4::*;

fn main() {
    let physics = Physics::new(16, 16);
    let mut packets = Vec::new();
    for k in 0..240 {
        let (row, col) = (k / 24, k % 24);
        let mass = if row < 5 { 2.0 } else { 1.0 };
        let wobble = (k as f32 * 1.7).sin() * 0.1;
        packets.push(Packet::new(
            mass,
            Pos::new(2.0 + col as f32 * 0.5 + wobble, 1.0 + row as f32 * 0.6),
            Pos::default(),
            0,
        ));
    }
    let mut u = Universe::new(physics, &packets);
    let start = u.momentum();
    println!("phase  heavy_y light_y  speed  moved  most_in_cell  drift lost");
    for phase in 0..=1200 {
        let before: Vec<Pos> = u.packets().map(|p| p.position).collect();
        if phase % 100 == 0 {
            let mean = |mass: f32| {
                let ys: Vec<f32> = u.packets().filter(|p| p.mass == mass).map(|p| p.position.y).collect();
                ys.iter().sum::<f32>() / ys.len() as f32
            };
            let speed = u.packets().map(|p| p.velocity.length()).sum::<f32>() / before.len() as f32;
            let moved = u.packets().map(|p| u.resolve(p).packet.position.distance(p.position)).sum::<f32>()
                / before.len() as f32;
            let most = u.cells.iter().map(|c| c.cached.len()).max().unwrap();
            let l = u.ledger();
            let drift = u.momentum() + l.burned + l.absorbed + l.destroyed - l.granted - start;
            println!(
                "{phase:5}  {:6.2} {:6.2}  {speed:.4} {moved:.4}  {most:3}  {:.4} {}",
                mean(2.0),
                mean(1.0),
                drift.length(),
                l.lost
            );
        }
        u.advance();
    }
    for r in 0..16 {
        let row: Vec<String> = (0..16)
            .map(|c| {
                let cell = &u.cells[r * 16 + c];
                let heavy = cell.cached.iter().filter(|p| p.mass == 2.0).count();
                format!("{heavy}/{}", cell.cached.len() - heavy)
            })
            .collect();
        println!("{}{}", if r % 2 == 1 { "  " } else { "" }, row.join(" ").replace("0/0", " . "));
    }
}
