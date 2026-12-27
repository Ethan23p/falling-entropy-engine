//! What v4 promises, on published state: order independence, matter conserved, one cell per packet,
//! gravity counted once. Then the hypothetical the model is being aligned on.

use v4::*;

fn packet(mass: f32, x: f32, y: f32) -> Packet {
    Packet::new(mass, Pos::new(x, y), 0)
}

/// Packets of three masses scattered over the field by a fixed pattern.
fn crowd(physics: &Physics, n: usize) -> Vec<Packet> {
    let (a, b) = physics.space.bounds();
    (0..n)
        .map(|k| {
            let u = (k as f32 * 0.618_034).fract();
            let v = (k as f32 * 0.754_877_7).fract();
            packet([1.0, 2.0, 4.0][k % 3], a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * v)
        })
        .collect()
}

#[test]
fn update_any_order_gives_the_same_universe() {
    for physics in [Physics { pace: 0.9, ..Physics::new(8, 8) }, Physics::of(Space::column(6))] {
        let mut swept = Universe::new(physics, &crowd(&physics, 40));
        let mut shuffled = swept.clone();
        for _ in 0..15 {
            swept.advance();
        }
        // Cells picked by a hash, so neighbours drift apart as far as the phase check lets them.
        let (mut seed, mut slept, mut drift) = (7u64, 0, false);
        while shuffled.cells.iter().any(|c| c.phase < 15) {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let i = (seed >> 33) as usize % shuffled.cells.len();
            if shuffled.cells[i].phase < 15 && !shuffled.update(i) {
                slept += 1;
            }
            let phases = shuffled.cells.iter().map(|c| c.phase);
            drift |= phases.clone().max() != phases.min();
        }
        assert!(slept > 0 && drift, "the shuffle never put cells out of step");
        assert_eq!(swept, shuffled);
    }
}

#[test]
fn cache_one_cell_per_packet_and_inside_the_field() {
    let physics = Physics { pace: 0.9, ..Physics::new(8, 8) };
    let mut u = Universe::new(physics, &crowd(&physics, 90));
    let mass: f32 = u.packets().map(|p| p.mass).sum();
    let (a, b) = physics.space.bounds();
    for _ in 0..40 {
        u.advance();
        assert_eq!(u.packets().count(), 90);
        assert_eq!(u.packets().map(|p| p.mass).sum::<f32>(), mass);
        for (i, c) in u.cells.iter().enumerate() {
            for p in &c.cached {
                assert_eq!(physics.space.region(p.position), i);
                assert_eq!(u.feedback_for(p).len(), 3, "{p:?}");
                assert!(p.position.x >= a.x - 1e-3 && p.position.x <= b.x + 1e-3, "{p:?}");
                assert!(p.position.y >= a.y - 1e-3 && p.position.y <= b.y + 1e-3, "{p:?}");
            }
        }
    }
}

#[test]
fn gravity_counts_once_however_many_cells_signal_it() {
    let physics = Physics::new(6, 6);
    let p = packet(2.0, 2.2, 2.1);
    let u = Universe::new(physics, &[p]);
    let all: Vec<&Feedback> = u.feedback_for(&p).into_iter().map(|(_, f)| f).collect();
    assert_eq!(all.len(), 3);
    let lower = p.position + Pos::new(0.0, 0.5);
    assert!((p.loss(lower, &all) + 0.5 * p.mass * physics.gravity).abs() < 1e-6);
}

#[test]
fn density_a_packet_never_meets_its_own() {
    let physics = Physics { gravity: 0.0, ..Physics::new(6, 6) };
    let start = packet(2.0, 2.2, 2.1);
    let mut u = Universe::new(physics, &[start]);
    for _ in 0..10 {
        u.advance();
    }
    assert_eq!(u.packets().next().unwrap().position, start.position);
}

/// A packet let go at the top of a column, phase by phase for eight seconds at 60 phases each.
fn fall(mass: f32) -> Vec<Packet> {
    let mut u = Universe::new(Physics::of(Space::column(7)), &[packet(mass, 0.0, 0.0)]);
    let step = |_| {
        u.advance();
        *u.packets().next().unwrap()
    };
    (0..480).map(step).collect()
}

#[test]
fn fall_a_lone_packet_speeds_up_bounces_and_comes_to_rest() {
    let path = fall(2.0);
    let floor = 6.5;
    let landed = path.iter().position(|p| p.position.y >= floor - 1e-3).expect("it lands");
    assert!(path[..landed].windows(2).all(|w| w[1].velocity.y > w[0].velocity.y), "it speeds up all the way");
    let top = |from: usize| path[from..].iter().map(|p| p.position.y).fold(floor, f32::min);
    assert!(top(landed) < floor - 0.5 && top(landed) > 3.0, "it bounces, lower than it fell from: {}", top(landed));
    let last = &path[240..];
    assert!(last.iter().all(|p| p.velocity == Pos::default() && (p.position.y - floor).abs() < 1e-3), "{last:?}");
    assert!(path.iter().all(|p| p.position.x.abs() < 1e-3), "nothing pushes it sideways");
}

#[test]
fn fall_is_the_same_for_every_mass() {
    let (light, heavy) = (fall(1.0), fall(5.0));
    assert!(light.iter().zip(&heavy).take(60).all(|(l, h)| l.position.distance(h.position) < 0.02));
}

/// Three cells, one above the other, and four packets: the lightest, two in the middle, the heaviest.
#[test]
fn hypothetical_the_heaviest_ends_lowest() {
    let starts = [
        [(-0.1, 0.2), (-0.2, 0.9), (0.2, 1.0), (0.05, 2.1)],
        [(-0.1, 0.2), (-0.2, 2.1), (0.2, 2.2), (0.05, 1.0)],
        [(0.1, 2.2), (-0.2, 1.2), (0.2, 0.3), (0.0, -0.2)],
    ];
    for (n, start) in starts.iter().enumerate() {
        let masses = [1.0, 2.0, 2.0, 4.0];
        let packets: Vec<Packet> = start.iter().zip(masses).map(|(s, m)| packet(m, s.0, s.1)).collect();
        let mut u = Universe::new(Physics::of(Space::column(3)), &packets);
        for t in 0..480 {
            u.advance();
            let of = |m: f32| u.packets().filter(move |p| p.mass == m).map(|p| p.position.y);
            let (light, heavy) = (of(1.0).next().unwrap(), of(4.0).next().unwrap());
            let middle: Vec<f32> = of(2.0).collect();
            // The heaviest is lowest for good; how the light ones hover above it is still open.
            if t >= 240 {
                assert!(heavy > light && middle.iter().all(|&m| m <= heavy), "start {n}: {light} {middle:?} {heavy}");
            }
        }
    }
}
