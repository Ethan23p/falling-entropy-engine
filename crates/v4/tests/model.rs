//! What v4 promises, on published state: order independence, conservation, one cell per packet,
//! and no move past a hard constraint. Then instruments: what density does to matter.

use v4::*;

fn packet(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), 0)
}

/// A crowd of light and heavy packets scattered over the field by a fixed pattern.
fn crowd(physics: &Physics, n: usize) -> Vec<Packet> {
    let (a, b) = physics.space.bounds();
    (0..n)
        .map(|k| {
            let u = (k as f32 * 0.618_034).fract();
            let v = (k as f32 * 0.754_877_7).fract();
            let (vx, vy) = ((k as f32 * 0.37).sin() * 0.4, (k as f32 * 0.73).cos() * 0.4);
            packet(1.0 + (k % 2) as f32, a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * v, vx, vy)
        })
        .collect()
}

#[test]
fn update_any_order_gives_the_same_universe() {
    let physics = Physics::new(8, 8);
    let packets = crowd(&physics, 120);
    let mut swept = Universe::new(physics, &packets);
    let mut shuffled = swept.clone();
    for _ in 0..20 {
        swept.advance();
    }
    // Cells picked by a hash, so neighbours drift apart as far as the phase check lets them.
    let (mut seed, mut slept, mut drift) = (7u64, 0, false);
    while shuffled.cells.iter().any(|c| c.phase < 20) {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let i = (seed >> 33) as usize % shuffled.cells.len();
        if shuffled.cells[i].phase < 20 && !shuffled.update(i) {
            slept += 1;
        }
        let phases = shuffled.cells.iter().map(|c| c.phase);
        drift |= phases.clone().max() != phases.min();
    }
    assert!(slept > 0 && drift, "the shuffle never put cells out of step");
    assert_eq!(swept, shuffled);
}

#[test]
fn conservation_momentum_and_matter() {
    let physics = Physics::new(10, 10);
    let packets = crowd(&physics, 260);
    let mut u = Universe::new(physics, &packets);
    let start = u.momentum();
    for _ in 0..200 {
        u.advance();
    }
    let l = u.ledger();
    assert_eq!(u.packets().count() + l.lost as usize, packets.len());
    let drift = u.momentum() + l.burned + l.absorbed + l.destroyed - l.granted - start;
    assert!(drift.length() < 0.05, "drift {drift:?} of {:?} granted", l.granted);
}

#[test]
fn cache_one_cell_per_packet_and_inside_the_field() {
    let physics = Physics::new(8, 8);
    let mut u = Universe::new(physics, &crowd(&physics, 150));
    let (a, b) = physics.space.bounds();
    for _ in 0..100 {
        u.advance();
        assert_eq!(u.packets().count(), 150);
        for (i, c) in u.cells.iter().enumerate() {
            for p in &c.cached {
                assert_eq!(physics.space.region(p.position), i);
                assert!(p.position.x >= a.x - 1e-3 && p.position.x <= b.x + 1e-3, "{p:?}");
                assert!(p.position.y >= a.y - 1e-3 && p.position.y <= b.y + 1e-3, "{p:?}");
            }
        }
    }
}

#[test]
fn feedback_every_packet_hears_from_three_cells() {
    let physics = Physics::new(8, 8);
    let mut u = Universe::new(physics, &crowd(&physics, 150));
    for _ in 0..30 {
        for p in u.packets() {
            assert_eq!(u.feedback_for(p).len(), 3, "{p:?}");
        }
        u.advance();
    }
}

#[test]
fn density_a_lone_packet_never_blocks_itself() {
    let mut physics = Physics::new(12, 6);
    (physics.gravity, physics.burn) = (0.0, 0.0);
    let mut u = Universe::new(physics, &[packet(2.0, 1.0, 2.0, 0.3, 0.05)]);
    for _ in 0..25 {
        u.advance();
    }
    let p = u.packets().next().unwrap();
    assert!((p.position.x - 8.5).abs() < 1e-3 && (p.velocity.x - 0.3).abs() < 1e-5, "{p:?}");
}

/// A cell packed with `mass`, and a packet of `mover` heading into it.
fn meet(mover: f32, mass: f32) -> Resolved {
    let mut physics = Physics::new(7, 7);
    physics.gravity = 0.0;
    let i = physics.space.at(3, 3).unwrap();
    let c = physics.space.spot(i);
    let mut packets = Vec::new();
    for n in std::iter::once(i).chain(physics.space.neighbours(i)) {
        let c = physics.space.spot(n);
        packets.extend((0..4).map(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_2;
            packet(mass, c.x + a.cos() * 0.25, c.y + a.sin() * 0.25, 0.0, 0.0)
        }));
    }
    let p = packet(mover, c.x - 1.9, c.y, 0.55, 0.0);
    packets.push(p);
    Universe::new(physics, &packets).resolve(&p)
}

#[test]
fn constraint_a_light_packet_cannot_climb_among_heavy_ones() {
    let r = meet(1.0, 2.0);
    let c = r.constraints.first().expect("stopped by the density");
    assert!(matches!(c.obstruction, Obstruction::Density(_)) && c.along < 1.0);
    assert!(r.packet.velocity.x < 0.0 && !r.presses.is_empty());
}

#[test]
fn constraint_a_heavy_packet_moves_among_light_ones() {
    assert!(meet(2.0, 1.0).constraints.is_empty());
}

#[test]
fn constraint_a_corner_holds_both_ways() {
    let mut physics = Physics::new(6, 6);
    (physics.gravity, physics.burn) = (0.0, 0.0);
    let (_, corner) = physics.space.bounds();
    let start = packet(1.0, corner.x - 0.1, corner.y - 0.1, 0.3, 0.3);
    let r = Universe::new(physics, &[start]).resolve(&start);
    assert_eq!(r.constraints.len(), 2, "{r:?}");
    assert!(r.packet.velocity.x < 0.0 && r.packet.velocity.y < 0.0, "{r:?}");
}

#[test]
fn feedback_each_cell_gives_gravity_whole() {
    let physics = Physics::new(6, 6);
    let p = packet(2.0, 2.2, 2.1, 0.0, 0.0);
    let u = Universe::new(physics, &[p]);
    for (_, f) in u.feedback_for(&p) {
        let pull: Vec<_> = f.impulses.iter().filter(|i| i.source == Source::Gravity).collect();
        assert!(pull.len() == 1 && (pull[0].momentum.y - physics.gravity * p.mass).abs() < 1e-6);
    }
}

#[test]
fn contentment_a_slow_packet_comes_to_rest() {
    let mut physics = Physics::new(4, 4);
    physics.gravity = 0.0;
    let slow = physics.content_under(2.0) * 0.9;
    let u = Universe::new(physics, &[packet(2.0, 1.5, 1.0, slow, 0.0)]);
    let r = u.resolve(u.packets().next().unwrap());
    assert!(r.content && r.packet.velocity == Pos::default() && r.packet.energy > 0.0);
}
