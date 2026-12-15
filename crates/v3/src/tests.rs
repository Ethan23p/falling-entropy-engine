use crate::packet::{Packet, World};
use crate::*;

/// The zoo's arrangement: four nodes in offset rows.
fn four() -> World {
    World::new(Physics::default())
}

#[test]
fn arrangement_offset_rows_places_every_node_one_unit_from_its_neighbors() {
    let w = World::new(Physics { arrangement: Arrangement::OffsetRows { columns: 5, rows: 4 }, ..Physics::default() });
    assert_eq!(w.nodes.len(), 20);
    for i in 0..w.nodes.len() {
        for j in w.neighbors(i) {
            let d = w.nodes[i].position.distance(w.nodes[j].position);
            assert!((d - 1.0).abs() < 1e-4, "{i}-{j}: {d}");
        }
    }
    // An inner node of offset rows has six neighbors.
    assert_eq!(w.neighbors(6).len(), 6);
}

#[test]
fn neighbors_are_adjacent_nodes_in_four() {
    let w = four();
    let sorted = |mut v: Vec<usize>| {
        v.sort();
        v
    };
    // Row 1 is offset right by half: node 2 touches 0, 1 and 3; node 3 touches 1 and 2.
    assert_eq!(sorted(w.neighbors(0)), vec![1, 2]);
    assert_eq!(sorted(w.neighbors(2)), vec![0, 1, 3]);
    assert_eq!(sorted(w.neighbors(3)), vec![1, 2]);
}

#[test]
fn arrangement_nearest_matches_the_lattice_arithmetic() {
    let physics = crate::play::physics(crate::play::PlayField::Bolt, 30, 20);
    let w = World::new(physics.clone());
    for k in 0..400u32 {
        let p = Pos::new((k as f32 * 0.754_877).fract() * 31.0 - 0.5, (k as f32 * 0.569_84).fract() * 17.5 - 0.5);
        assert_eq!(physics.arrangement.nearest(p, 3), w.nearest(p).to_vec(), "at {p:?}");
    }
}

#[test]
fn wanderers_head_every_way() {
    let n = 4000;
    let (mut sum, mut quadrants) = (Pos::new(0.0, 0.0), [0usize; 4]);
    for k in 0..n {
        let h = crate::heading(11, k, 1.0);
        sum = sum + h;
        quadrants[(h.x < 0.0) as usize * 2 + (h.y < 0.0) as usize] += 1;
    }
    assert!(sum.length() / (n as f32) < 0.05, "headings lean {sum:?}");
    assert!(quadrants.iter().all(|&q| q > n as usize / 5), "{quadrants:?}");
}

/// Four nodes inside bounds, one a phase behind, with a few packets.
fn zoo_like() -> World {
    let physics = Physics {
        arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 },
        barriers: vec![Barrier::bounds(Pos::new(-0.4, -0.4), Pos::new(1.9, 1.26), 1.0)],
        ..Physics::default()
    };
    let mut w = World::new(physics);
    for (i, phase) in [1, 0, 1, 1].into_iter().enumerate() {
        w.nodes[i].phase = phase;
    }
    for (k, &(x, y)) in [(0.2, 0.15), (0.85, 0.3), (1.2, 0.7), (0.55, 0.55), (1.4, 0.15)].iter().enumerate() {
        // At the phase its nodes give feedback at: the highest of theirs.
        let p = Packet::new(Pos::new(x, y), crate::heading(3, k as u32, w.physics.speed), 0xdeb76e);
        w.add(Packet { phase: 1, ..p });
    }
    w
}

#[test]
fn check_local_phases_sleeps_a_node_while_a_neighbor_is_behind() {
    let w = zoo_like();
    assert!(!w.node_ready(0), "node 0 waits for node 1");
    assert!(w.node_ready(1));
}

#[test]
fn order_independence_the_trace_ends_where_the_passes_do() {
    let start = zoo_like();
    let mut by_pass = start.clone();
    for _ in 0..6 {
        by_pass.pass();
    }
    let traced = crate::trace(&start, 6);
    let end = &traced.last().expect("ops").1.world;
    for (a, b) in end.nodes.iter().zip(&by_pass.nodes) {
        assert_eq!(a.phase, b.phase);
        assert_eq!(a.held, b.held);
        assert_eq!(a.feedback, b.feedback);
        assert_eq!((a.mix, a.color), (b.mix, b.color));
    }
}

#[test]
fn trace_follows_every_particle_and_runs_each_capability() {
    let start = zoo_like();
    let traced = crate::trace(&start, 3);
    let last = &traced.last().expect("ops").1;
    let mut followed: Vec<Packet> = last.particles.iter().map(|p| p.expect("none destroyed")).collect();
    let mut alive = last.world.packets();
    let key = |p: &Packet| (p.position.x.to_bits(), p.position.y.to_bits());
    followed.sort_by_key(key);
    alive.sort_by_key(key);
    assert_eq!(followed, alive, "the observer finds every packet where it is");
    for c in Capability::ALL {
        assert!(traced.iter().any(|(op, _)| op.capability == c), "{c:?} never ran");
    }
}

mod lattice {
    use crate::Pos;
    use crate::lattice::{nearest3, spot};

    fn brute(columns: u32, rows: u32, p: Pos) -> Vec<usize> {
        let mut all: Vec<usize> = (0..(columns * rows) as usize).collect();
        let d = |i: usize| {
            let o = spot(i as i64 / columns as i64, i as i64 % columns as i64) - p;
            o.dot(o)
        };
        all.sort_by(|&a, &b| d(a).total_cmp(&d(b)).then(a.cmp(&b)));
        all.truncate(3);
        all
    }

    #[test]
    fn locale_by_arithmetic_matches_a_search_of_every_node() {
        for k in 0..20_000 {
            let p = Pos::new((k as f32 * 0.618_034).fract() * 19.5, (k as f32 * 0.414_214).fract() * 15.0 * 0.866);
            assert_eq!(nearest3(20, 16, p).to_vec(), brute(20, 16, p), "at {p:?}");
        }
    }
}

mod packet {
    use crate::packet::{Packet, World};
    use crate::{Arrangement, Barrier, Physics, Polygon, Pos};

    fn physics() -> Physics {
        let (columns, rows) = (14u32, 12u32);
        let max = Pos::new(columns as f32 - 0.5, (rows - 1) as f32 * crate::ROW);
        Physics {
            arrangement: Arrangement::OffsetRows { columns, rows },
            barriers: vec![
                Barrier::bounds(Pos::new(0.0, 0.0), max, 1.0),
                Barrier::Solid(Polygon::regular(Pos::new(7.0, 5.0), 1.6, 5, 0.3, 0.9)),
            ],
            ..Physics::default()
        }
    }

    /// Packets in open space, each with its own heading at the physics' speed.
    fn seeds(physics: &Physics, n: usize) -> Vec<Packet> {
        let mut out = Vec::new();
        let mut k = 0u32;
        while out.len() < n {
            k += 1;
            let h = |s: u32| crate::render::hash(k.wrapping_mul(0x9e37_79b9) ^ s) as f32 / u32::MAX as f32;
            let p = Pos::new(0.5 + h(1) * 12.5, 0.5 + h(2) * 8.5);
            if physics.open(p) {
                let a = h(3) * std::f32::consts::TAU;
                let heading = Pos::new(a.cos(), a.sin()) * physics.speed;
                out.push(Packet::new(p, heading, 0x4fb3a9 + out.len() as u32));
            }
        }
        out
    }

    /// Every packet lives as one identical copy in each node of its locale and nowhere else, and
    /// none is lost or made in a handoff.
    #[test]
    fn conservation_every_packet_is_held_by_exactly_its_locale() {
        let mut world = World::new(physics());
        let seeded = seeds(&world.physics, 80);
        for p in &seeded {
            world.add(*p);
        }
        for pass in 0..300 {
            let packets = world.packets();
            assert_eq!(packets.len(), seeded.len(), "after {pass} passes");
            for p in &packets {
                let locale = world.locale(p);
                for (i, n) in world.nodes.iter().enumerate() {
                    let copies = n.held.iter().filter(|q| *q == p).count();
                    assert_eq!(copies, usize::from(locale.contains(&i)), "after {pass} passes, node {i}: {p:?}");
                }
            }
            assert_eq!(world.nodes.iter().map(|n| n.held.len()).sum::<usize>(), 3 * seeded.len());
            world.pass();
        }
        assert!(world.packets().iter().all(|p| p.phase == 300));
    }
}

mod packet_field {
    use crate::Pos;
    use crate::packet::Packet;
    use crate::play::{PlayField, count, packets_holding};

    /// On both play fields, with packets arriving partway and nodes with room to spare: every
    /// packet is held by exactly the existing nodes of its locale, none is lost or made, and all
    /// keep pace.
    #[test]
    fn conservation_packets_on_play_fields() {
        for kind in PlayField::ALL {
            let (columns, rows) = (40, 28);
            let mut w = packets_holding(kind, columns, rows, count(4, (columns * rows) as usize), 3, 1000);
            let mut total = w.total();
            for pass in 0..200 {
                if pass == 50 {
                    for k in 0..30 {
                        let p = Packet::new(Pos::new(12.0 + k as f32 * 0.05, 12.0), Pos::new(0.0, 0.25), 0xe8a23a);
                        if w.arrive(p) {
                            total += 1;
                        }
                    }
                }
                w.pass();
                let list = w.packets();
                assert_eq!(list.len(), total, "{kind:?}, after {pass}");
                for (i, n) in w.nodes.iter().enumerate() {
                    for p in &n.held {
                        assert!(w.locale(p).contains(&i), "{kind:?}, after {pass}: node {i} holds {p:?}");
                    }
                }
                let copies: usize = w.nodes.iter().map(|n| n.held.len()).sum();
                assert_eq!(copies, list.iter().map(|p| w.locale(p).len()).sum::<usize>(), "{kind:?}, after {pass}");
                assert!(list.iter().all(|p| w.nodes[w.nearest(p.position)[0]].present), "{kind:?}, after {pass}");
            }
            assert!(w.nodes.iter().any(|n| n.color != crate::colour::EMPTY));
        }
    }

    /// With nodes too small for the crowd: no node holds more than its capacity; a packet is
    /// missing from a node of its locale only where that node is full; and every packet placed is either alive or counted as destroyed.
    #[test]
    fn conservation_overflow_destroys_whole_packets_and_counts_them() {
        for kind in PlayField::ALL {
            let (columns, rows) = (40, 28);
            let capacity = 6;
            let mut w = packets_holding(kind, columns, rows, count(4, (columns * rows) as usize), 3, capacity);
            let mut last = 0;
            for pass in 0..150 {
                if pass == 50 {
                    for k in 0..30 {
                        let p = Packet::new(Pos::new(12.0 + k as f32 * 0.05, 12.0), Pos::new(0.0, 0.25), 0xe8a23a);
                        w.arrive(p);
                    }
                }
                w.pass();
                let mut seen: Vec<Packet> = Vec::new();
                for (i, n) in w.nodes.iter().enumerate() {
                    assert!(n.held.len() <= capacity, "{kind:?}, after {pass}: node {i} holds {}", n.held.len());
                    for p in &n.held {
                        assert!(w.locale(p).contains(&i), "{kind:?}, after {pass}: node {i} holds {p:?}");
                        if seen.contains(p) {
                            continue;
                        }
                        seen.push(*p);
                        let missing: Vec<usize> =
                            w.locale(p).into_iter().filter(|&k| !w.nodes[k].held.contains(p)).collect();
                        for &k in &missing {
                            assert_eq!(w.nodes[k].held.len(), capacity, "{kind:?}, after {pass}: node {k} lacks room?");
                        }
                    }
                }
                assert!(w.destroyed() >= last, "{kind:?}, after {pass}: destroyed went down");
                last = w.destroyed();
                assert_eq!(w.total() + w.destroyed(), w.placed);
            }
            assert!(last > 0, "{kind:?}: nothing overflowed; the test needs a tighter capacity");
            println!("measure overflow, {kind:?}, capacity {capacity}: {last} of {} destroyed", w.placed);
        }
    }
}
