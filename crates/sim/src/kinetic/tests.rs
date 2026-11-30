//! Tests for kinetic Margolus blocks: velocity and the tripling, the invariants (order independence,
//! conservation), and toy cases on a 7-cell lattice, each a prediction measured, not pinned.

use super::velocity::{HEADINGS, MAX_MOMENTUM, SECTOR};
use super::*;
use crate::measure::measure;
use crate::{Dir, Material, hash, neighbor};

// The 7-cell lattice: a 3x3 rect whose two top corners are bedrock, leaving the center (1, 1) and
// its six neighbors.
const UP: (i32, i32) = (1, 0);
const UP_LEFT: (i32, i32) = (0, 1);
const CENTER: (i32, i32) = (1, 1);
const UP_RIGHT: (i32, i32) = (2, 1);
const DOWN_LEFT: (i32, i32) = (0, 2);
const DOWN: (i32, i32) = (1, 2);
const DOWN_RIGHT: (i32, i32) = (2, 2);
const FLOWER: [(i32, i32); 7] = [UP, UP_LEFT, CENTER, UP_RIGHT, DOWN_LEFT, DOWN, DOWN_RIGHT];

fn flower(fill: Material) -> World {
    let mut w = World::new(3, 3);
    w.paint(0, 0, Material::Bedrock);
    w.paint(2, 0, Material::Bedrock);
    for (x, y) in FLOWER {
        w.paint(x, y, fill);
    }
    w
}

fn run(w: &mut World, phases: u32) {
    for _ in 0..phases {
        w.step();
    }
}

fn where_is(w: &World, m: Material) -> Vec<(i32, i32)> {
    FLOWER.iter().copied().filter(|&(x, y)| w.material(x, y) == m).collect()
}

/// A larger mixed lattice for the invariants: sand and water over air, with pockets of vacuum.
fn mixed(width: i32, height: i32) -> World {
    let mut w = World::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let r = hash(x, y, 0, 7) % 10;
            let m = match (y < height / 2, r) {
                (true, 0..=3) => Material::Sand,
                (true, 4) => Material::Water,
                (_, 9) => Material::Vacuum,
                _ => Material::Air,
            };
            w.paint(x, y, m);
        }
    }
    w
}

fn substantial(w: &World) -> [usize; 2] {
    [w.count(Material::Sand), w.count(Material::Water)]
}

// Velocity and the tripling

#[test]
fn velocity_heading_never_points_at_a_neighbor() {
    for h in (1..HEADINGS).step_by(2) {
        let v = Velocity { heading: h as u16, momentum: 50 };
        assert_ne!(v.ccw(), v.cw());
        assert!(v.alignment(Side::Ccw) > 0 && v.alignment(Side::Cw) > 0);
    }
    for d in Dir::ALL {
        for cw in [false, true] {
            let v = Velocity::off(d, cw);
            assert_eq!(v.heading % 2, 1);
            assert!(v.side_of(d).is_some(), "{d:?} is in the tripling of a heading just off it");
        }
    }
}

#[test]
fn velocity_round_trips_through_its_vector() {
    for h in (1..HEADINGS).step_by(2) {
        for m in [1, 7, 50, 100] {
            let v = Velocity { heading: h as u16, momentum: m };
            let (q, r) = v.vector();
            let back = Velocity::of_vector(q, r, 0, true);
            assert_eq!(back.momentum, v.momentum);
            // Few integer steps at low momentum: the heading may round a step either way.
            let off = (back.heading as i32 - v.heading as i32).abs();
            assert!(off == 0 || (m < 10 && off <= 2), "{v:?} came back {back:?}");
        }
    }
}

#[test]
fn velocity_on_a_neighbor_leans_off_it_either_way() {
    let (q, r) = (0, 40 * SECTOR as i32); // straight down
    let cw = Velocity::of_vector(q, r, 0, true);
    let ccw = Velocity::of_vector(q, r, 0, false);
    assert_eq!(cw.momentum, 40);
    assert_eq!(cw.heading as u32, Dir::Down as u32 * SECTOR + 1);
    assert_eq!(ccw.heading as u32, Dir::Down as u32 * SECTOR - 1);
}

#[test]
fn velocity_momentum_approaches_the_maximum_and_never_passes_it() {
    let mut v = Velocity::down(true);
    let mut last = 0;
    for _ in 0..500 {
        v = v.impelled(0, 30 * SECTOR as i32, true);
        assert!(v.momentum as u32 <= MAX_MOMENTUM);
        assert!(v.momentum >= last);
        last = v.momentum;
    }
    assert!(last >= 90, "a steady push nears the maximum: {last}");
}

#[test]
fn tripling_members_are_neighbors_of_one_another() {
    let (x, y) = (4, 4);
    for h in (1..HEADINGS).step_by(2) {
        let v = Velocity { heading: h as u16, momentum: 0 };
        let a = neighbor(x, y, v.ccw());
        let b = neighbor(x, y, v.cw());
        assert!(Dir::ALL.iter().any(|&d| neighbor(a.0, a.1, d) == b), "heading {h}");
    }
}

// Invariants

#[test]
fn synchrony_result_is_independent_of_update_order() {
    let mut a = mixed(12, 10);
    let mut b = a.clone();
    let mut order: Vec<(i32, i32)> = (0..10).flat_map(|y| (0..12).map(move |x| (x, y))).collect();
    for phase in 0..60u32 {
        a.step();
        // A different shuffle each phase.
        order.sort_by_key(|&(x, y)| hash(x, y, phase, 3));
        b.step_in(&order);
    }
    assert_eq!(a, b);
}

#[test]
fn conservation_substantial_particles_on_a_mixed_lattice() {
    let mut w = mixed(24, 20);
    let before = substantial(&w);
    for _ in 0..400 {
        w.step();
        assert_eq!(substantial(&w), before);
    }
    assert!(w.moves > 0);
}

#[test]
fn conservation_energy_books_close_without_gravity() {
    // No gravity and no air: every deflection's loss, off the walls and off each other, becomes
    // free-flowing energy, exactly.
    let mut w = flower(Material::Vacuum);
    w.physics.gravity = 0;
    for (c, h, m) in [(UP, Dir::Down, 80), (DOWN_LEFT, Dir::UpRight, 60), (UP_RIGHT, Dir::DownLeft, 40)] {
        let mut s = w.cell(c.0, c.1);
        s.material = Material::Sand;
        s.velocity = Velocity { heading: h as u16 * SECTOR as u16 + 1, momentum: m };
        w.put(c.0, c.1, s);
    }
    let before = w.energy();
    for t in 0..80 {
        let (l, d) = (w.leaks, w.deflections);
        w.step();
        assert_eq!(w.energy(), before, "phase {t}: leaks +{}, deflections +{}", w.leaks - l, w.deflections - d);
    }
    assert!(w.free_energy() > 0, "deflections turned some momentum into free-flowing energy");
    assert!(w.deflections > 0);
}

#[test]
fn energy_drift_with_air() {
    // With air, the books don't close: air spawned into vacuum is a copy, momentum and all, and a
    // leak's side changes nothing on the other. Measured, without gravity.
    let mut w = flower(Material::Air);
    w.physics.gravity = 0;
    let mut s = w.cell(UP.0, UP.1);
    s.material = Material::Sand;
    s.velocity = Velocity { heading: Dir::Down as u16 * SECTOR as u16 + 1, momentum: 80 };
    w.put(UP.0, UP.1, s);
    let before = w.energy() as i64;
    run(&mut w, 80);
    let drift = w.energy() as i64 - before;
    measure(
        "energy_drift_with_air",
        drift.abs() * 20 <= before,
        format!("{drift:+} of {before} (half units); {} leaks", w.leaks),
    );
}

// Toy cases on the 7-cell lattice. Each states its prediction and measures it (`measure`): a
// prediction that misses is reported, not failed. Particle counts are invariants, and assert.

const BOTTOM: [(i32, i32); 3] = [DOWN_LEFT, DOWN, DOWN_RIGHT];

#[test]
fn toy_sand_falls_through_vacuum_to_the_bottom_row() {
    // Prediction: one sand at the top of an empty flower falls and comes to rest in the bottom row.
    let mut w = flower(Material::Vacuum);
    w.paint(UP.0, UP.1, Material::Sand);
    run(&mut w, 40);
    let sand = where_is(&w, Material::Sand);
    assert_eq!(sand.len(), 1);
    measure(
        "toy_sand_falls_through_vacuum_to_the_bottom_row",
        BOTTOM.contains(&sand[0]),
        format!("sand at {:?}", sand[0]),
    );
}

#[test]
fn toy_sand_sinks_through_air() {
    // Prediction: one sand at the top of a flower of air sinks to the bottom row. Each move
    // displaces one air into energy and leaves vacuum behind; air falls into vacuum below it but not
    // above it, so the vacuum it leaves at the top stays.
    let mut w = flower(Material::Air);
    w.paint(UP.0, UP.1, Material::Sand);
    run(&mut w, 60);
    let sand = where_is(&w, Material::Sand);
    assert_eq!(sand.len(), 1);
    let top = w.material(UP.0, UP.1);
    measure(
        "toy_sand_sinks_through_air",
        BOTTOM.contains(&sand[0]) && top == Material::Vacuum,
        format!("sand at {:?}; top holds {top:?}; free energy {}", sand[0], w.free_energy()),
    );
}

#[test]
fn toy_two_sands_fill_the_bottom_row() {
    // Prediction: two sands at the top end in two of the three bottom-row cells.
    let mut w = flower(Material::Vacuum);
    w.paint(UP_LEFT.0, UP_LEFT.1, Material::Sand);
    w.paint(UP_RIGHT.0, UP_RIGHT.1, Material::Sand);
    run(&mut w, 60);
    let sand = where_is(&w, Material::Sand);
    assert_eq!(sand.len(), 2);
    measure("toy_two_sands_fill_the_bottom_row", sand.iter().all(|s| BOTTOM.contains(s)), format!("sand at {sand:?}"));
}

#[test]
fn toy_air_fills_vacuum_below_it() {
    // Prediction: air in the top half over vacuum falls, each move spawning an identical air
    // behind it, until the bottom row is all air.
    let mut w = flower(Material::Vacuum);
    for c in [UP, UP_LEFT, UP_RIGHT] {
        w.paint(c.0, c.1, Material::Air);
    }
    run(&mut w, 60);
    let air = w.count(Material::Air);
    assert!(air >= 3, "air only grows");
    let filled = BOTTOM.iter().all(|c| w.material(c.0, c.1) == Material::Air);
    measure("toy_air_fills_vacuum_below_it", filled, format!("{air} air; bottom row all air: {filled}"));
}

#[test]
fn toy_falling_sand_reaches_a_terminal_momentum() {
    // Prediction: sand falling through a tall open space of vacuum gains m*g per move and loses a share to
    // drag; momentum climbs to a balance well below the maximum and holds it. With g = 3, m = 3 and
    // drag keeping 230/256, the balance is about s = 0.9 * (s + 9 * (100 - s) / 100): near 44.
    let mut w = World::new(41, 120);
    w.paint(20, 0, Material::Sand);
    let mut seen = Vec::new();
    for _ in 0..200 {
        w.step();
        let at = (0..120).flat_map(|y| (0..41).map(move |x| (x, y))).find(|&(x, y)| w.material(x, y) == Material::Sand);
        if let Some((x, y)) = at
            && y < 110
        {
            seen.push(w.cell(x, y).velocity.momentum);
        }
    }
    let late = &seen[seen.len() - 20..];
    let (lo, hi) = (*late.iter().min().unwrap(), *late.iter().max().unwrap());
    measure(
        "toy_falling_sand_reaches_a_terminal_momentum",
        hi - lo <= 2 && (40..=48).contains(&lo),
        format!("terminal momentum {lo}..={hi} (predicted near 44)"),
    );
}

// The leak: how often an origin's own resolve changes it under proposals its targets deduce it
// accepted.

#[test]
fn conservation_books_close_on_a_mixed_lattice() {
    // Every unit of energy has a cause in the ledger: the total is exactly what entered.
    let mut w = mixed(48, 40);
    for _ in 0..300 {
        w.step();
        assert_eq!(w.unexplained(), 0, "ledger {:?}", w.ledger);
    }
}

#[test]
fn leak_measured_on_a_mixed_lattice() {
    let mut w = mixed(48, 40);
    let before = substantial(&w);
    for _ in 0..600 {
        w.step();
    }
    assert_eq!(substantial(&w), before);
    let rate = 100.0 * w.leaks as f64 / w.moves.max(1) as f64;
    measure(
        "leak_measured_on_a_mixed_lattice",
        w.leaks == 0,
        format!("{} leaks in {} moves ({rate:.2}%) over 600 phases on 48x40", w.leaks, w.moves),
    );
}

fn ascii(w: &World) -> String {
    (0..w.height())
        .map(|y| {
            let row: String = (0..w.width())
                .map(|x| match w.material(x, y) {
                    Material::Sand => '#',
                    Material::Water => '~',
                    Material::Air => '.',
                    Material::Vacuum => ' ',
                    _ => 'X',
                })
                .collect();
            format!(
                "|{row}|
"
            )
        })
        .collect()
}

/// A pour of `m` from the top middle of an open 40x20 vacuum box: 100 particles, then time to settle.
fn pour(m: Material) -> World {
    let mut w = World::new(40, 20);
    for p in 0..1500u32 {
        if p % 8 == 0 && p < 800 {
            w.paint(20, 0, m);
        }
        w.step();
    }
    w
}

/// The top row `m` reaches in column `x`, or the height where it has none.
fn top(w: &World, m: Material, x: i32) -> i32 {
    (0..w.height()).find(|&y| w.material(x, y) == m).unwrap_or(w.height())
}

// Sand should heap: its middle stands above its edges.
#[test]
fn pour_sand_heaps() {
    let w = pour(Material::Sand);
    let rise = top(&w, Material::Sand, 6) - top(&w, Material::Sand, 20);
    measure("pour_sand_heaps", rise > 3, format!("rise {rise} from column 6 to the middle\n{}", ascii(&w)));
    assert_eq!(w.count(Material::Sand), 100);
}

// Water should level: its surface varies by a row at most.
#[test]
fn pour_water_levels() {
    let w = pour(Material::Water);
    let tops: Vec<i32> = (8..33).map(|x| top(&w, Material::Water, x)).collect();
    let (lo, hi) = (tops.iter().min().unwrap(), tops.iter().max().unwrap());
    measure("pour_water_levels", hi - lo <= 1, format!("surface rows {lo}..={hi} over columns 8..33\n{}", ascii(&w)));
    assert_eq!(w.count(Material::Water), 100);
}

// Sand poured onto a pool sinks through it: heavier pushes lighter aside.
#[test]
fn pour_sand_sinks_through_water() {
    let mut w = World::new(24, 16);
    for y in 10..16 {
        for x in 0..24 {
            w.paint(x, y, Material::Water);
        }
    }
    for p in 0..1200u32 {
        if p % 8 == 0 && p < 240 {
            w.paint(12, 0, Material::Sand);
        }
        w.step();
    }
    let sand = (0..24).flat_map(|x| (0..16).map(move |y| (x, y))).filter(|&(x, y)| w.material(x, y) == Material::Sand);
    let sunk = sand.filter(|&(_, y)| y >= 13).count();
    measure(
        "pour_sand_sinks_through_water",
        sunk >= 20,
        format!("{sunk} of 30 grains in the bottom 3 rows\n{}", ascii(&w)),
    );
    assert_eq!((w.count(Material::Sand), w.count(Material::Water)), (30, 144));
}
