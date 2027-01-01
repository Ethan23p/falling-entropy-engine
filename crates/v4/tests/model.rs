//! What v4 promises, on published state: order independence, matter conserved, one cell per packet,
//! gravity counted once, no move past a hard constraint. How a crowd ends up is for eyes, not tests.

use v4::*;

fn packet(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), 0)
}

/// Packets of three masses scattered over the field by a fixed pattern, all on the move.
fn crowd(physics: &Physics, n: usize) -> Vec<Packet> {
    (0..n)
        .map(|k| {
            let cell = physics.space.spot(k * 7 % physics.space.len());
            let (angle, far) = (k as f32 * 2.4, 0.48 * (k as f32 * 0.754_877_7).fract());
            let (vx, vy) = ((k as f32 * 0.37).sin() * 0.4, (k as f32 * 0.73).cos() * 0.4);
            packet([1.0, 2.0, 4.0][k % 3], cell.x + far * angle.cos(), cell.y + far * angle.sin(), vx, vy)
        })
        .collect()
}

/// The one packet, let go in `physics`, phase by phase.
fn alone(physics: Physics, start: Packet, phases: usize) -> Vec<Packet> {
    let mut u = Universe::new(physics, &[start]);
    let step = |_| {
        u.advance();
        u.packets().next().unwrap()
    };
    (0..phases).map(step).collect()
}

/// What gravity pushes a packet with in a phase, with the constants of these tests.
fn tug(p: &Packet) -> Pos {
    Pos::new(0.0, p.mass * Physics::new(3, 3).constants.gravity)
}

/// The energy one push of gravity's gives a packet from a standstill: as much as it has to push with where it is held up.
fn one_push(p: &Packet) -> f32 {
    0.5 * tug(p).dot(tug(p)) / p.mass
}

/// Density fields pass on what bounces off them.
fn passing(physics: Physics) -> Physics {
    physics.with(|c| c.transfer = true)
}

/// Each cell has room for one packet of this mass, so that anything else runs into it.
fn room_for(mass: f32, physics: Physics) -> Physics {
    physics.with(|c| c.dense = mass / 3.0)
}

/// Straight ahead, or not at all: the simple form, for what is worked out to the last digit.
fn straight(physics: Physics) -> Physics {
    physics.with(|c| c.turn = 0.0)
}

/// No costs, and no chance.
fn frictionless(physics: Physics) -> Physics {
    straight(physics).with(|c| {
        c.gravity = 0.0;
        c.drag = 0.0;
        c.friction = 0.0;
        c.contentment = 0.0;
    })
}

#[test]
fn update_any_order_gives_the_same_universe() {
    let (field, column) = (Physics::new(8, 8), Physics::of(Space::column(6)));
    for physics in [passing(field), passing(column), straight(passing(field)), easing(field)] {
        let mut swept = Universe::new(physics, &crowd(&physics, 60));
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
}

#[test]
fn cache_one_cell_per_packet_and_inside_the_field() {
    let physics = Physics::new(8, 8);
    let mut u = Universe::new(physics, &crowd(&physics, 150));
    let mass: f32 = u.packets().map(|p| p.mass).sum();
    for _ in 0..200 {
        u.advance();
        assert_eq!(u.packets().count(), 150);
        assert_eq!(u.packets().map(|p| p.mass).sum::<f32>(), mass);
        for (i, c) in u.cells.iter().enumerate() {
            for p in &c.cached {
                // To rounding: a packet on a shared side is in both hexagons and cached by one cell.
                assert!(physics.space.holds(i, p.position + physics.space.spot(i)), "{p:?}");
                assert_eq!(p.locale.cells().count(), 3, "{p:?}");
            }
            for (n, p) in c.cached.iter().enumerate() {
                assert_eq!(u.feedback_for(i, n).len(), 3, "{p:?}");
            }
        }
    }
}

#[test]
fn boundary_nothing_leaves_the_hexagons_however_fast() {
    // One packet at a time, so that only the edge stops it.
    let physics = frictionless(Physics::new(4, 4));
    for k in 0..400 {
        let cell = k % physics.space.len();
        let (c, turn) = (physics.space.spot(cell), k as f32 * 2.4);
        let speed = 0.05 + 0.6 * (k as f32 * 0.618_034).fract();
        let start = packet(1.0, c.x + 0.3 * turn.sin(), c.y + 0.3 * turn.cos(), speed * turn.cos(), speed * turn.sin());
        for p in alone(physics, start, 60) {
            assert!(physics.space.holds(physics.space.region(p.position), p.position), "{start:?} got to {p:?}");
            assert!((p.velocity().length() - speed).abs() < 1e-3, "{start:?} changed speed: {p:?}");
        }
    }
}

#[test]
fn boundary_two_sides_met_squarely_send_a_packet_straight_back() {
    let physics = frictionless(Physics::new(4, 4));
    let tip = physics.space.spot(physics.space.at(3, 1).unwrap());
    let end = alone(physics, packet(1.0, tip.x, tip.y, 0.0, 0.05), 30)[29];
    assert!((end.position.x - tip.x).abs() < 1e-3 && end.velocity().y < -0.049, "{end:?}");
}

#[test]
fn gravity_counts_once_however_many_cells_signal_it() {
    let physics = Physics::new(6, 6);
    let p = packet(2.0, 2.2, 2.1, 0.0, 0.0);
    let mut u = Universe::new(physics, &[p]);
    let i = physics.space.region(p.position);
    assert_eq!(
        u.feedback_for(i, 0).iter().filter(|f| f.mask.as_ref().is_some_and(|m| m.overlays.len() == 1)).count(),
        3
    );
    u.advance();
    let first = u.packets().next().unwrap().outcome.arrived.y;
    // Less a hair of drag.
    assert!((first / (2.0 * physics.constants.gravity) - 1.0).abs() < 0.03, "{first}, in its first phase already");
}

#[test]
fn update_is_the_same_anywhere_on_the_play_field() {
    // The same packets around two cells far apart, and away from the edge for as long as this runs.
    let physics = passing(Physics::new(24, 24));
    let run = |r: i64, c: i64| {
        let hub = physics.space.at(r, c).unwrap();
        let cells: Vec<usize> = std::iter::once(hub).chain(physics.space.neighbours(hub)).collect();
        let place = |k: usize| {
            let (angle, far) = (k as f32 * 2.4, 0.48 * (k as f32 * 0.754_877_7).fract());
            let (vx, vy) = ((k as f32 * 0.37).sin() * 0.1, -0.05 + (k as f32 * 0.73).cos() * 0.1);
            (cells[k % 7], packet([1.0, 2.0, 4.0][k % 3], far * angle.cos(), far * angle.sin(), vx, vy))
        };
        let mut u = Universe::holding(physics, (0..21).map(place));
        let mut seen = Vec::new();
        for _ in 0..30 {
            u.advance();
            seen.extend(u.cells.iter().filter(|c| !c.cached.is_empty()).map(|c| (c.cached.clone(), c.fields.clone())));
        }
        seen
    };
    let here = run(9, 9);
    assert!(here.iter().all(|(_, fields)| fields.iter().all(|f| f.kind != Kind::Boundary)), "it reached the edge");
    assert_eq!(here, run(13, 14));
}

/// What makes it a cellular automaton: what one cell holds reaches only so many cells in a phase, whatever
/// it holds. Each of the update's steps reads the adjacent cells, and three of them read at all.
#[test]
fn update_one_cell_reaches_three_cells_in_a_phase_at_most() {
    let physics = passing(Physics::new(15, 15));
    let mut u = Universe::new(physics, &crowd(&physics, 225));
    (0..10).for_each(|_| u.advance());
    let (from, mut farthest) = (physics.space.at(7, 7).unwrap(), 0.0f32);
    let mut other = u.clone();
    other.pour(&packet(5.0, physics.space.spot(from).x + 0.1, physics.space.spot(from).y, 0.3, 0.2));
    // Dropping it in is an answer from the cells around already: from there on it is their update alone.
    for phase in 1..=3 {
        u.advance();
        other.advance();
        for (i, (a, b)) in u.cells.iter().zip(&other.cells).enumerate() {
            if a != b {
                farthest = farthest.max(physics.space.spot(i).distance(physics.space.spot(from)));
            }
        }
        assert!(farthest > 0.0 && farthest <= 1.0 + 3.0 * phase as f32, "{farthest} after {phase}");
    }
}

#[test]
fn position_is_what_the_caching_cells_position_field_reads() {
    let physics = Physics::new(6, 6);
    let mut u = Universe::new(physics, &crowd(&physics, 40));
    for _ in 0..20 {
        u.advance();
        for (cell, placed) in u.cells.iter().zip(u.map().cells) {
            let field = placed.fields.iter().find(|f| f.kind == Kind::Position).unwrap();
            for (own, seen) in cell.cached.iter().zip(&placed.cached) {
                assert!(field.pair(seen.position).distance(own.position) < 1e-5);
            }
        }
    }
}

#[test]
fn feedback_goes_to_the_right_one_of_two_packets_alike() {
    // Two cells side by side, each caching a packet in the same state. Only one has a wall near.
    let physics = frictionless(Physics::new(4, 4));
    let (edge, inner) = (physics.space.at(1, 3).unwrap(), physics.space.at(1, 2).unwrap());
    let alike = packet(1.0, 0.3, 0.0, 0.3, 0.0);
    let u = Universe::holding(physics.with(|c| c.dense = f32::INFINITY), [(edge, alike), (inner, alike)]);
    let stops = |i: usize| u.cells[i].cached[0].stopped_by(&u.feedback_for(i, 0), &physics.constants).len();
    assert_eq!((stops(edge), stops(inner)), (1, 0));
}

#[test]
fn velocity_persists_with_nothing_in_the_way() {
    let start = packet(2.0, 1.0, 2.0, 0.1, 0.02);
    let end = alone(frictionless(Physics::new(12, 6)), start, 50)[49];
    assert!(end.position.distance(Pos::new(6.0, 3.0)) < 1e-3, "{end:?}");
    assert!(end.velocity().distance(start.velocity()) < 1e-6);
}

#[test]
fn boundary_deflects_and_friction_burns() {
    let physics = frictionless(Physics::new(4, 4)).with(|c| c.friction = 0.16);
    let path = alone(physics, packet(1.0, 1.0, 1.0, -0.2, 0.0), 30);
    let after = path.last().unwrap();
    assert!((after.velocity().x - 0.12).abs() < 1e-5 && after.energy > 0.0, "{after:?}");
    assert!(path.iter().all(|p| p.position.x >= -1e-4));
}

#[test]
fn fall_a_lone_packet_lands_bounces_lower_and_stays_on_the_floor() {
    let path = alone(Physics::of(Space::column(7)), packet(2.0, 0.0, 0.0, 0.0, 0.0), 480);
    // Its own density adds to the floor's, so it stops that much short of it.
    let floor = path.iter().map(|p| p.position.y).fold(0.0, f32::max);
    assert!(floor > 6.4 && floor < 6.5, "{floor}");
    let landed = path.iter().position(|p| p.position.y > floor - 1e-3).expect("it lands");
    let top = path[landed..].iter().map(|p| p.position.y).fold(floor, f32::min);
    assert!(top > 2.0 && top < 6.0, "bounces to {top}");
    assert!(path[420..].iter().all(|p| (p.position.y - floor).abs() < 0.03), "{:?}", path.last());
}

#[test]
fn momentum_has_an_origin_and_a_destination() {
    // On a small field, crowded enough to meet every kind of obstruction.
    for physics in [passing(Physics::new(4, 4)), straight(passing(Physics::new(4, 4)))] {
        every_packets_books_add_up(physics);
    }
}

fn every_packets_books_add_up(physics: Physics) {
    let mut u = Universe::new(
        physics,
        &crowd(&physics, 40).iter().enumerate().map(|(k, p)| Packet { colour: k as u32, ..*p }).collect::<Vec<_>>(),
    );
    let held = |u: &Universe| {
        let mut all: Vec<Packet> = u.packets().collect();
        all.sort_by_key(|p| p.colour);
        all
    };
    let (mut before, mut pushes) = (held(&u), 0);
    for _ in 0..200 {
        u.advance();
        let after = held(&u);
        for (b, a) in before.iter().zip(&after) {
            let o = a.outcome;
            let burned = o.turning + o.dropped;
            let sum = b.held() + o.entered + o.exchanged - o.moving - burned;
            assert!((a.held() - sum).abs() < 1e-6 * (1.0 + b.held()), "{b:?} to {a:?}");
            assert!((a.energy - b.energy - burned).abs() < 1e-5 && burned >= 0.0, "{b:?} to {a:?}");
            assert!(o.moving > -1e-9, "{b:?} to {a:?}");
            // Gravity gives by how far the packet went. Held up, it pushes too, and that never comes to more than one push.
            let held_up = o.entered - tug(b).dot(o.covered);
            let fell = 0.5 * o.arrived.dot(o.arrived) / a.mass;
            assert!(held_up > -1e-6 * (1.0 + b.held()), "{b:?} to {a:?}");
            assert!(held_up < 1e-6 * (1.0 + b.held()) || fell < 1.01 * one_push(b), "{b:?} to {a:?}");
            // Whichever way it turned, it got no farther than straight ahead.
            let farthest = b.velocity().length() + 0.5 * tug(b).length() / b.mass;
            assert!(o.covered.length() <= farthest + 1e-5, "{b:?} to {a:?}");
            assert!((a.position - b.position).distance(o.covered) < 1e-5);
            pushes += (o.pushed != Pos::default()) as usize;
        }
        before = after;
    }
    assert!(pushes > 100, "{pushes}");
}

#[test]
fn momentum_falling_gains_more_than_moving_costs() {
    let path = alone(Physics::of(Space::column(7)), packet(2.0, 0.0, 0.0, 0.0, 0.0), 480);
    let falling = path.iter().take_while(|p| p.outcome.pushed == Pos::default());
    assert!(falling.skip(2).all(|p| 0.0 < p.outcome.moving && p.outcome.moving < p.outcome.entered));
}

#[test]
fn momentum_and_position_are_one_statement() {
    let physics = Physics::of(Space::column(7));
    let path = alone(physics, packet(2.0, 0.0, 0.0, 0.0, 0.0), 480);
    let weight = 2.0 * physics.constants.gravity;
    let (mut moved, mut burned, mut held_up) = (0.0, 0.0, 0.0);
    for p in &path {
        moved += p.outcome.moving;
        burned += p.outcome.turning + p.outcome.dropped;
        // Where its way is refused, gravity pushes without covering anything.
        held_up += p.outcome.entered - weight * p.outcome.covered.y;
        let fallen = (p.held() + moved + burned - held_up) / weight;
        assert!((fallen - p.position.y).abs() < 1e-3, "{fallen} for {p:?}");
    }
}

#[test]
fn momentum_turning_around_pays_for_the_whole_swing() {
    // It arrives with 0.2 and is pushed to 0.2 the other way: a change of 0.4.
    let physics = frictionless(Physics::new(4, 4)).with(|c| c.friction = 0.16);
    let path = alone(physics, packet(1.0, 1.0, 1.0, -0.2, 0.0), 30);
    let bounce = path.iter().find(|p| p.outcome.pushed != Pos::default()).unwrap();
    assert!((bounce.outcome.pushed.x - 0.4).abs() < 1e-5);
    assert!((bounce.outcome.turning - 0.16 * 0.5 * 0.4 * 0.4).abs() < 1e-6);
    assert!((bounce.momentum.x - 0.12).abs() < 1e-5, "{bounce:?}");
}

/// Rest is when the forces on a packet result in no travel (Ethan). Gravity is a constant force: every phase it turns the
/// packet down, what holds it up turns it back up, and that is a change in velocity and nothing else.
#[test]
fn momentum_rest_is_no_travel() {
    let path = alone(straight(Physics::of(Space::column(7))), packet(2.0, 0.0, 0.0, 0.0, 0.0), 1500);
    for p in &path[600..] {
        assert_eq!(p.outcome.covered, Pos::default(), "{p:?}");
        assert!(p.intention.y > p.position.y, "it means to go down all the same: {p:?}");
        assert!(p.outcome.arrived.y > 0.0 && p.momentum.y < 0.0, "turned down, and back up: {p:?}");
        assert!((p.outcome.bears.y / tug(p).y - 1.0).abs() < 1e-3, "what holds it up bears its weight: {p:?}");
    }
}

/// With chance in where it goes, the way it picks at rest is a hair off to a side now and then, never up or down.
#[test]
fn momentum_rest_with_chance_goes_neither_up_nor_down() {
    let path = alone(Physics::of(Space::column(7)), packet(2.0, 0.0, 0.0, 0.0, 0.0), 1500);
    let most = path[600..].iter().map(|p| p.outcome.covered.x.abs()).fold(0.0, f32::max);
    assert!(path[600..].iter().all(|p| p.outcome.covered.y == 0.0) && most < 3e-4, "{most}");
}

/// Rest is the same for a packet held up by others' fields as for one on the floor: it stays in place, with a few pushes
/// of gravity's at most, its own and those of the ones on top of it. Two of them may share a spot: nothing keeps packets
/// of one cell apart here.
#[test]
fn momentum_rest_comes_to_every_packet_of_a_pool() {
    for masses in [[5.0; 5], [4.0, 1.0, 5.0, 2.0, 3.0]] {
        let (mut phase, mut from) = (0, Vec::new());
        pool(Some(3.0), masses, 1200, |u| {
            phase += 1;
            if phase == 1140 {
                from = u.packets().map(|p| p.position).collect();
            }
            for p in u.packets().filter(|_| phase > 1140) {
                let moved = from.iter().map(|q| q.distance(p.position)).fold(f32::MAX, f32::min);
                assert!(moved < 0.01, "still moving in phase {phase}: {p:?}");
                assert!(p.momentum.length() < 2.0 * tug(&p).length(), "{p:?}");
            }
        });
    }
}

#[test]
fn momentum_rest_still_means_to_go_down_and_falls_without_the_boundary() {
    // With contentment's dead zone and without it.
    for contentment in [0.0, 0.0005] {
        let column = |rows| Physics::of(Space::column(rows)).with(|c| c.contentment = contentment);
        let rested = alone(column(3), packet(2.0, 0.0, 0.0, 0.0, 0.0), 480);
        assert!(rested[400..].iter().all(|p| p.intention.y > p.position.y), "it means to go down");
        // The same packet, just as it rests, where the column goes on below it.
        let resting = *rested.last().unwrap();
        let fall = alone(column(7), Packet { phase: 0, ..resting }, 30);
        assert!(fall[0].position.y > resting.position.y, "at once: {:?}", fall[0]);
        assert!(fall.windows(2).all(|w| w[1].position.y > w[0].position.y), "and all the way");
        assert!(fall[29].position.y - resting.position.y > 1.0, "{:?}", fall[29]);
    }
}

#[test]
fn momentum_rest_without_friction_gains_nothing() {
    let physics = frictionless(Physics::of(Space::column(3))).with(|c| c.gravity = 0.0033);
    let path = alone(physics, packet(2.0, 0.0, 2.4425, 0.0, 0.001), 3000);
    // Nothing burns here, and still what it has never builds up to more than what it came with and one push.
    let most = path.iter().map(|p| p.held() / one_push(p)).fold(0.0, f32::max);
    assert!(most < 1.1 && path.iter().all(|p| p.position.y > 2.43), "{most} pushes, {:?}", path.last());
}

#[test]
fn boundary_a_slant_turns_a_fall_into_movement_along_it() {
    let physics = Physics::new(9, 7).with(|c| c.contentment = 0.0);
    let mut u = Universe::new(physics, &[packet(2.0, 1.0, 0.0, 0.0, 0.0)]);
    let (point, out) = (Pos::new(0.0, 0.7), Pos::new(-0.5, 0.75f32.sqrt()));
    u.lay(point, out);
    let weight = 2.0 * physics.constants.gravity;
    let (mut spent, mut held_up) = (0.0, 0.0);
    for _ in 0..480 {
        u.advance();
        let p = u.packets().next().unwrap();
        let o = p.outcome;
        spent += o.moving + o.turning + o.dropped;
        held_up += o.entered - weight * o.covered.y;
        assert!((p.position - point).dot(out) < 1e-3, "never through it: {p:?}");
        assert!(((p.held() + spent - held_up) / weight - p.position.y).abs() < 2e-3, "energy and height agree: {p:?}");
    }
    assert!(u.packets().next().unwrap().position.x > 6.0, "it went downhill");
}

#[test]
fn boundary_a_packet_at_rest_on_a_slant_slides_from_the_start() {
    let physics = straight(Physics::new(9, 7));
    let (point, slant) = (Pos::new(1.0, 1.0), 20f32.to_radians());
    let mut u = Universe::new(physics, &[packet(2.0, 1.0, 0.99999, 0.0, 0.0)]);
    u.lay(point, Pos::new(-slant.sin(), slant.cos()));
    let mut x = 1.0;
    for n in 0..120 {
        u.advance();
        let p = u.packets().next().unwrap();
        assert!(p.position.x > x || n < 2, "it never waits: {p:?}");
        x = p.position.x;
    }
    assert!(x > 1.5, "{x}");
}

/// A packet of `mass` heading for a cell with packets of `into` at rest, over `phases`.
fn hit(physics: Physics, mass: f32, into: &[f32], phases: usize) -> Vec<Vec<Packet>> {
    let c = physics.space.spot(physics.space.at(2, 4).unwrap());
    let spread = [(0.0, 0.0), (0.2, 0.1), (-0.1, 0.2), (-0.1, -0.2)];
    let place = |(m, o): (&f32, &(f32, f32))| packet(*m, c.x + o.0, c.y + o.1, 0.0, 0.0);
    let mut packets: Vec<Packet> = into.iter().zip(&spread).map(place).collect();
    packets.push(packet(mass, 1.0, c.y, 0.05, 0.0));
    let packets: Vec<Packet> = packets.iter().enumerate().map(|(k, p)| Packet { colour: k as u32, ..*p }).collect();
    let mut u = Universe::new(physics, &packets);
    let step = |_| {
        u.advance();
        let mut all: Vec<Packet> = u.packets().collect();
        all.sort_by_key(|p| p.colour);
        all
    };
    (0..phases).map(step).collect()
}

#[test]
fn transfer_what_a_packet_leaves_with_a_field_reaches_its_packets_a_phase_later() {
    for (mass, into) in [(1.0, vec![4.0]), (2.0, vec![4.0]), (1.0, vec![2.0, 2.0, 1.0]), (1.0, vec![4.0; 4])] {
        let physics = room_for(into.iter().sum(), passing(frictionless(Physics::new(9, 5))));
        let path = hit(physics, mass, &into, 60);
        let total = |all: &[Packet]| all.iter().fold(Pos::default(), |a, p| a + p.momentum);
        let held = |all: &[Packet]| all.iter().map(|p| p.held()).sum::<f32>();
        let n = path.iter().position(|all| all.last().unwrap().outcome.pushed != Pos::default()).expect("it bounces");
        assert!(path[n][0].momentum == Pos::default() && path[n + 1][0].momentum.x > 0.0, "a phase later");
        // All of its motion is still there, and so is its energy.
        assert!((total(&path[n + 1]).x - mass * 0.05).abs() < 1e-6 && total(&path[n + 1]).y.abs() < 1e-6);
        assert!((held(&path[n + 1]) / (0.5 * mass * 0.05 * 0.05) - 1.0).abs() < 1e-3);
    }
}

#[test]
fn conservation_a_crowd_passing_energy_around_keeps_all_of_it() {
    // Long and crowded: many packets bounce off one field in the same phase, all the time.
    for friction in [0.0, 0.16] {
        let physics = passing(frictionless(Physics::new(6, 6))).with(|c| c.friction = friction);
        let mut u = Universe::new(physics, &crowd(&physics, 40));
        // What a cell has passed on and its packet has yet to take up is still on its way.
        let owed = |u: &Universe| u.cells.iter().flat_map(|c| &c.feedback).map(|f| f.passed.energy).sum::<f32>();
        let total = |u: &Universe| u.packets().map(|p| p.held() + p.energy).sum::<f32>() + owed(u);
        let (start, mut passed) = (total(&u), 0.0);
        for _ in 0..1500 {
            u.advance();
            passed += owed(&u);
            assert!((total(&u) / start - 1.0).abs() < 2e-3, "{} from {start}", total(&u));
        }
        assert!(passed > start * 0.2, "{passed} of {start}");
    }
}

/// How fast each of `n` packets goes after bouncing off one resting packet, from either side in the same
/// phase, and the energy left with it.
fn together(n: usize) -> (Vec<f32>, f32) {
    let physics = passing(frictionless(Physics::new(9, 5))).with(|c| c.dense = 1.0);
    let c = physics.space.spot(physics.space.at(2, 4).unwrap());
    // Dense enough to turn them back before they are in its cell, and part of its field themselves.
    let mut packets = vec![packet(5.0, c.x, c.y, 0.0, 0.0)];
    let from = |side: f32| Packet { colour: 1, ..packet(1.0, c.x - 2.0 * side, c.y, 0.05 * side, 0.0) };
    packets.extend([1.0, -1.0][..n].iter().map(|side| from(*side)));
    let mut u = Universe::new(physics, &packets);
    for _ in 0..200 {
        u.advance();
        let owed: f32 = u.cells.iter().flat_map(|c| &c.feedback).map(|f| f.passed.energy).sum();
        if owed > 0.0 {
            let speeds = u.packets().filter(|p| p.colour == 1).map(|p| p.velocity().length()).collect();
            return (speeds, owed);
        }
    }
    panic!("nothing bounced");
}

#[test]
fn transfer_a_bounce_is_the_same_however_many_there_are() {
    let (one, alone) = together(1);
    let (two, both) = together(2);
    assert_eq!(two.len(), 2);
    assert!(two.iter().all(|v| (v - one[0]).abs() < 1e-3), "{one:?} {two:?}");
    assert!((both / alone - 2.0).abs() < 0.05, "{alone} {both}");
}

/// A packet of `mass` thrown at a cell holding four packets of `into`.
fn thrown(mass: f32, into: f32) -> f32 {
    let physics = frictionless(Physics::new(7, 5));
    let c = physics.space.spot(physics.space.at(2, 4).unwrap());
    let around = [(0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2)];
    let mut packets: Vec<Packet> = around.iter().map(|o| packet(into, c.x + o.0, c.y + o.1, 0.0, 0.0)).collect();
    packets.push(Packet { colour: 1, ..packet(mass, 1.0, c.y, 0.05, 0.0) });
    let mut u = Universe::new(physics, &packets);
    for _ in 0..100 {
        u.advance();
    }
    u.packets().find(|p| p.colour == 1).unwrap().velocity().x
}

#[test]
fn density_is_too_dense_for_every_mass_alike() {
    for mass in [1.0, 5.0] {
        assert!(thrown(mass, 4.0) < 0.0, "{mass} should turn back from a dense field");
    }
    assert!(thrown(1.0, 0.1) > 0.0, "a thin one should let it through");
}

/// 25 packets let go in rows, as in the zoo's pool.
fn pool(dense: Option<f32>, masses: [f32; 5], phases: usize, mut each: impl FnMut(&Universe)) {
    let start = |k: usize| {
        let (row, column) = (k / 5, k % 5);
        let x = 0.55 + column as f32 + 0.13 * (row % 2) as f32;
        packet(masses[(k * 3) % 5], x, -0.2 + 0.5 * row as f32, 0.0, 0.0)
    };
    let mut u = Universe::new(
        passing(Physics::new(6, 6)).with(|c| {
            c.one_to_a_spot = dense.is_none();
            c.dense = dense.unwrap_or(c.dense);
        }),
        &(0..25).map(start).collect::<Vec<_>>(),
    );
    for _ in 0..phases {
        u.advance();
        each(&u);
    }
}

/// Two packets alike in every way, in one spot: the cell still tells them apart, and chance does the rest.
#[test]
fn cone_ten_packets_alike_in_one_spot_come_apart() {
    let start = vec![packet(1.0, 4.5, 0.3, 0.0, 0.05); 10];
    let mut u = Universe::new(easing(passing(Physics::new(9, 9))), &start);
    for _ in 0..200 {
        u.advance();
    }
    assert_eq!(u.packets().count(), 10);
    assert!(overlaps(u.packets(), 0.05).is_empty(), "{:?}", overlaps(u.packets(), 0.05));
}

/// Gravity is laid over the cone: it is likeliest right where gravity would push the packet.
#[test]
fn cone_with_gravity_laid_over_it_is_likeliest_where_gravity_would_push() {
    let constants = Physics::new(4, 4).constants;
    let (p, pull) = (packet(2.0, 1.0, 1.0, 0.2, 0.05), Pos::new(0.0, 0.1));
    assert!(p.cone().distance(Pos::new(1.2, 1.05)) < 1e-6);
    let likeliest = p.cone_with(pull);
    assert!(likeliest.distance(p.position + p.velocity() + pull * (0.5 / p.mass)) < 1e-6);
    assert!((p.chance_of(likeliest, pull, &constants) - 1.0).abs() < 1e-3);
    for k in 1..100 {
        let q = p.position + (likeliest - p.position) * 0.5 + Pos::new((k as f32).cos(), (k as f32).sin()) * 0.05;
        assert!(p.chance_of(q, pull, &constants) <= 1.0, "{q:?}");
    }
}

/// Any movement that could happen with less energy could also happen with more (Ethan).
#[test]
fn cone_with_more_energy_holds_every_place_it_holds_with_less() {
    let constants = Physics::new(4, 4).constants;
    for (slow, fast) in [(0.01, 0.02), (0.02, 0.1), (0.1, 0.5)] {
        let [slow, fast] = [slow, fast].map(|v| packet(1.0, 1.0, 1.0, v, 0.0));
        let mut held = 0;
        for k in 0..400 {
            let (r, a) = (slow.velocity().x * (k as f32 / 400.0).sqrt(), 2.4 * k as f32);
            let q = slow.position + Pos::new(a.cos(), a.sin()) * r;
            let (with_less, with_more) = [slow, fast].map(|p| p.chance_of(q, Pos::default(), &constants)).into();
            held += (with_less > 0.0) as usize;
            assert!(with_more >= with_less - 1e-6, "{q:?}: {with_less} to {with_more}");
        }
        assert!(held > 50, "{held}");
    }
}

/// Costs like a play field's, with packets that sense the density.
fn easing(physics: Physics) -> Physics {
    passing(physics).with(|c| {
        (c.dense, c.drag, c.friction, c.mass_effect) = (1.0, 0.0002, 0.006, 2.0);
        c.easing = 1.0;
    })
}

/// Many packets of one mass, dropped into about one cell.
fn pile_up(physics: Physics, mass: f32, n: usize) -> Universe {
    let c = physics.space.spot(physics.space.at(4, 4).unwrap());
    let place = |k: usize| (0.4 * ((k as f32 + 0.5) / n as f32).sqrt(), 2.4 * k as f32);
    let packets: Vec<Packet> = (0..n)
        .map(|k| (place(k), k))
        .map(|((r, a), _)| packet(mass, c.x + r * a.cos(), c.y + r * a.sin(), 0.0, 0.0))
        .collect();
    Universe::new(physics, &packets)
}

fn senses(u: &Universe, i: usize, n: usize) -> Option<v4::Senses> {
    u.feedback_for(i, n).iter().filter_map(|f| f.mask.as_ref()).find_map(|m| m.senses.clone())
}

/// Where it is too dense, a cell turns a stray's heading toward less dense. It never turns past straight down the slope,
/// the more the steeper that is, and adds nothing: friction is all that changes how much momentum there is.
#[test]
fn propose_a_stray_is_turned_down_the_slope_and_goes_as_fast() {
    let angle = |a: Pos, b: Pos| (a.x * b.y - a.y * b.x).atan2(a.dot(b));
    for easing_by in [0.1, 4.0] {
        let physics = easing(Physics::new(9, 9)).with(|c| (c.easing, c.friction, c.gravity) = (easing_by, 0.0, 0.0));
        let mut u = pile_up(physics, 3.0, 16);
        for p in u.cells.iter_mut().flat_map(|c| &mut c.cached) {
            p.momentum = Pos::new((p.position.x * 40.0).sin(), (p.position.y * 40.0).cos()) * 0.1;
        }
        u.advance();
        let (mut turned, mut all_the_way) = (0, 0);
        for i in 0..u.cells.len() {
            for (n, p) in u.cells[i].cached.iter().enumerate() {
                let feedback = u.feedback_for(i, n);
                let now = p.turned(&feedback, &physics.constants);
                let Some(senses) = senses(&u, i, n) else {
                    assert_eq!(now.momentum, p.momentum, "only where it is too dense: {p:?}");
                    continue;
                };
                assert!((now.momentum.length() / p.momentum.length() - 1.0).abs() < 1e-3, "{p:?} to {now:?}");
                let slope = p.laid(&feedback, &physics.constants).slope();
                let (due, by) = (angle(p.momentum, slope * -1.0).abs(), angle(p.momentum, now.momentum).abs());
                let most = (easing_by * senses.priority * slope.length()).min(due);
                assert!((by - most).abs() < 2e-3, "turned by {by}, {most} due: {p:?}");
                (turned, all_the_way) = (turned + 1, all_the_way + usize::from((by - due).abs() < 2e-3));
            }
        }
        assert!(turned > 8 && (all_the_way == turned) == (easing_by == 4.0), "{all_the_way} of {turned}");
    }
}

/// What turns a packet is the force of its too dense cell, and it adds no energy.
#[test]
fn conservation_a_turn_adds_no_energy() {
    let physics = easing(Physics::new(9, 9)).with(|c| (c.friction, c.gravity) = (0.0, 0.0));
    let pile = pile_up(physics, 3.0, 4);
    let packets = pile.packets().map(|p| Packet { momentum: Pos::new(0.03, 0.0), ..p });
    let u = Universe::new(physics, &packets.collect::<Vec<_>>());
    let i = physics.space.at(4, 4).unwrap();
    let turned = |n: usize| u.cells[i].cached[n].turned(&u.feedback_for(i, n), &physics.constants);
    assert!((0..4).any(|n| turned(n).momentum.distance(u.cells[i].cached[n].momentum) > 1e-3));
    for (n, p) in u.cells[i].cached.iter().enumerate() {
        assert!((turned(n).held() - p.held()).abs() < 1e-6);
    }
}

/// A cell has as many natives as its limit has room for, whatever they are made of, and the rest are strays. One with
/// room to spare has none. The tags grow for as long as a packet is a stray, up to a point, and fade after.
#[test]
fn propose_a_cell_keeps_what_it_has_room_for() {
    let physics = easing(Physics::new(9, 9)).with(|c| (c.dense, c.apart) = (3.0, 0.0));
    let told = |u: &Universe, i: usize, n: usize| senses(u, i, n).is_some_and(|s| s.stray);
    for (mass, n, keeps) in [(1.0, 9, 9), (1.0, 14, 9), (3.0, 3, 3), (3.0, 12, 3), (5.0, 1, 1), (5.0, 8, 1)] {
        let u = pile_up(physics, mass, n);
        let i = u.physics.space.at(4, 4).unwrap();
        assert_eq!(u.cells[i].cached.len(), n);
        assert_eq!((0..n).filter(|n| !told(&u, i, *n)).count(), keeps, "{n} of mass {mass}");
    }
    let mut u = pile_up(physics, 3.0, 12);
    for _ in 0..60 {
        let mut meant: Vec<u32> = (0..u.cells.len())
            .flat_map(|i| (0..u.cells[i].cached.len()).map(move |n| (i, n)))
            .map(|(i, n)| {
                if told(&u, i, n) {
                    (u.cells[i].cached[n].score + 1).min(MOST_STRAY)
                } else {
                    u.cells[i].cached[n].score.saturating_sub(1)
                }
            })
            .collect();
        u.advance();
        let mut after: Vec<u32> = u.packets().map(|p| p.score).collect();
        after.sort();
        meant.sort();
        assert_eq!(after, meant);
    }
}

/// The natives are those closest to the center of mass and slowest.
#[test]
fn propose_a_cell_picks_the_closest_and_slowest_as_natives() {
    let physics = easing(Physics::new(9, 9)).with(|c| (c.dense, c.transfer) = (2.0, false));
    let i = physics.space.at(4, 4).unwrap();
    let c = physics.space.spot(i);
    // Room for two of the four: around the center in pairs, one of each pair on the move or farther out.
    let picked = |far: f32, speed: f32| {
        let all = [(0.1, 0.0, 0.0), (-0.1, 0.0, 0.0), (0.0, far, speed), (0.0, -far, -speed)];
        let one = |(k, (x, y, v)): (usize, &(f32, f32, f32))| Packet {
            colour: k as u32,
            ..packet(3.0, c.x + x, c.y + y, 0.0, *v)
        };
        let u = Universe::new(physics, &all.iter().enumerate().map(one).collect::<Vec<_>>());
        let stays = |n: &usize| !senses(&u, i, *n).is_some_and(|s| s.stray);
        let mut natives: Vec<u32> = (0..4).filter(stays).map(|n| u.cells[i].cached[n].colour).collect();
        natives.sort();
        natives
    };
    assert_eq!(picked(0.3, 0.0), [0, 1], "the closest");
    assert_eq!(picked(0.1, 0.2), [0, 1], "of those as close, the slowest");
    assert_eq!(picked(0.05, 0.2), [0, 1], "a fast one close by is on its way out");
}

/// Natives closer than their set distance are nudged apart, and it goes by mass. A stray's place doesn't count.
#[test]
fn resolve_natives_spread_out_to_their_set_distance() {
    let nearest = |nudge: f32, mass: f32| {
        let physics = easing(Physics::new(5, 3)).with(|c| (c.dense, c.easing, c.nudge) = (3.0, 4.0, nudge));
        let c = physics.space.spot(physics.space.at(2, 2).unwrap());
        let count = (9.0 / mass) as usize;
        let place = |k: usize| {
            let (far, a) = (0.15 * ((k as f32 + 0.5) / count as f32).sqrt(), 2.4 * k as f32);
            packet(mass, c.x + far * a.cos(), c.y + far * a.sin(), 0.0, 0.0)
        };
        let mut u = Universe::new(physics, &(0..count).map(place).collect::<Vec<_>>());
        (0..900).for_each(|_| u.advance());
        let all: Vec<Packet> = u.packets().collect();
        let gap = |k: usize| {
            (0..count).filter(|n| *n != k).map(|n| all[n].position.distance(all[k].position)).fold(f32::MAX, f32::min)
        };
        (0..count).map(gap).sum::<f32>() / count as f32
    };
    let (light, heavy) = (nearest(0.3, 1.0), nearest(0.3, 3.0));
    assert!(light > 1.3 * nearest(0.0, 1.0) && heavy > light, "{light} {} {heavy}", nearest(0.0, 1.0));
}

/// A nudge turns a native, and gives it no momentum of its own.
#[test]
fn conservation_a_nudge_adds_no_momentum() {
    let physics = frictionless(easing(Physics::new(9, 9))).with(|c| (c.dense, c.gravity) = (3.0, 0.0));
    let still = [packet(1.0, 4.0, 3.5, 0.0, 0.0), packet(1.0, 4.1, 3.5, 0.0, 0.0)];
    let mut u = Universe::new(physics, &still);
    (0..60).for_each(|_| u.advance());
    assert!(u.packets().all(|p| p.held() == 0.0), "at rest with nothing to go on, they stay");
    let mut u = Universe::new(physics, &[still[0], packet(1.0, 4.1, 3.5, 0.02, 0.0)]);
    let held = |u: &Universe| u.packets().map(|p| p.held()).sum::<f32>();
    let before = held(&u);
    (0..60).for_each(|_| u.advance());
    assert!((held(&u) / before - 1.0).abs() < 1e-3, "{} from {before}", held(&u));
}

/// Of the strays around, the one that has been one for longest goes first.
#[test]
fn evaluate_the_longest_stray_goes_first() {
    let mut u = pile_up(easing(Physics::new(9, 9)).with(|c| c.dense = 3.0), 3.0, 12);
    for _ in 0..5 {
        u.advance();
    }
    let all: Vec<(u32, f32)> = (0..u.cells.len())
        .flat_map(|i| (0..u.cells[i].cached.len()).map(move |n| (i, n)))
        .filter_map(|(i, n)| senses(&u, i, n).filter(|s| s.stray).map(|s| (u.cells[i].cached[n].score, s.priority)))
        .collect();
    let most = u.packets().map(|p| p.score).max().unwrap();
    assert!(all.iter().any(|a| a.0 == most) && all.iter().all(|a| (a.1 == 1.0) == (a.0 == most)), "{all:?}");
}

/// Of two packets in the very same spot, moving alike, exactly one is a stray, and they come apart.
#[test]
fn resolve_two_in_one_spot_come_apart() {
    for (vx, vy) in [(0.0, 0.0), (0.05, 0.0), (0.0, 0.05), (-0.03, -0.04)] {
        let physics = easing(Physics::new(9, 9)).with(|c| c.dense = 3.0);
        let p = packet(2.0, 4.1, 3.5, vx, vy);
        let mut u = Universe::new(physics, &[p, p]);
        u.advance();
        let both = (0..u.cells.len()).flat_map(|i| (0..u.cells[i].cached.len()).map(move |n| (i, n)));
        assert_eq!(both.filter(|(i, n)| senses(&u, *i, *n).is_some_and(|s| s.stray)).count(), 1);
        (0..40).for_each(|_| u.advance());
        let [a, b] = u.packets().collect::<Vec<_>>()[..] else { panic!("two") };
        assert!(a.position.distance(b.position) >= physics.constants.apart, "{vx} {vy}: {a:?} {b:?}");
    }
}

/// An overfull cell on the ground comes down to about what it has room for, whichever way its packets start.
#[test]
fn resolve_an_overfull_cell_on_the_ground_empties() {
    let physics = easing(Physics::new(9, 8)).with(|c| c.dense = 3.0);
    let i = physics.space.at(7, 4).unwrap();
    let c = physics.space.spot(i);
    let starts: [fn(Pos, f32) -> Pos; 4] =
        [|_, _| Pos::default(), |d, _| d * -0.15, |d, _| d * 0.15, |_, a| Pos::new((a * 1.7).cos(), a.sin()) * 0.05];
    for (k, start) in starts.iter().enumerate() {
        let place = |n: usize| {
            let (r, a) = (0.4 * ((n as f32 + 0.5) / 12.0).sqrt(), 2.4 * n as f32);
            let d = Pos::new(r * a.cos(), r * a.sin());
            let v = start(d, a);
            packet(3.0, c.x + d.x, c.y + d.y, v.x, v.y)
        };
        let mut u = Universe::new(physics, &(0..12).map(place).collect::<Vec<_>>());
        (0..320).for_each(|_| u.advance());
        let left: f32 = u.cells[i].cached.iter().map(|p| p.mass).sum();
        assert!(left <= 15.0, "start {k}: {left} left of 36");
    }
}

/// It spends what the packet has: every packet's books add up, and nothing is given.
#[test]
fn conservation_easing_out_adds_no_energy() {
    let mut u = pile_up(easing(Physics::new(9, 9)).with(|c| (c.gravity, c.drag) = (0.0, 0.0)), 3.0, 16);
    for c in &mut u.cells {
        for p in &mut c.cached {
            p.momentum = Pos::new((p.position.x * 40.0).sin(), (p.position.y * 40.0).cos()) * 0.1;
        }
    }
    let on_its_way = |u: &Universe| u.cells.iter().flat_map(|c| &c.feedback).map(|f| f.passed.energy).sum::<f32>();
    let total = |u: &Universe| u.packets().map(|p| p.held() + p.energy).sum::<f32>() + on_its_way(u);
    u.advance();
    let start = total(&u);
    for _ in 0..300 {
        u.advance();
        assert!((total(&u) / start - 1.0).abs() < 2e-3, "{} from {start}", total(&u));
    }
}

/// A crowd that settles ends up far less squeezed than by collisions alone. Without it everything lies still by then;
/// with it a few are still on their way out of cells with too much.
#[test]
fn resolve_a_crowd_settles_less_squeezed() {
    let settled = |on: f32| {
        let physics = easing(Physics::new(12, 16)).with(|c| (c.dense, c.easing) = (3.0, on));
        let mut u = Universe::new(physics, &crowd(&physics, 150));
        (0..2400).for_each(|_| u.advance());
        let map = u.map();
        let over = |p: &Packet| (map.local_density(p.position) / physics.constants.dense - 1.0).max(0.0);
        let moving = u.packets().filter(|p| p.outcome.covered.length() > 0.01).count();
        (u.packets().map(|p| over(&p)).sum::<f32>() / 150.0, moving)
    };
    let (without, with) = std::thread::scope(|s| {
        let without = s.spawn(|| settled(0.0));
        let with = settled(1.0);
        (without.join().expect("it ran"), with)
    });
    assert!(with.0 < 0.5 * without.0 && without.1 < 5 && with.1 < 30, "{with:?} for {without:?}");
}

/// Somewhere dense is as likely as anywhere, up to where it is too dense and the mask ends.
#[test]
fn density_leaves_the_odds_alone_up_to_where_it_is_too_dense() {
    let physics = room_for(4.0, Physics::new(7, 5));
    let c = physics.space.spot(physics.space.at(2, 4).unwrap());
    let u = Universe::new(physics, &[packet(4.0, c.x, c.y, 0.0, 0.0), packet(1.0, c.x - 0.9, c.y, 0.3, 0.0)]);
    let i = physics.space.region(Pos::new(c.x - 0.9, c.y));
    let (p, feedback) = (u.cells[i].cached[0], u.feedback_for(i, 0));
    let laid = p.laid(&feedback, &physics.constants);
    let odds: Vec<f32> = (0..90)
        .map(|k| p.position + Pos::new(0.01 * k as f32, 0.0))
        .map(|q| if laid.end(q).is_none() { laid.odds(q) } else { 0.0 })
        .collect();
    let end = odds.iter().position(|o| *o == 0.0).expect("it gets too dense");
    assert!(end > 5 && odds[..end].iter().all(|o| *o == 1.0) && odds[end..].iter().all(|o| *o == 0.0), "{odds:?}");
}

/// With nothing in the way a packet goes very nearly straight, and no way it picks leaves the hexagons.
#[test]
fn cone_wanders_little_with_nothing_in_the_way() {
    let physics = passing(Physics::new(12, 6)).with(|c| (c.gravity, c.drag) = (0.0, 0.0));
    let start = packet(2.0, 1.0, 2.0, 0.1, 0.0);
    let end = alone(physics, start, 80)[79];
    assert!(end.position.distance(Pos::new(9.0, 2.0)) < 0.3, "{end:?}");
    for k in 0..100 {
        let turn = k as f32 * 2.4;
        for p in alone(physics, packet(1.0, 3.0, 2.0, 0.5 * turn.cos(), 0.5 * turn.sin()), 60) {
            assert!(physics.space.holds(physics.space.region(p.position), p.position), "{p:?}");
        }
    }
}

/// Looking only around each packet misses none that comparing them all would find.
#[test]
fn overlap_finds_every_pair() {
    let mut found = 0;
    // At a density this high, some do.
    pool(Some(2.0), [4.0, 1.0, 5.0, 2.0, 3.0], 480, |u| {
        let all: Vec<Packet> = u.packets().collect();
        let near =
            |(k, p): (usize, &Packet)| all[k + 1..].iter().filter(|q| p.position.distance(q.position) < 0.3).count();
        let pairs: usize = all.iter().enumerate().map(near).sum();
        assert_eq!(overlaps(all.iter().copied(), 0.3).len(), pairs);
        found += pairs;
    });
    assert!(found > 0);
}

/// A row at rest on a floor and one packet coming in, with no costs: each one's velocity along it.
fn cradle(mass: f32, others: f32, turn: f32) -> Vec<f32> {
    let physics = room_for(mass.max(others), frictionless(passing(Physics::new(18, 3)))).with(|c| c.turn = turn);
    let floor = physics.space.spot(18).y;
    let mut row = vec![packet(mass, 5.5, floor, 0.1, 0.0)];
    row.extend((0..4).map(|k| packet(others, 7.5 + k as f32, floor, 0.0, 0.0)));
    let mut u =
        Universe::new(physics, &row.iter().zip(0..).map(|(p, k)| Packet { colour: k, ..*p }).collect::<Vec<_>>());
    u.lay(Pos::new(0.0, floor), Pos::new(0.0, 1.0));
    (0..75).for_each(|_| u.advance());
    let mut after: Vec<Packet> = u.packets().collect();
    after.sort_by_key(|p| p.colour);
    after.iter().map(|p| p.velocity().x).collect()
}

/// What equal and opposite pushes predict: the first of the row is hit, and hands all of it down the
/// row to the last.
#[test]
fn transfer_the_cradle_plays_out_as_masses_predict() {
    // Straight ahead, and with cones, where which way they go is chance: it plays out the same.
    let all = [(5.0, 5.0), (3.0, 3.0), (1.0, 5.0), (2.0, 5.0)];
    for (mass, others, turn) in all.into_iter().flat_map(|(m, o)| [(m, o, 0.0), (m, o, 0.07)]) {
        let v = cradle(mass, others, turn);
        let (back, on) = (0.1 * (mass - others) / (mass + others), 0.2 * mass / (mass + others));
        assert!((v[0] - back).abs() < 0.008 && (v[4] - on).abs() < 0.008, "{mass} into {others}s: {v:?}");
        assert!(v[1..4].iter().all(|v| v.abs() < 0.008), "the middle ones stay: {v:?}");
    }
}

/// A universe with a ring of walls around a full middle, and packets flying fast inside it and outside.
fn walled(physics: Physics, speed: f32) -> (Universe, Vec<bool>) {
    let space = physics.space;
    let ring: Vec<usize> = (0..space.len())
        .filter(|&i| {
            let (r, c) = space.place(i);
            (3..=7).contains(&r) && (3..=8).contains(&c) && (r == 3 || r == 7 || c == 3 || c == 8)
        })
        .collect();
    let mut u = Universe::new(physics, &[]);
    u.set_walls(ring.iter().map(|&i| (i, true)));
    let mut inside = Vec::new();
    for i in (0..space.len()).filter(|i| !ring.contains(i)) {
        let (r, c) = space.place(i);
        inside.push((4..=6).contains(&r) && (4..=7).contains(&c));
        let way = Pos::new((i as f32 * 2.4).cos(), (i as f32 * 2.4).sin()) * speed;
        let at = space.spot(i);
        u.pour(&Packet { colour: inside.len() as u32 - 1, ..packet(1.0 + (i % 5) as f32, at.x, at.y, way.x, way.y) });
    }
    (u, inside)
}

#[test]
fn walls_let_nothing_through_however_fast() {
    for speed in [0.1, 0.5] {
        for transfer in [false, true] {
            let physics = Physics::new(12, 11).with(|c| (c.transfer, c.friction, c.drag) = (transfer, 0.0, 0.0));
            let (mut u, inside) = walled(physics, speed);
            for _ in 0..200 {
                u.advance();
                let mut n = 0;
                for (i, cell) in u.cells.iter().enumerate() {
                    assert!(cell.cached.is_empty() || !u.is_wall(i));
                    for p in &cell.cached {
                        let (r, c) = physics.space.place(i);
                        let within = (4..=6).contains(&r) && (4..=7).contains(&c);
                        assert_eq!(within, inside[p.colour as usize], "{p:?} at {r}, {c}");
                        let at = p.shifted(physics.space.spot(i)).position;
                        assert!(physics.space.holds(i, at), "{p:?} at {r}, {c}");
                        n += 1;
                    }
                }
                assert_eq!(n, inside.len());
            }
        }
    }
}

#[test]
fn walls_are_the_edge_of_a_play_field_that_ends_there() {
    // The lowest row walled off is a play field one row shorter.
    let short = Physics::new(5, 5).with(|c| c.transfer = true);
    let start = crowd(&short, 12);
    let mut u = Universe::new(Physics { space: Space::new(5, 6), ..short }, &start);
    u.set_walls((25..30).map(|i| (i, true)));
    let mut same = Universe::new(short, &start);
    for _ in 0..150 {
        u.advance();
        same.advance();
        assert_eq!(u.packets().collect::<Vec<_>>(), same.packets().collect::<Vec<_>>());
    }
}

#[test]
fn walls_come_away_again() {
    let physics = Physics::new(5, 5);
    let mut u = Universe::new(physics, &[packet(1.0, 2.0, 1.0, 0.0, 0.0)]);
    let before = u.clone();
    let home = physics.space.region(Pos::new(2.0, 1.0));
    u.set_walls([(home, true), (12, true), (13, true)]);
    assert!(u.is_wall(12) && !u.is_wall(home), "a cell that caches a packet stays");
    u.set_walls([(12, false), (13, false)]);
    let same = |a: &Universe, b: &Universe| a.map().packets().copied().eq(b.map().packets().copied());
    let mut after = before;
    for _ in 0..200 {
        u.advance();
        after.advance();
        assert!(same(&u, &after));
    }
}

#[test]
fn update_with_gravity_changed_is_the_same_as_having_started_with_it() {
    let (none, some) = (Physics::new(4, 5).with(|c| c.gravity = 0.0), Physics::new(4, 5));
    let start = crowd(&some, 8);
    let mut u = Universe::new(none, &start);
    u.tune(some.constants);
    let mut same = Universe::new(some, &start);
    (0..50).for_each(|_| (u.advance(), same.advance()).0);
    assert_eq!(u.packets().collect::<Vec<_>>(), same.packets().collect::<Vec<_>>());
    u.empty(0..some.space.len());
    u.advance();
    assert_eq!(u.packets().count(), 0);
}

/// The share of its momentum that is left after a packet of this mass comes down on a boundary.
fn left_by_a_bounce(mass: f32, effect: f32) -> f32 {
    let physics = straight(Physics::new(4, 4))
        .with(|c| (c.gravity, c.drag, c.friction, c.mass_effect) = (0.0, 0.0, 0.01, effect));
    let seen = alone(physics, packet(mass, 1.5, 1.5, 0.0, 0.1), 40);
    seen.last().unwrap().held() / seen[0].held()
}

#[test]
fn momentum_heavy_packets_can_lose_a_larger_share_to_turning() {
    let gap = |effect| left_by_a_bounce(1.0, effect) - left_by_a_bounce(5.0, effect);
    assert!(gap(0.0).abs() < 1e-3, "every mass loses the same share");
    assert!(gap(1.0) > 0.05 && gap(2.0) > gap(1.0), "{} {}", gap(1.0), gap(2.0));
}

/// A packet dropped into a running universe is there as if it had always been, and one at a time they
/// all come through.
#[test]
fn pour_adds_packets_and_loses_none() {
    let mut u = Universe::new(passing(Physics::new(9, 9)), &[]);
    for k in 0..200 {
        if k % 20 == 0 {
            u.pour(&packet(1.0 + (k / 20 % 5) as f32, 4.7, -0.2, 0.0, 0.0));
            let all: f32 = u.map().cells.iter().map(|c| c.density().value).sum();
            assert!((all - u.packets().map(|p| p.mass).sum::<f32>()).abs() < 1e-4, "{all}");
        }
        u.advance();
    }
    assert_eq!(u.packets().count(), 10);
}

#[test]
fn a_cell_publishes_the_colour_with_the_most_mass_in_it() {
    let physics = passing(Physics::of(Space::new(6, 6)));
    let crowd = crowd(&physics, 60).into_iter().enumerate();
    let crowd: Vec<Packet> = crowd.map(|(k, p)| Packet { colour: 1 + k as u32 % 3, ..p }).collect();
    let mut u = Universe::new(physics, &crowd);
    for phase in 0..40 {
        for c in &u.cells {
            let mass = |colour: u32| c.cached.iter().filter(|p| p.colour == colour).map(|p| p.mass).sum::<f32>();
            assert_eq!(c.colour.is_none(), c.cached.is_empty(), "phase {phase}");
            let own = c.colour.map_or(0.0, mass);
            assert!((1..=3).all(|colour| mass(colour) <= own), "phase {phase}");
        }
        u.advance();
    }
}

/// A play field with four straight sides, a tilted slab and a five-sided solid on it, and packets flying about.
fn with_solids(physics: Physics, speed: f32) -> Universe {
    let mut u = Universe::new(physics, &[]);
    let (wide, high) = (physics.space.columns as f32 - 0.5, (physics.space.rows - 1) as f32 * ROW);
    let five: Vec<Pos> = (0..5)
        .map(|k| Pos::new(8.0, 6.0) + Pos::new((k as f32 * 1.2566).cos(), (k as f32 * 1.2566).sin()) * 1.3)
        .collect();
    u.set_solids(vec![
        Solid::past(Pos::new(0.0, 0.0), Pos::new(-1.0, 0.0)),
        Solid::past(Pos::new(wide, 0.0), Pos::new(1.0, 0.0)),
        Solid::past(Pos::new(0.0, -0.28), Pos::new(0.0, -1.0)),
        Solid::past(Pos::new(0.0, high + 0.28), Pos::new(0.0, 1.0)),
        Solid::slab(Pos::new(2.0, 2.0), Pos::new(6.5, 4.6), 0.4),
        Solid::with_corners(&five),
    ]);
    for (i, p) in crowd(&physics, 70).into_iter().enumerate() {
        let way = Pos::new((i as f32 * 2.4).cos(), (i as f32 * 2.4).sin()) * speed;
        if u.solids().iter().all(|s| s.depth(p.position) < -0.01) {
            u.pour(&packet(p.mass, p.position.x, p.position.y, way.x, way.y));
        }
    }
    u
}

#[test]
fn solids_let_nothing_in_however_fast_and_at_any_angle() {
    for speed in [0.1, 0.57] {
        for (transfer, gravity) in [(false, 0.0), (true, 0.0033)] {
            let physics = Physics::new(12, 11)
                .with(|c| (c.transfer, c.friction, c.drag, c.gravity, c.dense) = (transfer, 0.0, 0.0, gravity, 1.0));
            let mut u = with_solids(physics, speed);
            let n = u.packets().count();
            assert!(n > 40, "{n}");
            for phase in 0..600 {
                u.advance();
                assert_eq!(u.packets().count(), n);
                for p in u.packets() {
                    let deepest = u.solids().iter().map(|s| s.depth(p.position)).fold(f32::MIN, f32::max);
                    assert!(deepest < 1e-3, "{deepest} into one in phase {phase}: {p:?}");
                }
            }
        }
    }
}

#[test]
fn solids_a_packet_meets_the_side_it_comes_to_and_passes_the_corner() {
    let physics = frictionless(Physics::new(9, 8));
    let slab = Solid::with_corners(&[Pos::new(3.0, 3.0), Pos::new(5.0, 3.0), Pos::new(5.0, 4.0), Pos::new(3.0, 4.0)]);
    // Onto its left side, onto its top, and just past its upper right corner.
    let cases = [
        ((2.0, 3.5), (0.2, 0.0), (-0.2, 0.0)),
        ((4.0, 2.0), (0.05, 0.2), (0.05, -0.2)),
        ((4.6, 2.0), (0.2, 0.4), (0.2, 0.4)),
    ];
    for ((x, y), (vx, vy), (wx, wy)) in cases {
        let mut u = Universe::new(physics, &[packet(1.0, x, y, vx, vy)]);
        u.set_solids(vec![slab.clone()]);
        (0..8).for_each(|_| u.advance());
        let p = u.packets().next().unwrap();
        assert!(p.velocity().distance(Pos::new(wx, wy)) < 1e-4, "from {x}, {y}: {p:?}");
    }
}

#[test]
fn update_any_order_gives_the_same_universe_with_solids() {
    let physics = passing(Physics::new(12, 11));
    let mut swept = with_solids(physics, 0.3);
    let mut shuffled = swept.clone();
    (0..20).for_each(|_| swept.advance());
    let mut seed = 7u64;
    while shuffled.cells.iter().any(|c| c.phase < 20) {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let i = (seed >> 33) as usize % shuffled.cells.len();
        if shuffled.cells[i].phase < 20 {
            shuffled.update(i);
        }
    }
    assert_eq!(swept, shuffled);
}

#[test]
fn solids_a_round_bowl_of_many_pieces_lets_nothing_through() {
    for turned in 0..6 {
        let physics =
            Physics::new(16, 12).with(|c| (c.dense, c.drag, c.friction, c.mass_effect) = (1.0, 0.0002, 0.006, 2.0));
        let round = |k: usize| {
            let (sin, cos) = ((k as f32 + 0.13 * turned as f32) / 30.0 * std::f32::consts::TAU).sin_cos();
            Pos::new(7.7, 4.8) + Pos::new(cos, sin) * 4.0
        };
        let mut u = Universe::new(physics, &[]);
        u.set_solids(Solid::strokes(&(0..32).map(round).collect::<Vec<_>>(), 0.8));
        for k in 0..60 {
            let at = Pos::new(5.2 + 0.55 * (k % 10) as f32, 2.2 + 0.7 * (k / 10) as f32);
            u.pour(&packet(1.0 + (k % 5) as f32, at.x, at.y, 0.3 * (k as f32).cos(), 0.3 * (k as f32).sin()));
        }
        for phase in 0..1200 {
            u.advance();
            for p in u.packets() {
                let far = p.position.distance(Pos::new(7.7, 4.8));
                assert!(far < 3.62, "{turned}: out at {far} in phase {phase}: {p:?}");
            }
        }
    }
}

/// Constants that packets slide easily with.
fn loose(columns: usize, rows: usize) -> Physics {
    passing(Physics::new(columns, rows))
        .with(|c| (c.dense, c.drag, c.friction, c.mass_effect) = (1.0, 0.0002, 0.006, 2.0))
}

#[test]
fn slate_blurred_static_packets_let_nothing_through() {
    let middle = Pos::new(7.7, 5.8);
    for turned in 0..6 {
        let round = |k: usize| {
            let (sin, cos) = ((k as f32 + 0.13 * turned as f32) / 30.0 * std::f32::consts::TAU).sin_cos();
            middle + Pos::new(cos, sin) * 4.0
        };
        let mut u = Universe::new(loose(16, 14), &[]);
        u.lay_slate(&v4::strokes(&(0..32).map(round).collect::<Vec<_>>(), 0.8, 0.125));
        for k in 0..60 {
            let at = Pos::new(5.2 + 0.55 * (k % 10) as f32, 3.2 + 0.7 * (k / 10) as f32);
            if at.distance(middle) < 3.2 {
                u.pour(&packet(1.0 + (k % 5) as f32, at.x, at.y, 0.3 * (k as f32).cos(), 0.3 * (k as f32).sin()));
            }
        }
        for phase in 0..800 {
            u.advance();
            for p in u.packets() {
                let dense = u.slate_at(p.position);
                assert!(dense < 1.01 && p.position.distance(middle) < 3.7, "{turned}: {dense} in phase {phase}: {p:?}");
            }
        }
    }
}

#[test]
fn slate_is_as_smooth_as_a_straight_slab() {
    let slide = |degrees: f32, slate: bool| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (from, way, up) = (Pos::new(3.0, 5.0), Pos::new(cos, sin), Pos::new(sin, -cos));
        let mut u = Universe::new(loose(26, 24), &[]);
        if slate {
            u.lay_slate(&v4::strokes(&[from, from + way * 20.0], 1.0, 0.125));
        } else {
            u.set_solids(vec![Solid::slab(from, from + way * 20.0, 1.0)]);
        }
        let at = from + way * 2.0 + up * 1.6;
        u.pour(&packet(2.0, at.x, at.y, 0.0, 0.0));
        let down = |u: &Universe| (u.packets().next().expect("the packet").position - from).dot(way) > 17.0;
        (0..900).find(|_| {
            u.advance();
            down(&u)
        })
    };
    for degrees in [15.0, 22.0, 31.0, 40.0] {
        let (slate, slab) = (slide(degrees, true), slide(degrees, false));
        let (slate, slab) = (slate.expect("it slides down slate"), slab.expect("it slides down a slab"));
        assert!((slate as f32) < slab as f32 * 1.25, "{degrees}: {slate} phases on slate, {slab} on a slab");
    }
}

#[test]
fn slate_a_cell_only_reads_its_neighbours_slate() {
    let mut u = Universe::new(loose(9, 9), &[]);
    let middle = u.physics.space.region(Pos::new(4.0, 3.5));
    u.lay_slate(&[u.physics.space.spot(middle)]);
    let near: Vec<usize> = u.physics.space.neighbours(middle).chain([middle]).collect();
    for (i, c) in u.cells.iter().enumerate() {
        assert_eq!(c.slate_near.len(), near.contains(&i) as usize, "{i}");
    }
    u.clear_slate([middle]);
    assert!(u.slate().next().is_none() && u.cells.iter().all(|c| c.slate_near.is_empty()));
}

/// Everything in the way adds to one density. Neither the slate nor the packets here are too dense by themselves.
#[test]
fn density_of_every_kind_adds_up_to_one_measure() {
    let physics = frictionless(Physics::new(7, 6)).with(|c| (c.dense, c.turn, c.blur) = (2.0, 0.0, 1.0));
    let gets = |packets: bool, slate: bool| {
        let mut start = vec![packet(1.0, 1.0, 2.6, 0.05, 0.0)];
        if packets {
            start.extend([packet(4.0, 3.0, 2.6, 0.0, 0.0)]);
        }
        let mut u = Universe::new(physics, &start);
        if slate {
            // Two that make 0.7 at most between them, right beside the way.
            u.lay_slate(&[Pos::new(3.0, 2.6 - 0.65), Pos::new(3.0, 2.6 + 0.65)]);
        }
        let farthest = |u: &Universe| u.packets().filter(|p| p.mass == 1.0).map(|p| p.position.x).fold(0.0, f32::max);
        (0..80)
            .map(|_| {
                u.advance();
                farthest(&u)
            })
            .fold(0.0, f32::max)
    };
    assert!(gets(true, false) > 4.0 && gets(false, true) > 4.0, "{} {}", gets(true, false), gets(false, true));
    assert!(gets(true, true) < 3.0, "{}", gets(true, true));
}

/// Ways may cross, and neither packet takes any notice.
#[test]
fn cone_ways_may_cross() {
    for k in 0..20 {
        let physics = frictionless(Physics::new(7, 6)).with(|c| c.dense = f32::INFINITY);
        // Past each other's middle a moment apart, each in the other's track.
        let speed = 0.2 + 0.01 * k as f32;
        let start = [packet(1.0, 1.5, 2.6, speed, 0.0), packet(2.0, 2.4, 1.7, 0.0, speed)];
        let mut u = Universe::new(physics, &start);
        (0..6).for_each(|_| u.advance());
        for p in u.packets() {
            let on = if p.mass == 1.0 { Pos::new(speed, 0.0) } else { Pos::new(0.0, speed) };
            assert!(p.velocity().distance(on) < 1e-4, "{k}: {p:?}");
        }
    }
}

/// Three packets in a column, a little apart, the topmost already on its way down.
fn column_of_three() -> Universe {
    let physics = straight(passing(Physics::of(Space::column(6)))).with(|c| {
        (c.dense, c.drag, c.friction, c.mass_effect) = (5.0 / 3.0, 0.0002, 0.006, 2.0);
    });
    let start = |colour, y, speed| Packet { colour, ..packet(5.0, 0.0, y, 0.0, speed) };
    Universe::new(physics, &[start(0, 5.2, 0.0), start(1, 4.2, 0.0), start(2, 1.8, 0.05)])
}

/// Those, phase by phase, the bottom one first.
fn three_in_a_column(phases: usize) -> Vec<[Packet; 3]> {
    let mut u = column_of_three();
    let step = |_| {
        u.advance();
        std::array::from_fn(|k| u.packets().find(|p| p.colour == k as u32).unwrap())
    };
    (0..phases).map(step).collect()
}

#[test]
fn column_three_come_to_rest_in_order_and_stay() {
    let all = three_in_a_column(1200);
    for at in &all {
        assert!(at[0].position.y > at[1].position.y && at[1].position.y > at[2].position.y, "{at:?}");
    }
    for (before, after) in all[600].iter().zip(&all[1199]) {
        assert!(before.position.distance(after.position) < 1e-6, "{before:?} to {after:?}");
        assert_eq!(after.outcome.covered, Pos::default(), "no travel: {after:?}");
        assert!(after.held() < one_push(after), "{after:?}");
    }
}

#[test]
fn column_a_landing_goes_down_to_the_floor_and_comes_back_weaker() {
    let all = three_in_a_column(300);
    // Once the lower two lie still: the hardest landing of the top one, the floor turning the bottom one around, and the top one going up again.
    let gave = |at: &[Packet; 3]| -at[2].outcome.exchanged;
    let lies = (0..300).rfind(|t| all[*t][0].outcome.covered.length() > 1e-3).unwrap();
    let lands = (lies..300).max_by(|a, b| gave(&all[*a]).total_cmp(&gave(&all[*b]))).unwrap();
    let floor = (lands..300).find(|t| all[*t][0].momentum.y < -0.1).unwrap();
    let down = all[lands][2].outcome.arrived.y;
    let back = (floor..300).find(|t| all[*t][2].momentum.y < -0.1 * down).unwrap();
    assert!(back - lands < 12, "{lands}, {floor}, {back}");
    let up = -all[back][2].momentum.y;
    assert!(up < 0.8 * down && up > 0.1 * down, "{down} down, {up} back up");
}

#[test]
fn column_at_rest_the_floor_bears_the_weight_of_all_three() {
    for at in &three_in_a_column(1200)[600..] {
        let [bottom, middle, top] = at.each_ref().map(|p| p.outcome.bears.y / tug(p).y);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(top, 1.0) && near(middle, 2.0) && near(bottom, 3.0), "{top}, {middle}, {bottom}");
    }
}

/// Not so yet. With one close above it, the middle packet meets both their densities at once, and the
/// field below refuses it although that one is falling away: it hangs in place, its momentum kept.
#[test]
#[ignore = "an expectation that the model doesn't meet yet"]
fn column_nothing_hangs_in_place_on_its_way_down() {
    let hangs = |p: &&Packet| {
        let o = p.outcome;
        o.covered.length() < 1e-6 && p.velocity().length() > 0.004 && o.pushed == Pos::default()
    };
    let all = three_in_a_column(300);
    assert_eq!(all.iter().flatten().filter(hangs).count(), 0);
}

/// What three packets in a column convert their momentum into: movement while they fall; at rest changes in
/// velocity, with burn taking about what gravity grants.
#[test]
fn standing_a_column_falls_by_moving_and_rests_by_changing_velocity() {
    let physics = straight(passing(Physics::of(Space::column(6)))).with(|c| {
        (c.dense, c.drag, c.friction, c.mass_effect) = (5.0 / 3.0, 0.0002, 0.006, 2.0);
    });
    let start = |y, speed| packet(5.0, 0.0, y, 0.0, speed);
    let mut u = Universe::new(physics, &[start(4.3, 0.0), start(3.6, 0.0), start(2.4, 0.05)]);
    let mut over = |phases: usize| {
        let (mut movement, mut change, mut burned, mut gravity) = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..phases {
            u.advance();
            for o in u.packets().map(|p| p.outcome) {
                let came = o.brought + o.entered.max(0.0);
                let went = o.movement.y + o.change.y + o.burned;
                assert!((came - went).abs() < 1e-5 * (1e-3 + came), "{o:?}");
                (movement, change, burned) = (movement + o.movement.y, change + o.change.y, burned + o.burned);
                gravity += o.entered.max(0.0);
            }
        }
        let all = movement + change + burned;
        (movement / all, change / all, burned / gravity)
    };
    let (movement, ..) = over(10);
    assert!(movement > 0.8, "falling, {movement} of it is movement");
    over(1000);
    let (movement, change, burned) = over(300);
    assert!(movement == 0.0 && change > 0.3, "at rest, {movement} is movement and {change} change in velocity");
    assert!(burned > 0.6 && burned <= 1.01, "at rest, {burned} of what gravity grants burns");
}

/// Friction is the tax on momentum exchanged between entities, and on nothing else: a packet that gravity turns
/// in the air, or that turns itself, pays none, and one that bounces does.
#[test]
fn friction_is_only_paid_where_momentum_is_exchanged() {
    let physics = Physics::of(Space::column(4)).with(|c| c.drag = 0.0);
    let all = alone(physics, packet(2.0, 0.0, 1.0, 0.0, 0.0), 60);
    for p in &all {
        let met = p.outcome.pushed != Pos::default();
        assert_eq!(p.outcome.burned > 0.0, met, "{:?}", p.outcome);
    }
    assert!(all.iter().any(|p| p.outcome.burned > 0.0));
}

/// A packet thrown across, which gravity swings around from up to down, keeps all of its momentum.
#[test]
fn friction_leaves_a_throw_alone() {
    let physics = straight(Physics::new(12, 12)).with(|c| c.drag = 0.0);
    for p in alone(physics, packet(5.0, 3.0, 6.0, 0.1, -0.1), 30) {
        assert_eq!((p.outcome.pushed, p.outcome.burned, p.energy), (Pos::default(), 0.0, 0.0), "{p:?}");
    }
}

/// An exchange is taxed once, as the momentum crosses: the one that bounces and what it hands over pay it between
/// them, and the one that takes that up pays nothing more. However it divides, the tax is the same.
#[test]
fn friction_is_paid_once_as_the_momentum_crosses() {
    // Into a lighter one, one alike, which takes all there is, and a heavier one.
    for into in [1.0, 2.0, 5.0] {
        let physics = passing(straight(Physics::new(9, 5))).with(|c| (c.gravity, c.drag) = (0.0, 0.0));
        let physics = room_for(f32::max(into, 2.0), physics);
        let mut u = Universe::new(physics, &[packet(2.0, 2.0, 2.0, 0.1, 0.0), packet(into, 4.5, 2.0, 0.0, 0.0)]);
        let (mut bounced, mut took) = (false, false);
        for _ in 0..60 {
            u.advance();
            for p in u.packets() {
                let o = p.outcome;
                let share = physics.constants.friction * 0.5 * o.pushed.dot(o.pushed) / p.mass;
                assert!((o.burned - share).abs() < 1e-7, "{into}: {share} due, {o:?}");
                (bounced, took) = (bounced || o.pushed != Pos::default(), took || o.passed != Pos::default());
            }
        }
        assert!(bounced && took, "{into}");
    }
}

/// The effect of mass on efficiency is one rate for everything that burns: moving and exchanging alike.
#[test]
fn burn_goes_by_mass_for_drag_and_friction_alike() {
    let lost = |mass: f32, effect: f32| {
        let physics = straight(Physics::new(12, 5)).with(|c| {
            (c.gravity, c.drag, c.friction, c.mass_effect) = (0.0, 0.001, 0.01, effect);
        });
        let all = alone(physics, packet(mass, 9.0, 2.0, 0.2, 0.0), 20);
        let share = |p: &Packet| (p.outcome.moving, p.outcome.turning);
        let bounce = all.iter().find(|p| p.outcome.turning > 0.0).expect("it bounces");
        (share(&all[0]).0 / mass, share(bounce).1 / bounce.outcome.arrived.dot(bounce.outcome.arrived) * mass)
    };
    let near = |a: f32, b: f32| (a / b - 1.0).abs() < 0.02;
    let ((light, bounced), (heavy, thud)) = (lost(1.0, 0.0), lost(4.0, 0.0));
    assert!(near(light, heavy) && near(bounced, thud), "{light} {heavy}, {bounced} {thud}");
    let (heavy, thud) = lost(4.0, 1.0);
    assert!(near(light * 4.0, heavy) && near(bounced * 4.0, thud), "{light} {heavy}, {bounced} {thud}");
}

/// All resistance is in burn: without it nothing is lost, whatever drag, friction and mass come to.
#[test]
fn burn_is_all_the_resistance_there_is() {
    let physics =
        passing(Physics::new(8, 8)).with(|c| (c.burn, c.drag, c.friction, c.mass_effect) = (0.0, 0.5, 1.0, 2.0));
    let all = [packet(1.0, 3.0, 2.0, 0.1, 0.0), packet(5.0, 3.4, 4.0, 0.0, 0.1), packet(3.0, 4.0, 3.0, -0.1, 0.0)];
    let mut u = Universe::new(physics, &all);
    for _ in 0..300 {
        u.advance();
        assert!(u.packets().all(|p| p.outcome.burned == 0.0));
    }
}

#[test]
fn standing_a_packet_at_rest_keeps_pushing_and_being_pushed_back() {
    let physics = straight(passing(Physics::of(Space::column(6)))).with(|c| {
        (c.dense, c.drag, c.friction, c.mass_effect) = (5.0 / 3.0, 0.0002, 0.006, 2.0);
    });
    let all = alone(physics, packet(5.0, 0.0, 4.0, 0.0, 0.0), 3000);
    let (late, grant) = (&all[2000..], 5.0 * physics.constants.gravity);
    let floor = late.iter().map(|p| -p.outcome.pushed.y).sum::<f32>() / late.len() as f32;
    assert!((floor / grant - 1.0).abs() < 0.25, "the floor pushes back {} grants a phase", floor / grant);
    assert!(late.iter().all(|p| p.momentum.length() < 2.5 * grant && p.position.y > 5.23), "it trembles, no more");
    for (b, a) in all.iter().zip(&all[1..]) {
        let o = a.outcome;
        let sum = b.held() + o.entered + o.exchanged - o.moving - o.turning;
        assert!((a.held() - sum).abs() < 1e-6 * (1.0 + b.held()), "{b:?} to {a:?}");
    }
}

/// A ray that only just reaches the limit ends there, however flat the density is along it: none ever goes farther than
/// the packet can, over a long run in a crowded pool.
#[test]
fn propose_a_ray_never_goes_too_far() {
    let physics = easing(Physics::new(12, 16)).with(|c| c.dense = 3.0);
    let packets: Vec<Packet> = (0..150)
        .map(|k| {
            let (c, far) = (physics.space.spot(k * 7 % physics.space.len()), 0.48 * (k as f32 * 0.7549).fract());
            let (sin, cos) = (k as f32 * 2.4).sin_cos();
            Packet::new((k % 5 + 1) as f32, c + Pos::new(cos, sin) * far, Pos::default(), k as u32)
        })
        .collect();
    let mut u = Universe::new(physics, &packets);
    for _ in 0..600 {
        u.advance();
        assert!(u.packets().all(|p| p.outcome.covered.length() < 1.0));
    }
}

/// A packet reads the density as it is, with its own mass in it.
#[test]
fn density_a_packet_perceives_its_own_mass_too() {
    let turned = |dense: f32, mass: f32| {
        let physics = Physics::of(Space::column(7)).with(|c| (c.dense, c.turn) = (dense, 0.0));
        alone(physics, packet(mass, 0.0, 0.0, 0.0, 0.0), 120).last().unwrap().position.y
    };
    // One alone falls all the way where there is room for it, and a heavier one stops farther from the floor.
    let (light, heavy) = (turned(3.0, 1.0), turned(3.0, 5.0));
    assert!(light < 6.5 && light > heavy && heavy > 5.0, "{light} {heavy}");
}

/// In a corner a ray ends at the nearer of the two walls.
#[test]
fn propose_a_ray_in_a_corner_ends_at_the_nearer_wall() {
    let wall = |x: [f32; 2], y: [f32; 2]| {
        Solid::with_corners(&[(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])].map(|(x, y)| Pos::new(x, y)))
    };
    let near = |k: usize| packet(5.0, 2.95 - 0.05 * k as f32, 2.95 - 0.03 * k as f32, 0.02, 0.03);
    let mut u = Universe::new(easing(Physics::new(6, 6)), &(0..8).map(near).collect::<Vec<_>>());
    u.set_solids(vec![wall([3.0, 9.0], [-9.0, 9.0]), wall([-9.0, 9.0], [3.0, 9.0])]);
    for phase in 0..200 {
        u.advance();
        assert!(u.packets().all(|p| p.position.x < 3.001 && p.position.y < 3.001), "phase {phase}");
    }
}
