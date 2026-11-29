//! Tests, named after what they pin: the update's stages (`propose_*`, `evaluate_*`, `resolve_*`),
//! the physics distribution's policies (`movement_*`, `gravity_*`), and the invariants (geometry,
//! randomness, synchrony, conservation, the brush, the encoding). The `movement_*` tests are
//! measurements (`measure`): they report whether their expectation held and never fail.

use crate::contract::{Effect, Offer, Verdict};
use crate::measure::measure;
use crate::update::next;
use crate::world::STATE_MASK;
use crate::*;

/// A scattering of sand over the top half: a deterministic pseudo-random fill.
fn scattered(w: i32, h: i32) -> World {
    let mut world = World::new(w, h);
    for y in 0..h / 2 {
        for x in 0..w {
            if hash(x, y, 0, 99).is_multiple_of(3) {
                world.paint(x, y, Material::Sand);
            }
        }
    }
    world
}

fn sand_at(world: &World) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for y in 0..world.height() {
        for x in 0..world.width() {
            if world.material(x, y) == Material::Sand {
                out.push((x, y));
            }
        }
    }
    out
}

// Geometry

#[test]
fn geometry_neighbor_of_neighbor_is_self() {
    for x in 1..5 {
        for y in 1..5 {
            for d in Dir::ALL {
                let (nx, ny) = neighbor(x, y, d);
                assert_eq!(neighbor(nx, ny, d.opposite()), (x, y), "({x},{y}) {d:?}");
            }
        }
    }
}

#[test]
fn geometry_six_distinct_neighbors() {
    for x in [2, 3] {
        let mut seen: Vec<_> = Dir::ALL.iter().map(|&d| neighbor(x, 2, d)).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 6);
    }
}

#[test]
fn geometry_odd_columns_sit_half_a_cell_lower() {
    // From an even column, down-right stays in the same row; from an odd one it drops a row.
    assert_eq!(neighbor(2, 2, Dir::DownRight), (3, 2));
    assert_eq!(neighbor(3, 2, Dir::DownRight), (4, 3));
}

// Randomness

#[test]
fn hash_is_deterministic_and_varies() {
    assert_eq!(hash(3, 4, 5, 6), hash(3, 4, 5, 6));
    assert_ne!(hash(3, 4, 5, 6), hash(3, 4, 6, 6));
    assert_ne!(hash(3, 4, 5, 6), hash(4, 3, 5, 6));
    assert_ne!(hash(3, 4, 5, 6), hash(3, 4, 5, 7));
}

#[test]
fn hash_low_bit_is_balanced() {
    let ones: u32 = (0..10_000).map(|i| hash(i % 100, i / 100, 7, 1) & 1).sum();
    assert!((4_700..5_300).contains(&ones), "{ones}");
}

// Synchrony

#[test]
fn synchrony_result_is_independent_of_evaluation_order() {
    let mut a = scattered(20, 20);
    let mut b = a.clone();
    let cells: Vec<_> = (0..20).flat_map(|y| (0..20).map(move |x| (x, y))).collect();
    for phase in 0..60 {
        a.step();
        // Evaluate b's cells in a scrambled order, with every cell updated once.
        let mut order = cells.clone();
        order.sort_by_key(|&(x, y)| hash(x, y, phase, 5));
        for (x, y) in order {
            assert!(b.update(x, y), "every cell can advance in a full sweep");
        }
        assert_eq!(a, b, "phase {phase}");
    }
}

#[test]
fn synchrony_a_cell_waits_for_a_neighbor_behind() {
    let mut w = scattered(5, 5);
    assert!(w.update(2, 2));
    assert!(!w.update(2, 2), "(2, 2) is a phase ahead of its neighbors now");
    assert_eq!(w.phase(2, 2), 1);
    assert_eq!(w.phase(2, 1), 0);
}

#[test]
fn synchrony_advances_at_most_one_phase_ahead() {
    let mut w = scattered(10, 10);
    for _ in 0..5 {
        w.update(4, 4);
    }
    assert_eq!(w.phase(4, 4), 1);
}

#[test]
fn synchrony_kept_back_values_serve_a_neighbor_behind() {
    // Advancing a cell early must not change what its neighbors compute.
    let mut a = scattered(12, 12);
    for _ in 0..7 {
        a.step();
    }
    let mut b = a.clone();
    a.step();
    b.update(5, 3);
    b.update(5, 4);
    b.update(6, 4);
    for y in 0..12 {
        for x in 0..12 {
            if b.phase(x, y) == 7 {
                assert!(b.update(x, y));
            }
        }
    }
    assert_eq!(a, b);
}

#[test]
fn synchrony_a_ragged_front_of_phases_gives_the_same_world() {
    // Cells advance whenever their neighbors let them, in a hashed order, so the phase front is
    // ragged; once every cell reaches the same phase, the world is the one lockstep gives.
    let mut a = scattered(16, 16);
    let mut b = a.clone();
    for _ in 0..40 {
        a.step();
    }
    let mut tick = 0;
    while (0..16).any(|y| (0..16).any(|x| b.phase(x, y) < 40)) {
        let (x, y) = ((hash(tick, 0, 0, 22) % 16) as i32, (hash(tick, 1, 0, 22) % 16) as i32);
        if b.phase(x, y) < 40 {
            b.update(x, y);
        }
        tick += 1;
    }
    assert!(b.uniform());
    assert_eq!(a, b);
}

// Conservation

#[test]
fn conservation_the_census_never_changes() {
    // Contracts never create or lose a substantial particle. Every count holds, measured on published
    // state with each particle in transport counted once. (Air is insubstantial and not conserved.)
    let mut w = scattered(20, 16);
    for i in 0..12 {
        w.paint(3 + i, 4, Material::Air);
        w.paint(3 + i, 10, Material::Water);
        w.paint(3 + i, 14, Material::Water);
    }
    w.paint(10, 13, Material::Slate);
    let census = w.conserved();
    for _ in 0..300 {
        w.step();
        assert_eq!(w.conserved(), census, "{}", w.ascii());
    }
}

// Brush

#[test]
fn brush_paints_and_erases() {
    let mut w = World::new(4, 4);
    w.paint(1, 1, Material::Sand);
    assert_eq!(w.count(Material::Sand), 1);
    w.paint(1, 1, Material::Vacuum);
    assert_eq!(w.count(Material::Sand), 0);
}

#[test]
fn brush_paints_only_into_insubstantial_mass() {
    let mut w = World::new(4, 4);
    w.paint(1, 1, Material::Sand);
    w.paint(1, 1, Material::Bedrock);
    assert_eq!(w.material(1, 1), Material::Sand, "bedrock does not replace sand");
    w.paint(2, 2, Material::Bedrock);
    w.paint(2, 2, Material::Sand);
    assert_eq!(w.material(2, 2), Material::Bedrock, "sand does not replace bedrock");
    w.paint(3, 3, Material::Air);
    w.paint(3, 3, Material::Sand);
    assert_eq!(w.material(3, 3), Material::Sand, "sand replaces air: air is insubstantial");
    w.paint(3, 2, Material::Water);
    w.paint(3, 2, Material::Air);
    assert_eq!(w.material(3, 2), Material::Water, "air does not replace water");
}

/// Every cell a placed polyhex covers, as a sorted set.
fn cover(t: &Placed) -> Vec<(i32, i32)> {
    let mut cells = t.cells();
    cells.sort();
    cells.dedup();
    cells
}

/// Whether the cells are one edge-connected piece.
fn connected(cells: &[(i32, i32)]) -> bool {
    let mut seen = vec![cells[0]];
    let mut i = 0;
    while i < seen.len() {
        let (x, y) = seen[i];
        for d in Dir::ALL {
            let n = neighbor(x, y, d);
            if cells.contains(&n) && !seen.contains(&n) {
                seen.push(n);
            }
        }
        i += 1;
    }
    seen.len() == cells.len()
}

#[test]
fn brush_polyhexes_are_the_twelve() {
    // Up to turns and mirroring, the twelve shapes are distinct, and each is joined hexes: one
    // monohex, one dihex, three trihexes, seven tetrahexes.
    let canonical = |shape: Polyhex| {
        let mut forms: Vec<Vec<(i32, i32)>> = (0..12)
            .map(|k| {
                let mut c: Vec<(i32, i32)> = shape
                    .hexes()
                    .into_iter()
                    .map(|h| {
                        let mut h = if k >= 6 { (h.1, h.0) } else { h };
                        for _ in 0..k % 6 {
                            h = (-h.1, h.0 + h.1);
                        }
                        h
                    })
                    .collect();
                let (mq, mr) = *c.iter().min().unwrap();
                c = c.iter().map(|&(q, r)| (q - mq, r - mr)).collect();
                c.sort();
                c
            })
            .collect();
        forms.sort();
        forms[0].clone()
    };
    let mut all: Vec<_> = Polyhex::ALL.iter().map(|&s| canonical(s)).collect();
    let mut counts = [0; 5];
    for &s in &Polyhex::ALL {
        let cells: Vec<(i32, i32)> = s.hexes().into_iter().map(|(q, r)| from_axial(q + 10, r + 10)).collect();
        assert!(connected(&cells), "{s:?}");
        counts[cells.len()] += 1;
    }
    assert_eq!(counts, [0, 1, 1, 3, 7]);
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 12);
}

#[test]
fn brush_volume_is_normalized() {
    // At every size, every shape in every orientation covers the same number of cells, in one piece.
    for size in (0..7).chain([10, MAX_SIZE]) {
        let want = 4 * (3 * size * size + 3 * size + 1) as usize;
        for &s in &Polyhex::ALL {
            for k in 0..12 {
                if size > 6 && k > 1 {
                    continue;
                }
                let t = Placed::new(s, k % 6, k >= 6, size, (40, 40));
                let c = cover(&t);
                assert_eq!((c.len(), t.volume()), (want, want), "{s:?} turn {k} size {size}");
                assert!(connected(&c), "{s:?} turn {k} size {size}");
            }
        }
    }
}

#[test]
fn brush_tetrahexes_are_superhexes_at_whole_sizes() {
    // A tetrahex at size R is four hexes of radius R, which tile exactly: the four superhexes.
    for size in 0..4 {
        for &s in &Polyhex::ALL[5..] {
            let t = Placed::new(s, 0, false, size, (40, 40));
            let centres: Vec<(i32, i32)> = t.centres.to_vec();
            let mut want: Vec<(i32, i32)> = Vec::new();
            for &(cq, cr) in &centres {
                for dq in -size..=size {
                    for dr in (-size).max(-dq - size)..=size.min(-dq + size) {
                        want.push(from_axial(t.origin.0 + cq + dq, t.origin.1 + cr + dr));
                    }
                }
            }
            want.sort();
            assert_eq!(cover(&t), want, "{s:?} size {size}");
        }
    }
}

#[test]
fn brush_shape_is_centred_where_placed() {
    for radius in 0..5 {
        for seed in 0..40 {
            let t = Placed::random(seed, radius, (30, 30));
            let c = cover(&t);
            let n = c.len() as f32;
            let (mx, my) = c.iter().fold((0.0, 0.0), |s, &(x, y)| (s.0 + x as f32 / n, s.1 + y as f32 / n));
            let reach = 1.0 + radius as f32;
            assert!((mx - 30.0).abs() <= reach && (my - 30.0).abs() <= reach, "{t:?}: mean ({mx}, {my})");
        }
    }
}

#[test]
fn brush_stamp_polyhex_paints_what_it_covers() {
    let mut w = World::new(20, 20);
    let t = Placed::new(Polyhex::Wave, 1, false, 1, (10, 10));
    w.stamp_polyhex(&t, Material::Sand);
    w.settle();
    let mut want: Vec<_> = cover(&t);
    want.sort_by_key(|&(x, y)| (y, x));
    assert_eq!(sand_at(&w), want);
    // Off the edge, it paints what lies on the lattice.
    let mut w = World::new(6, 6);
    w.stamp_polyhex(&Placed::new(Polyhex::Bar, 0, false, 2, (0, 0)), Material::Water);
    w.settle();
    assert!(w.count(Material::Water) > 0 && w.count(Material::Water) < 76);
}

#[test]
fn lattice_axial_round_trips_and_measures_steps() {
    for y in -5..5 {
        for x in -5..5 {
            let (q, r) = to_axial(x, y);
            assert_eq!(from_axial(q, r), (x, y));
            for d in Dir::ALL {
                assert_eq!(hex_distance((q, r), to_axial(neighbor(x, y, d).0, neighbor(x, y, d).1)), 1);
            }
        }
    }
}

#[test]
fn brush_paints_slate_and_erases_it() {
    let mut w = World::new(4, 4);
    w.paint(1, 1, Material::Slate);
    w.paint(1, 1, Material::Sand);
    w.paint(1, 1, Material::Water);
    assert_eq!(w.material(1, 1), Material::Slate, "neither sand nor water replaces slate");
    w.paint(1, 1, Material::Vacuum);
    assert_eq!(w.material(1, 1), Material::Vacuum, "unlike bedrock, slate erases");
}

#[test]
fn brush_cannot_erase_bedrock() {
    let mut w = World::new(4, 4);
    w.paint(1, 1, Material::Bedrock);
    w.paint(1, 1, Material::Vacuum);
    w.stamp(1.0, 1.0, 3.0, Material::Vacuum);
    w.settle();
    assert_eq!(w.material(1, 1), Material::Bedrock);
}

#[test]
fn brush_stamp_covers_a_disc_of_centres() {
    let mut w = World::new(9, 9);
    w.stamp(4.0, 4.0, 1.2, Material::Sand);
    w.settle();
    // Even column 4: (4,3), (4,4), (4,5); odd columns 3 and 5 sit half a cell lower: rows 3 and 4.
    assert_eq!(sand_at(&w), vec![(3, 3), (4, 3), (5, 3), (3, 4), (4, 4), (5, 4), (4, 5)]);
}

#[test]
fn brush_leaves_cells_engaged_in_a_contract_alone() {
    let mut w = World::new(3, 4);
    w.paint(1, 0, Material::Sand);
    w.step(); // the grain offers
    let (x, y) = neighbor(1, 0, w.cell(1, 0).offer.expect("an offer"));
    w.paint(1, 0, Material::Vacuum);
    assert_eq!(w.material(1, 0), Material::Sand, "an offer out");
    w.step(); // accepted
    w.paint(x, y, Material::Vacuum);
    w.paint(1, 0, Material::Vacuum);
    assert_eq!((w.material(x, y), w.material(1, 0)), (Material::Sand, Material::Sand), "in transport");
    w.step(); // resolved: the origin is left vacuum and nothing is pending there
    w.paint(1, 0, Material::Sand);
    assert_eq!((w.material(1, 0), w.count(Material::Sand)), (Material::Sand, 2));
}

#[test]
fn brush_keeps_the_cells_phase() {
    let mut w = World::new(4, 4);
    w.step();
    w.step();
    w.paint(1, 1, Material::Sand);
    assert_eq!(w.phase(1, 1), 2);
    assert!(w.uniform());
}

// Encoding

#[test]
fn encoding_state_round_trips() {
    let velocities = [Velocity::ZERO, Velocity { x: -300, y: 32767 }, Velocity { x: i16::MIN, y: -1 }];
    for material in Material::ALL {
        for velocity in velocities {
            for offer in [None, Some(Dir::Up), Some(Dir::UpLeft)] {
                for accept in [None, Some(Dir::Down), Some(Dir::UpRight)] {
                    for (reject, delays) in [(0, false), (1, true), (0b101010, false), (63, true)] {
                        for (request, gives) in [(None, false), (Some(Dir::DownLeft), true), (Some(Dir::Up), false)] {
                            for (wait, held) in [(None, false), (Some(Dir::Down), true), (Some(Dir::UpLeft), false)] {
                                let wait = if accept.is_some() { None } else { wait };
                                let s = State {
                                    material,
                                    velocity,
                                    offer,
                                    accept,
                                    reject,
                                    request,
                                    gives,
                                    wait,
                                    held,
                                    delays,
                                };
                                assert_eq!(State::decode(s.encode(), s.velocity.encode()), s);
                                assert!(s.encode() < 1 << 22, "22 bits");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn encoding_a_cell_keeps_words_per_phase_parity() {
    // The state of phase p goes in word p % 2, tagged with p, and its velocity in word 2 + p % 2,
    // so the words a neighbor at p reads stay put until p + 2.
    let mut w = World::new(3, 3);
    w.paint(1, 0, Material::Bedrock);
    const { assert!(STATE_MASK == (1 << 22) - 1 && PHASE_MASK == (1 << 10) - 1 && WORDS == 4) };
    w.step();
    let words = &w.words()[WORDS..2 * WORDS];
    assert_eq!((words[0] >> 22, words[1] >> 22), (0, 1));
    assert_eq!(State::decode(words[0] & STATE_MASK, words[2]), State::BEDROCK);
    assert_eq!((w.kept(1, 0), w.cell(1, 0)), (State::BEDROCK, State::BEDROCK));
}

#[test]
fn encoding_the_phase_wraps() {
    let mut w = World::new(3, 3);
    for _ in 0..PHASE_MASK + 3 {
        w.step();
    }
    assert!(w.uniform());
    assert_eq!(w.phase(1, 1), 2);
}

// The update's stages, one cell at a time

const DOWN: Velocity = Velocity::DOWN;
/// Falling fast: a magnitude near the ceiling, so its direction holds firmly.
const FALLING: Velocity = Velocity { x: 0, y: 1000 };

fn sand(velocity: Velocity) -> State {
    State { velocity, ..State::holding(Material::Sand) }
}

fn offering(d: Dir, velocity: Velocity) -> State {
    State { offer: Some(d), ..sand(velocity) }
}

/// What a cell sees: vacuum all around, except the given neighbors.
fn around(with: &[(Dir, State)]) -> [State; 6] {
    let mut out = [State::VACUUM; 6];
    for &(d, s) in with {
        out[d as usize] = s;
    }
    out
}

/// How often, over many phases, a cell's update offers toward each direction (and nowhere, last),
/// in phases it proposes an offer (requests off).
fn proposals(me: State, seen: [State; 6], physics: &Physics) -> [u32; 7] {
    let physics = &Physics { request_odds: 0, ..*physics };
    let mut out = [0; 7];
    for phase in 0..4000 {
        let s = next(me, State::AIR, seen, 5, 5, phase, physics);
        out[s.offer.map_or(6, |d| d as usize)] += 1;
    }
    out
}

#[test]
fn propose_a_new_particle_intends_to_move_down() {
    assert_eq!((State::AIR.velocity, State::holding(Material::Sand).velocity), (DOWN, DOWN));
    assert_eq!((State::VACUUM.velocity, State::BEDROCK.velocity), (Velocity::ZERO, Velocity::ZERO));
}

#[test]
fn propose_follows_velocity() {
    // Straight down is favored; the lower diagonals less; against the velocity, all but never.
    let counts = proposals(sand(FALLING), around(&[]), &Physics::default());
    let down = counts[Dir::Down as usize];
    let diagonals = counts[Dir::DownLeft as usize] + counts[Dir::DownRight as usize];
    let upward = counts[Dir::Up as usize] + counts[Dir::UpLeft as usize] + counts[Dir::UpRight as usize];
    assert!(down > diagonals && diagonals > 0, "{counts:?}");
    assert!(upward <= 4 && counts[6] == 0, "{counts:?}");
    // A sideways velocity leans the other way.
    let counts = proposals(sand(Velocity { x: 1000, y: 0 }), around(&[]), &Physics::default());
    assert!(counts[Dir::UpRight as usize] > 0 && counts[Dir::DownRight as usize] > 0, "{counts:?}");
    // Up and down are at right angles to it: rare. The left diagonals are against it: never.
    assert!(counts[Dir::Up as usize] + counts[Dir::Down as usize] <= 40, "{counts:?}");
    assert_eq!(counts[Dir::UpLeft as usize] + counts[Dir::DownLeft as usize], 0, "{counts:?}");
}

#[test]
fn propose_excludes_bedrock_and_prefers_air_to_sand() {
    let seen = around(&[(Dir::Down, State::BEDROCK), (Dir::DownLeft, sand(DOWN)), (Dir::DownRight, State::AIR)]);
    let counts = proposals(sand(DOWN), seen, &Physics::default());
    assert_eq!(counts[Dir::Down as usize], 0, "{counts:?}");
    assert!(counts[Dir::DownRight as usize] > 8 * counts[Dir::DownLeft as usize], "{counts:?}");
    assert!(counts[Dir::DownLeft as usize] > 0, "sand into sand is unlikely, not excluded: {counts:?}");
}

#[test]
fn propose_nothing_where_nothing_is_compatible() {
    let walled = [State::BEDROCK; 6];
    assert_eq!(proposals(sand(DOWN), walled, &Physics::default())[6], 4000);
    // Nothing offers into slate; bedrock and vacuum offer nowhere.
    assert_eq!(proposals(State::AIR, [State::holding(Material::Slate); 6], &Physics::default())[6], 4000);
    assert_eq!(proposals(State::BEDROCK, [State::VACUUM; 6], &Physics::default())[6], 4000);
    assert_eq!(proposals(State::VACUUM, [State::VACUUM; 6], &Physics::default())[6], 4000);
}

#[test]
fn propose_air_and_sand_offer_into_vacuum() {
    let mut below = [State::BEDROCK; 6];
    below[Dir::Down as usize] = State::VACUUM;
    assert_eq!(proposals(State::AIR, below, &Physics::default())[Dir::Down as usize], 4000);
    assert_eq!(proposals(sand(DOWN), below, &Physics::default())[Dir::Down as usize], 4000);
}

#[test]
fn propose_into_other_particles_weighted_air_then_water_then_sand() {
    // Below: air to one side, water straight down, sand to the other: all may be offered into, by
    // their weight multipliers (and how well each lines up with the velocity).
    let p = Physics::default();
    let seen = [State::BEDROCK, State::BEDROCK, State::AIR, sand(DOWN), State::holding(Material::Sand), State::BEDROCK];
    let n = proposals(sand(DOWN), seen, &p);
    assert!(n[Dir::DownRight as usize] > 8 * n[Dir::DownLeft as usize] && n[Dir::DownLeft as usize] > 0, "{n:?}");
    let seen =
        [State::BEDROCK, State::BEDROCK, State::AIR, State::BEDROCK, State::holding(Material::Water), State::BEDROCK];
    let n = proposals(sand(DOWN), seen, &p);
    assert!(n[Dir::DownRight as usize] > n[Dir::DownLeft as usize] && n[Dir::DownLeft as usize] > 0, "{n:?}");
}

#[test]
fn propose_a_committed_particle_proposes_nothing_new() {
    // My offer is out, being evaluated: I neither offer again nor accept an offer into me; I keep
    // the one offer into me on the hook.
    let me = offering(Dir::Down, DOWN);
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    for phase in 0..50 {
        let s = next(me, State::AIR, seen, 2, 2, phase, &Physics::default());
        let waited = State { wait: Some(Dir::Up), ..sand(DOWN) };
        assert_eq!(s, waited, "the offer is cleared from the published state; the particle stays");
    }
}

#[test]
fn evaluate_vacuum_accepts_one_offer() {
    let seen = around(&[
        (Dir::Up, offering(Dir::Down, DOWN)),
        (Dir::UpLeft, offering(Dir::DownRight, DOWN)),
        (Dir::UpRight, offering(Dir::DownLeft, DOWN)),
    ]);
    let mut accepted = [0; 6];
    for phase in 0..3000 {
        let s = next(State::VACUUM, State::AIR, seen, 2, 2, phase, &Physics::default());
        assert_eq!(s.material, Material::Sand);
        accepted[s.accept.expect("one accepted") as usize] += 1;
    }
    // Biased by the offering particles' velocity: straight down is the steadiest.
    assert!(accepted[Dir::Up as usize] > accepted[Dir::UpLeft as usize], "{accepted:?}");
    assert!(accepted[Dir::UpLeft as usize] > 0 && accepted[Dir::UpRight as usize] > 0, "{accepted:?}");
}

#[test]
fn evaluate_vacuum_is_filled_and_favors_the_heavier() {
    let air_offering = State { offer: Some(Dir::UpRight), ..State::AIR };
    let seen = [
        State::VACUUM,
        State::VACUUM,
        State::VACUUM,
        State::VACUUM,
        offering(Dir::UpRight, DOWN), // sand below-left, offering up into me: against its velocity
        air_offering,
    ];
    // Neither offer points along its velocity, so both weigh the minimum; still one is accepted.
    let s = next(State::VACUUM, State::AIR, seen, 2, 2, 0, &Physics::default());
    assert!(s.accept.is_some(), "{s:?}");
    // From above, sand outweighs air.
    let seen = around(&[
        (Dir::Up, offering(Dir::Down, FALLING)),
        (Dir::UpLeft, State { offer: Some(Dir::DownRight), ..State::AIR }),
    ]);
    let mut sand_won = 0;
    for phase in 0..2000 {
        let s = next(State::VACUUM, State::AIR, seen, 2, 2, phase, &Physics::default());
        sand_won += (s.material == Material::Sand) as u32;
    }
    assert!(sand_won > 1500, "{sand_won}");
}

#[test]
fn evaluate_sand_rejects_every_offer() {
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(sand(DOWN), State::AIR, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Sand, None));
}

#[test]
fn evaluate_water_rejects_every_offer() {
    // A cell holding a substantial particle has no capacity for another.
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(State::holding(Material::Water), State::AIR, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Water, None));
}

#[test]
fn evaluate_air_gives_way_to_sand_but_not_to_air() {
    // Air is insubstantial: sand transfers in and the air ceases to exist. Air can't take air.
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(State::AIR, State::AIR, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Sand, Some(Dir::Up)));
    let seen = around(&[(Dir::Up, State { offer: Some(Dir::Down), ..State::AIR })]);
    let s = next(State::AIR, State::AIR, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Air, None));
}

#[test]
fn evaluate_air_tied_up_in_its_own_offer_waits_on_sand() {
    // Its air is in another castle: with its own offer out, its capacity is tied up, so it can't
    // accept the sand. The air it would spawn on leaving still takes sand, so it keeps the sand on
    // the hook: wait.
    let me = State { offer: Some(Dir::DownLeft), ..State::AIR };
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(me, State::AIR, seen, 2, 2, 1, &Physics::default());
    assert_eq!((s.material, s.accept, s.wait, s.reject), (Material::Air, None, Some(Dir::Up), 0));
}

#[test]
fn resolve_an_offer_with_no_verdict_yet_stands() {
    // The target names me in neither its acceptance nor its rejections: my offer stands, its
    // particle still committed, and I propose nothing new.
    let kept = offering(Dir::Down, DOWN);
    let seen = around(&[(Dir::Down, State { accept: Some(Dir::UpLeft), ..State::VACUUM })]);
    let s = next(sand(DOWN), kept, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.velocity, s.offer), (Material::Sand, DOWN, Some(Dir::Down)));
}

#[test]
fn resolve_accepted_air_spawns_a_new_air() {
    // Air offered into vacuum, accepted: it transfers, and the origin spawns itself a fresh air.
    let kept = State { offer: Some(Dir::Down), velocity: Velocity { x: 100, y: 256 }, ..State::AIR };
    let seen = around(&[(Dir::Down, State { accept: Some(Dir::Up), ..State::AIR })]);
    let s = next(State { offer: None, ..kept }, kept, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.velocity), (Material::Air, DOWN));
}

#[test]
fn evaluate_a_cell_holding_a_particle_entertains_no_offer_of_one() {
    // The capacity limit: one particle per cell. A cell holding nothing entertains any offer; one
    // holding air, which is insubstantial, an offer of a substantial particle; any other, none.
    let p = Physics::default();
    for holding in Material::ALL {
        for offered in [Material::Air, Material::Water, Material::Sand] {
            let room = holding == Material::Vacuum || (holding == Material::Air && offered != Material::Air);
            assert_eq!(p.entertains(offered, holding, false), room, "{offered:?} into {holding:?}");
        }
    }
}

#[test]
fn gravity_is_an_impulse_on_each_move_turning_velocity_down() {
    let p = Physics::default();
    // A particle intending to move right that moves turns toward down, gaining magnitude.
    let v = Velocity { x: 256, y: 0 };
    let s = next(State::VACUUM, State::AIR, around(&[(Dir::UpLeft, offering(Dir::DownRight, v))]), 2, 2, 0, &p);
    let impulse = (p.gravity * p.mass(Material::Sand)) as i32;
    assert_eq!(s.velocity, p.impelled(v, 0, impulse));
    assert!(s.velocity.y > 0 && s.velocity.x > 0, "{:?}", s.velocity);
    let len = |v: Velocity| ((v.x as f64).powi(2) + (v.y as f64).powi(2)).sqrt();
    assert!(len(s.velocity) > 256.0, "{:?}", s.velocity);
    // Already pointing down, it stays down, and speeds up.
    let down = p.moved(Material::Sand, DOWN);
    assert!(down.x == 0 && down.y > DOWN.y, "{down:?}");
    // Air is lighter: the same move turns it less.
    let (air, sand) = (p.moved(Material::Air, v), p.moved(Material::Sand, v));
    assert!((air.y as i32 * sand.x as i32) < (sand.y as i32 * air.x as i32), "{air:?} {sand:?}");
}

#[test]
fn velocity_magnitude_approaches_the_ceiling_and_never_passes_it() {
    let p = Physics::default();
    let mut v = DOWN;
    let len = |v: Velocity| ((v.x as f64).powi(2) + (v.y as f64).powi(2)).sqrt();
    let mut last = len(v);
    for _ in 0..200 {
        v = p.moved(Material::Sand, v);
        assert!(len(v) >= last && len(v) <= p.ceiling as f64, "{v:?}");
        last = len(v);
    }
    assert!(last > 0.9 * p.ceiling as f64, "{v:?}");
    // Intending east hard, one impulse south barely turns it; many turn it south.
    let east = Velocity { x: 1000, y: 0 };
    let once = p.impelled(east, 0, 256);
    assert!(once.x > 3 * once.y, "{once:?}");
    let mut v = east;
    for _ in 0..20 {
        v = p.impelled(v, 0, 256);
    }
    assert!(v.y > 3 * v.x, "{v:?}");
}

#[test]
fn resolve_accepted_into_vacuum_the_origin_is_left_vacuum() {
    let kept = offering(Dir::Down, DOWN);
    let seen = around(&[(Dir::Down, State { accept: Some(Dir::Up), ..sand(DOWN) })]);
    let s = next(sand(DOWN), kept, seen, 2, 2, 0, &Physics::default());
    assert_eq!(s.material, Material::Vacuum);
}

#[test]
fn resolve_rejected_the_origin_keeps_its_particle_and_is_deflected() {
    // The neighbor below accepted someone else; mine was rejected. My particle stays, its velocity
    // turned a little away from below, to the side it already leaned (right). I propose again.
    let p = Physics::default();
    let v = Velocity { x: 100, y: 256 };
    let kept = offering(Dir::Down, v);
    let seen = around(&[(Dir::Down, State { accept: Some(Dir::UpLeft), reject: 1 << Dir::Up as u8, ..sand(DOWN) })]);
    let s = next(sand(v), kept, seen, 2, 2, 0, &p);
    assert_eq!(s.material, Material::Sand);
    assert_eq!(s.velocity, deflect(&p, Material::Sand, v, Dir::Down, 0));
    assert!(s.velocity.x > v.x, "{:?}", s.velocity);
    assert!(s.offer.is_some());
}

/// A particle of `m` with velocity `v`, after the deflection effect of a rejection by the cell
/// toward `d`.
fn deflect(p: &Physics, m: Material, v: Velocity, d: Dir, bits: u32) -> Velocity {
    let mut s = State { velocity: v, ..State::holding(m) };
    Effect::Deflect { from: d, bits }.apply(&mut s, p);
    s.velocity
}

#[test]
fn contract_terms_pair_each_verdict_with_an_effect_on_each_end() {
    let offer = Offer { toward: Dir::Down };
    let origin = offering(Dir::Down, DOWN);
    assert_eq!(offer.terms(Verdict::Accepted, origin, 7), (Effect::Release, Effect::Receive { from: Dir::Up, origin }));
    // Air is insubstantial: accepted, its origin spawns a new one.
    let air = State { offer: Some(Dir::Down), ..State::AIR };
    assert_eq!(offer.terms(Verdict::Accepted, air, 7), (Effect::Spawn, Effect::Receive { from: Dir::Up, origin: air }));
    assert_eq!(offer.terms(Verdict::Rejected, origin, 7), (Effect::Deflect { from: Dir::Down, bits: 7 }, Effect::None));
    // The origin reads the verdict from the target: accepted when its acceptance names the origin,
    // rejected when its rejections do, and no verdict yet otherwise.
    assert_eq!(offer.verdict(State { accept: Some(Dir::Up), ..State::AIR }), Some(Verdict::Accepted));
    assert_eq!(offer.verdict(State { reject: 1 << Dir::Up as u8, ..State::AIR }), Some(Verdict::Rejected));
    assert_eq!(offer.verdict(State { accept: Some(Dir::UpLeft), ..State::AIR }), None);
    assert_eq!(offer.verdict(State::VACUUM), None);
}

#[test]
fn deflection_turns_away_to_the_side_it_leans_or_the_hash_picks() {
    let p = Physics::default();
    // Leaning right, a rejection below turns it further right, whatever the bits.
    let v = Velocity { x: 10, y: 256 };
    for bits in [0, 1] {
        assert!(deflect(&p, Material::Water, v, Dir::Down, bits).x > 10);
    }
    // Dead on, the bits pick the side.
    let (a, b) = (deflect(&p, Material::Water, DOWN, Dir::Down, 0), deflect(&p, Material::Water, DOWN, Dir::Down, 1));
    assert!(a.x * b.x < 0, "{a:?} {b:?}");
    // Water deflects more than sand; a material with no deflection keeps its velocity.
    assert!(
        deflect(&p, Material::Water, DOWN, Dir::Down, 1).x.abs()
            > deflect(&p, Material::Sand, DOWN, Dir::Down, 1).x.abs()
    );
    let mut none = p;
    none.of_mut(Material::Sand).deflect = 0;
    assert_eq!(deflect(&none, Material::Sand, v, Dir::Down, 1), v);
    // Repeated rejections keep turning it, toward sideways.
    let mut w = DOWN;
    for _ in 0..20 {
        w = deflect(&p, Material::Water, w, Dir::Down, 1);
    }
    assert!(w.x.abs() >= w.y.abs(), "{w:?}");
}

// Contracts across the lattice

fn world(w: i32, h: i32, sand_at: &[(i32, i32)]) -> World {
    let mut world = World::new(w, h);
    for &(x, y) in sand_at {
        world.paint(x, y, Material::Sand);
    }
    world
}

#[test]
fn contract_offer_evaluate_resolve_takes_three_phases() {
    let mut w = world(5, 5, &[(2, 0)]);
    // A wall of bedrock everywhere but below, so the grain's one compatible neighbor is (2, 1).
    for (x, y) in [(1, 0), (3, 0), (1, 1), (3, 1)] {
        w.paint(x, y, Material::Bedrock);
    }
    // Its first phase to offer: offers are offset, cell by cell.
    while w.cell(2, 0).offer.is_none() {
        w.step(); // propose
    }
    assert_eq!(w.cell(2, 0).offer, Some(Dir::Down), "{}", w.ascii());
    w.step(); // evaluate
    assert_eq!((w.cell(2, 1).material, w.cell(2, 1).accept), (Material::Sand, Some(Dir::Up)));
    assert_eq!(w.material(2, 0), Material::Sand, "the origin still holds it until it resolves");
    assert_eq!(w.count(Material::Sand), 1);
    w.step(); // resolve
    assert_eq!(w.material(2, 0), Material::Vacuum);
}

#[test]
fn contract_a_receiver_proposes_onward_in_the_same_update() {
    let mut w = world(3, 6, &[(1, 0)]);
    w.paint(0, 0, Material::Bedrock);
    w.paint(2, 0, Material::Bedrock);
    w.step();
    w.step();
    let s = w.cell(1, 1);
    assert!(s.accept.is_some() && s.offer.is_some(), "{s:?}");
}

// Movement, on whole lattices

/// Mean row of the given material: higher is lower down.
fn mean_row(w: &World, m: Material) -> f64 {
    let rows: Vec<i32> = (0..w.height())
        .flat_map(|y| (0..w.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| w.material(x, y) == m)
        .map(|(_, y)| y)
        .collect();
    rows.iter().sum::<i32>() as f64 / rows.len() as f64
}

fn packed(w: i32, h: i32) -> World {
    let mut world = World::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let m = if hash(x, y, 0, 41) & 1 == 1 { Material::Sand } else { Material::Air };
            world.paint(x, y, m);
        }
    }
    world
}

fn materials(w: &World) -> Vec<Material> {
    (0..w.height()).flat_map(|y| (0..w.width()).map(move |x| (x, y))).map(|(x, y)| w.material(x, y)).collect()
}

#[test]
fn movement_sand_settles_through_a_packed_lattice_of_air() {
    // Air is insubstantial, so sand transfers into it: the sand sinks and the air ends up on top.
    let mut w = packed(12, 12);
    let (before, sand) = (mean_row(&w, Material::Sand), w.count(Material::Sand));
    for _ in 0..3000 {
        w.step();
    }
    let (after, air_on_top) =
        (mean_row(&w, Material::Sand), (0..4).all(|y| (0..12).all(|x| w.material(x, y) == Material::Air)));
    measure(
        "movement_sand_settles_through_a_packed_lattice_of_air",
        after > before + 2.5 && air_on_top,
        format!("sand's mean row {before:.1} -> {after:.1}; air on top: {air_on_top}"),
    );
    assert_eq!(w.count(Material::Sand), sand);
}

#[test]
fn movement_air_fills_a_vacuum_cell_and_leaves_none_behind() {
    // A lattice of air with one cell of vacuum: air above offers into it, and spawns itself anew.
    let mut w = World::new(12, 12);
    w.stamp(6.0, 6.0, 20.0, Material::Air);
    w.settle();
    w.paint(6, 6, Material::Vacuum);
    for _ in 0..20 {
        w.step();
    }
    let left = w.count(Material::Vacuum);
    measure("movement_air_fills_a_vacuum_cell_and_leaves_none_behind", left == 0, format!("{left} vacuum left"));
}

#[test]
fn movement_a_grain_reaches_the_floor() {
    let mut w = world(9, 20, &[(4, 0)]);
    for _ in 0..400 {
        w.step();
    }
    let (x, y) =
        (0..20).flat_map(|y| (0..9).map(move |x| (x, y))).find(|&(x, y)| w.material(x, y) == Material::Sand).unwrap();
    measure("movement_a_grain_reaches_the_floor", y >= 18, format!("grain at ({x}, {y})"));
}

#[test]
fn movement_a_heap_holds_its_slope_and_nearly_stills() {
    let mut w = World::new(40, 20);
    for p in 0..3000u32 {
        if p % 12 == 0 && p < 1800 {
            w.stamp(20.0, 1.0, 0.8, Material::Sand);
            w.settle();
        }
        w.step();
    }
    let before = materials(&w);
    for _ in 0..50 {
        w.step();
    }
    // A grain now and then still rolls down the face (v01.06: 12 cells changed in 50 phases).
    let changed = materials(&w).iter().zip(&before).filter(|(a, b)| a != b).count();
    // A heap, not a layer: the middle column stands above the edges. (Sand's small deflection
    // lowered it from 6 rows of rise to 4 in v01.05; velocity's weighting keeps 4 in v01.06.)
    let top = |x: i32| (0..20).find(|&y| w.material(x, y) == Material::Sand).unwrap_or(20);
    let rise = top(5) - top(20);
    measure(
        "movement_a_heap_holds_its_slope_and_nearly_stills",
        changed <= 24 && rise > 3,
        format!("{changed} cells changed in 50 phases; rise {rise}"),
    );
}

// Slate

#[test]
fn propose_nothing_offers_into_slate() {
    let slate = State::holding(Material::Slate);
    // Vacuum only straight up, straight against the velocity: sand, heavy, never offers there, and
    // so proposes nothing. Slate is never offered into.
    let seen = [State::VACUUM, slate, slate, slate, slate, slate];
    let p = Physics::default();
    let n = proposals(sand(FALLING), seen, &p);
    assert_eq!(n[6], 4000, "sand proposes nothing: {n:?}");
    let n = proposals(State::holding(Material::Water), seen, &p);
    assert_eq!(n[Dir::Up as usize] + n[6], 4000, "water offers only up, if at all: {n:?}");
}

#[test]
fn movement_slate_holds_sand_up() {
    // A slate shelf across the middle: sand poured above it stays above it.
    let mut w = World::new(20, 20);
    for x in 0..20 {
        w.paint(x, 10, Material::Slate);
    }
    w.stamp(10.0, 4.0, 2.5, Material::Sand);
    w.settle();
    let grains = w.count(Material::Sand);
    for _ in 0..800 {
        w.step();
    }
    let below =
        (11..20).flat_map(|y| (0..20).map(move |x| (x, y))).filter(|&(x, y)| w.material(x, y) == Material::Sand);
    let below = below.count();
    measure("movement_slate_holds_sand_up", below == 0, format!("{below} grains below the shelf"));
    assert_eq!((w.count(Material::Sand), w.count(Material::Slate)), (grains, 20));
}

// Water

fn water(velocity: Velocity) -> State {
    State { velocity, ..State::holding(Material::Water) }
}

#[test]
fn propose_water_still_prefers_down() {
    let n = proposals(water(FALLING), [State::VACUUM; 6], &Physics::default());
    assert!(
        n[Dir::Down as usize] > n[Dir::DownLeft as usize] && n[Dir::DownLeft as usize] > n[Dir::UpLeft as usize] * 4,
        "{n:?}"
    );
}

#[test]
fn evaluate_water_rejects_sand_nothing_is_swapped_or_displaced() {
    // Sand may offer into water (its intent), but a cell holding a particle rejects every offer of one.
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(water(DOWN), State::AIR, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Water, None));
    assert!(Physics::default().offers_to(Material::Sand, Material::Water));
}

#[test]
fn movement_sand_rests_on_water_and_water_never_climbs() {
    // A pool of water under a layer of sand: the sand can't swap with or displace the water, so
    // the water stays where it is.
    let mut w = World::new(16, 16);
    for x in 0..16 {
        for y in 6..10 {
            w.paint(x, y, Material::Sand);
        }
        for y in 10..16 {
            w.paint(x, y, Material::Water);
        }
    }
    let water_top = |w: &World| (0..16).find(|&y| (0..16).any(|x| w.material(x, y) == Material::Water)).unwrap();
    let mut highest = 10;
    for _ in 0..600 {
        w.step();
        highest = highest.min(water_top(&w));
    }
    measure(
        "movement_sand_rests_on_water_and_water_never_climbs",
        highest == 10,
        format!("water's top reached row {highest}"),
    );
}

#[test]
fn movement_air_spreads_to_fill_vacuum() {
    // A cloud of air in empty space: each air offered into vacuum and accepted spawns a new one, so
    // the air fills the space, from the floor up.
    let mut w = World::new(16, 16);
    w.stamp(8.0, 4.0, 3.0, Material::Air);
    w.settle();
    for _ in 0..600 {
        w.step();
    }
    let (left, floor) =
        (w.count(Material::Vacuum), (8..16).all(|y| (0..16).all(|x| w.material(x, y) == Material::Air)));
    measure(
        "movement_air_spreads_to_fill_vacuum",
        left <= 8 && floor,
        format!("{left} vacuum left; lower half all air: {floor}"),
    );
}

#[test]
fn movement_water_seeks_its_level_where_sand_heaps() {
    // The same pour, in sand and in water: deflection on rejection spreads water into a layer, while
    // sand, deflecting little, stands in a heap.
    let pour = |m: Material| {
        let mut w = World::new(40, 20);
        for p in 0..5000u32 {
            if p % 12 == 0 && p < 1800 {
                w.stamp(20.0, 1.0, 0.8, m);
                w.settle();
            }
            w.step();
        }
        w
    };
    let w = pour(Material::Water);
    let depth: Vec<usize> = (0..40).map(|x| (0..20).filter(|&y| w.material(x, y) == Material::Water).count()).collect();
    let (min, max) = (depth.iter().min().unwrap(), depth.iter().max().unwrap());
    let s = pour(Material::Sand);
    // (v01.06: the heap is steep-sided, so its rise is measured out at the edge, column 2.)
    let top = |x: i32| (0..20).find(|&y| s.material(x, y) == Material::Sand).unwrap_or(20);
    let rise = top(2) - top(20);
    measure(
        "movement_water_seeks_its_level_where_sand_heaps",
        max - min <= 5 && rise > 3,
        format!("water depths {min}..={max}; sand's rise {rise}"),
    );
}

// Requests

/// Physics where every proposal is a request.
fn always_requesting() -> Physics {
    Physics { request_odds: 1, ..Physics::default() }
}

#[test]
fn propose_a_request_one_phase_in_request_odds() {
    // Air with sand all around: it offers or requests; requests come about one phase in six.
    let (mut offers, mut requests) = (0, 0);
    for phase in 0..6000 {
        let s = next(State::AIR, State::VACUUM, [sand(DOWN); 6], 5, 5, phase, &Physics::default());
        offers += s.offer.is_some() as u32;
        requests += s.request.is_some() as u32;
    }
    assert!((800..1200).contains(&requests), "{requests} requests, {offers} offers");
    assert_eq!(offers + requests, 6000, "air offers into sand, unlikely but not excluded");
}

#[test]
fn propose_a_request_asks_the_neighbor_whose_velocity_points_here() {
    // Sand falling above, sand falling below: the one above points here.
    let seen = around(&[(Dir::Up, sand(FALLING)), (Dir::Down, sand(FALLING)), (Dir::DownLeft, State::BEDROCK)]);
    let mut counts = [0; 7];
    for phase in 0..2000 {
        let s = next(State::VACUUM, State::VACUUM, seen, 5, 5, phase, &always_requesting());
        counts[s.request.map_or(6, |d| d as usize)] += 1;
    }
    assert!(counts[Dir::Up as usize] > 1900, "{counts:?}");
    assert_eq!(counts[Dir::DownLeft as usize], 0, "bedrock has nothing to give: {counts:?}");
}

#[test]
fn propose_no_request_without_room() {
    // Sand has no room for another particle; air has none for air.
    let s = next(sand(DOWN), State::VACUUM, [sand(DOWN); 6], 5, 5, 0, &always_requesting());
    assert_eq!((s.offer, s.request), (None, None));
    let s = next(State::AIR, State::VACUUM, [State::AIR; 6], 5, 5, 0, &always_requesting());
    assert_eq!((s.offer, s.request), (None, None));
}

#[test]
fn evaluate_a_request_is_accepted_and_the_particle_given() {
    // Vacuum below requests my sand: I accept, still holding it, committed to the transfer.
    let seen = around(&[(Dir::Down, State { request: Some(Dir::Up), ..State::VACUUM })]);
    let s = next(sand(DOWN), State::VACUUM, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept, s.gives), (Material::Sand, Some(Dir::Down), true));
    assert_eq!((s.offer, s.request), (None, None), "a given particle proposes nothing");
    assert_eq!(s.counts_as(), Material::Sand, "the giver counts it until it resolves");
}

#[test]
fn evaluate_a_tied_up_particle_rejects_a_request() {
    let seen = around(&[(Dir::Down, State { request: Some(Dir::Up), ..State::VACUUM })]);
    let s = next(offering(Dir::DownLeft, DOWN), State::VACUUM, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.accept, s.reject), (None, 1 << Dir::Down as u8));
}

#[test]
fn evaluate_capacity_tied_up_in_a_request_waits_on_one_offer() {
    // A request is a commitment too: the capacity it reserves frees if it's rejected, so one offer
    // waits for it, and the rest are rejected.
    let me = State { request: Some(Dir::Down), ..State::VACUUM };
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN)), (Dir::UpLeft, offering(Dir::DownRight, DOWN))]);
    let s = next(me, State::VACUUM, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept), (Material::Vacuum, None));
    let w = s.wait.expect("one offer waits");
    assert_eq!(s.reject, (1 << Dir::Up as u8 | 1 << Dir::UpLeft as u8) & !(1 << w as u8));
}

// Wait: the third verdict

#[test]
fn evaluate_a_committed_resource_waits_on_one_offer_and_rejects_the_rest() {
    // My sand is offered away below; three neighbors offer sand into me. I can accept none of them
    // now, but the capacity my offer may free can take one: it waits, the others are rejected.
    let mut waited = [0; 6];
    for phase in 0..300 {
        let seen = around(&[
            (Dir::Up, offering(Dir::Down, FALLING)),
            (Dir::UpLeft, offering(Dir::DownRight, FALLING)),
            (Dir::UpRight, offering(Dir::DownLeft, FALLING)),
        ]);
        let s = next(offering(Dir::Down, DOWN), State::VACUUM, seen, 2, 2, phase, &Physics::default());
        assert_eq!((s.material, s.accept, s.offer), (Material::Sand, None, None), "proposes nothing new");
        let w = s.wait.expect("one offer waits");
        let all = 1 << Dir::Up as u8 | 1 << Dir::UpLeft as u8 | 1 << Dir::UpRight as u8;
        assert_eq!(s.reject, all & !(1 << w as u8));
        waited[w as usize] += 1;
    }
    // Selected as evaluate selects: the move that lines up with its velocity is favored.
    assert!(waited[Dir::Up as usize] > waited[Dir::UpLeft as usize] + waited[Dir::UpRight as usize], "{waited:?}");
}

#[test]
fn evaluate_waits_only_on_an_offer_the_freed_capacity_would_entertain() {
    // My air is offered into vacuum; leaving, it spawns a new air, which takes sand but not air.
    let me = State { offer: Some(Dir::Down), ..State::AIR };
    let air = State { offer: Some(Dir::Down), ..State::AIR };
    let s = next(me, State::AIR, around(&[(Dir::Up, air)]), 2, 2, 0, &Physics::default());
    assert_eq!((s.wait, s.reject), (None, 1 << Dir::Up as u8));
}

#[test]
fn resolve_a_waited_offer_is_held_one_phase() {
    // The target below kept my offer on the hook: it stands one more phase, held, my particle still
    // committed and its velocity unchanged. I propose nothing new.
    let kept = offering(Dir::Down, DOWN);
    let seen = around(&[(Dir::Down, State { wait: Some(Dir::Up), ..offering(Dir::DownLeft, DOWN) })]);
    let s = next(sand(DOWN), kept, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.velocity, s.offer, s.held), (Material::Sand, DOWN, Some(Dir::Down), true));
    assert_eq!(s.counts_as(), Material::Sand);
}

#[test]
fn evaluate_a_held_offer_is_not_a_new_offer() {
    let held = State { held: true, ..offering(Dir::Down, DOWN) };
    let s = next(State::VACUUM, State::VACUUM, around(&[(Dir::Up, held)]), 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept, s.wait, s.reject), (Material::Vacuum, None, None, 0));
}

#[test]
fn evaluate_the_waited_offer_is_settled_first_after_my_own_resolves() {
    let p = Physics::default();
    // Last phase I offered my sand below and kept the sand above on the hook; above now publishes
    // its offer held. Below accepted mine: I'm free, and I accept the waited sand, ahead of a fresh
    // offer from the upper left.
    let me = State { wait: Some(Dir::Up), ..sand(DOWN) };
    let kept = offering(Dir::Down, DOWN);
    let above = sand(FALLING);
    let fresh = offering(Dir::DownRight, FALLING);
    let below = State { accept: Some(Dir::Up), ..sand(DOWN) };
    let s = next(me, kept, around(&[(Dir::Up, above), (Dir::UpLeft, fresh), (Dir::Down, below)]), 2, 2, 0, &p);
    assert_eq!((s.material, s.accept), (Material::Sand, Some(Dir::Up)));
    assert_eq!(s.velocity, p.moved(Material::Sand, FALLING));
    assert_eq!(s.reject, 1 << Dir::UpLeft as u8);
    // Below rejected mine: still full, I reject the waited sand. It waited its one phase.
    let below = State { reject: 1 << Dir::Up as u8, ..sand(DOWN) };
    let s = next(me, kept, around(&[(Dir::Up, above), (Dir::Down, below)]), 2, 2, 0, &p);
    assert_eq!((s.material, s.accept, s.wait), (Material::Sand, None, None));
    assert!(s.rejected(Dir::Up));
}

#[test]
fn resolve_a_held_offer_reads_the_final_verdict() {
    let p = Physics::default();
    let me = State { held: true, ..offering(Dir::Down, DOWN) };
    let accepted = State { accept: Some(Dir::Up), ..sand(DOWN) };
    let s = next(me, sand(DOWN), around(&[(Dir::Down, accepted)]), 2, 2, 0, &p);
    assert_eq!((s.material, s.offer, s.held), (Material::Vacuum, None, false));
    let rejected = State { reject: 1 << Dir::Up as u8, ..sand(DOWN) };
    let s = next(me, sand(DOWN), around(&[(Dir::Down, rejected)]), 2, 2, 0, &p);
    assert_eq!((s.material, s.held), (Material::Sand, false));
    assert!(s.offer.is_some(), "free again, it proposes anew");
}

#[test]
fn conservation_a_waited_transfer_counts_once() {
    // A column of sand over vacuum, every cell offering down on the same beat: waits happen, and
    // every step keeps the census (debug builds check it in `step`).
    let mut w = World::new(9, 12);
    for y in 0..8 {
        w.paint(4, y, Material::Sand);
    }
    let mut waits = 0;
    for _ in 0..80 {
        w.step();
        waits += (0..12).filter(|&y| w.cell(4, y).wait.is_some()).count();
        assert_eq!(w.count(Material::Sand), 8);
    }
    assert!(waits > 0, "a falling column waits on some offers");
}

#[test]
fn evaluate_a_matched_pair_is_accepted_automatically() {
    // I request from above while above offers to me: I accept its offer.
    let me = State { request: Some(Dir::Up), ..State::VACUUM };
    let seen = around(&[(Dir::Up, offering(Dir::Down, DOWN))]);
    let s = next(me, State::VACUUM, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.material, s.accept, s.reject), (Material::Sand, Some(Dir::Up), 0));
    // And above, offering to me while I request it, gives my request no verdict of its own.
    let seen = around(&[(Dir::Down, State { request: Some(Dir::Up), ..State::VACUUM })]);
    let s = next(offering(Dir::Down, DOWN), State::VACUUM, seen, 2, 2, 0, &Physics::default());
    assert_eq!((s.accept, s.reject, s.gives), (None, 0, false));
}

#[test]
fn resolve_an_accepted_request_takes_the_particle_and_the_giver_lets_it_go() {
    let p = Physics::default();
    let kept = State { request: Some(Dir::Up), ..State::AIR };
    let giver = State { accept: Some(Dir::Down), gives: true, ..sand(DOWN) };
    let s = next(State::AIR, kept, around(&[(Dir::Up, giver)]), 2, 2, 0, &p);
    assert_eq!((s.material, s.velocity), (Material::Sand, p.moved(Material::Sand, DOWN)));
    assert_eq!(s.accept, None, "the taker counts the particle from now on");
    let s = next(giver, State::VACUUM, around(&[]), 2, 2, 0, &p);
    assert_eq!(s.counts_as(), Material::Vacuum);
    // Given air spawns a new air.
    let s =
        next(State { accept: Some(Dir::Down), gives: true, ..State::AIR }, State::VACUUM, [State::AIR; 6], 2, 2, 0, &p);
    assert_eq!(s.material, Material::Air);
}

#[test]
fn resolve_a_rejected_request_frees_the_capacity_and_one_with_no_verdict_stands() {
    let p = Physics::default();
    let kept = State { request: Some(Dir::Up), ..State::VACUUM };
    let s = next(
        State::VACUUM,
        kept,
        around(&[(Dir::Up, State { reject: 1 << Dir::Down as u8, ..sand(DOWN) })]),
        2,
        2,
        0,
        &p,
    );
    assert_eq!((s.material, s.request), (Material::Vacuum, None));
    let s = next(State::VACUUM, kept, around(&[(Dir::Up, sand(DOWN))]), 2, 2, 0, &p);
    assert_eq!(s.request, Some(Dir::Up));
}

#[test]
fn brush_offer_waits_for_air_busy_in_a_contract() {
    // Air among air is engaged most of the time; the brush's offers wait for each cell to come free,
    // so a stamp onto air covers its whole volume, as onto vacuum.
    for fill in [Material::Air, Material::Vacuum] {
        let mut w = World::new(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                w.paint(x, y, fill);
            }
        }
        for _ in 0..50 {
            w.step();
        }
        let t = Placed::new(Polyhex::Bee, 0, false, 3, (20, 20));
        w.stamp_polyhex(&t, Material::Sand);
        w.settle();
        let at_once = w.count(Material::Sand);
        for _ in 0..BRUSH_WAIT {
            w.step();
        }
        assert_eq!(w.count(Material::Sand), t.volume(), "{fill:?} (painted at once: {at_once})");
    }
}
