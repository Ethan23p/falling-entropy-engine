use crate::*;

fn four() -> Sim {
    Sim::new(Physics::default(), 7, |_| 0xffffff)
}

#[test]
fn id_is_derived_from_kind_index_and_seed() {
    assert_eq!(Id::new(Kind::Node, 3, 9), Id::new(Kind::Node, 3, 9));
    assert_ne!(Id::new(Kind::Node, 3, 9), Id::new(Kind::Particle, 3, 9));
    assert_ne!(Id::new(Kind::Node, 3, 9), Id::new(Kind::Node, 4, 9));
    assert_ne!(Id::new(Kind::Node, 3, 9), Id::new(Kind::Node, 3, 10));
}

#[test]
fn id_uuid_is_version_4_shaped() {
    let u = Id::new(Kind::Field, 0, 1).uuid();
    assert_eq!(u.len(), 36);
    assert_eq!(&u[14..15], "4");
    assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
}

#[test]
fn id_name_is_three_syllables() {
    let n = Id::new(Kind::Particle, 5, 2).name();
    assert_eq!(n.len(), 6);
    assert!(n.chars().next().unwrap().is_ascii_uppercase());
    assert!(n.chars().skip(1).step_by(2).all(|c| "aeiou".contains(c)));
}

#[test]
fn arrangement_offset_rows_places_every_node_one_unit_from_its_neighbors() {
    let sim = Sim::new(
        Physics { arrangement: Arrangement::OffsetRows { columns: 5, rows: 4 }, ..Physics::default() },
        1,
        |_| 0,
    );
    assert_eq!(sim.nodes.len(), 20);
    for i in 0..sim.nodes.len() {
        for j in sim.neighbors(i) {
            let d = sim.nodes[i].position.distance(sim.nodes[j].position);
            assert!((d - 1.0).abs() < 1e-4, "{i}-{j}: {d}");
        }
    }
    // An inner node of offset rows has six neighbors.
    assert_eq!(sim.neighbors(6).len(), 6);
}

#[test]
fn neighbors_are_adjacent_nodes_in_four() {
    let sim = four();
    // Row 1 is offset right by half: node 2 touches 0, 1 and 3; node 3 touches 1 and 2.
    assert_eq!(sim.neighbors(0), vec![1, 2]);
    assert_eq!(sim.neighbors(2), vec![0, 1, 3]);
    assert_eq!(sim.neighbors(3), vec![1, 2]);
}

#[test]
fn locale_is_the_three_nodes_closest_to_the_intent() {
    let sim = four();
    let near_three = sim.nodes[3].position;
    let locale = sim.locale(Pos::new(near_three.x + 0.1, near_three.y));
    assert_eq!(locale.len(), 3);
    assert_eq!(locale[0], 3);
    assert!(!locale.contains(&0));
}

#[test]
fn observe_reads_local_particles_and_writes_only_the_node() {
    let mut sim = four();
    let p = sim.add_particle(Pos::new(0.2, 0.1), 0xff0000, Pos::new(0.1, 0.1));
    let before = sim.particles.clone();
    let published = sim.clone();
    for i in 0..sim.nodes.len() {
        sim.observe(&published, i);
    }
    let holding: Vec<usize> = (0..4).filter(|&i| sim.nodes[i].particles.contains(&p)).collect();
    assert_eq!(holding.len(), 3);
    assert!(sim.nodes[holding[0]].intentions.iter().any(|i| i.particle == p && i.target == Pos::new(0.3, 0.2)));
    assert_eq!(format!("{before:?}"), format!("{:?}", sim.particles));
}

#[test]
fn fields_belong_to_their_node() {
    let mut sim = four();
    let a = sim.add_field(1, Pos::new(0.0, 0.1), 0.9);
    let b = sim.add_field(1, Pos::new(0.1, 0.0), 0.6);
    assert_ne!(a, b);
    assert_eq!(sim.nodes[1].fields.len(), 2);
    assert!(sim.nodes[0].fields.is_empty());
}

/// Four nodes, one behind; a particle near each node, all phase 0.
fn moving() -> Sim {
    let mut sim = four();
    for (i, phase) in [1, 0, 1, 1].into_iter().enumerate() {
        sim.nodes[i].phase = phase;
    }
    for n in 0..4 {
        let at = sim.nodes[n].position;
        sim.add_particle(Pos::new(at.x + 0.1, at.y), 0, Pos::new(0.05, 0.02));
    }
    sim
}

#[test]
fn check_local_phases_sleeps_a_node_while_a_neighbor_is_behind() {
    let mut sim = moving();
    let updated = sim.step(Step::ResolveIntentions);
    // Node 1 is behind its neighbors 0, 2 and 3: it updates; they sleep.
    assert_eq!(updated, vec![false, true, false, false]);
    assert_eq!(sim.nodes.iter().map(|n| n.phase).collect::<Vec<_>>(), vec![1, 1, 1, 1]);
    // Now level, every node updates.
    assert_eq!(sim.step(Step::ResolveIntentions), vec![true; 4]);
}

#[test]
fn resolve_intentions_gives_feedback_indexed_by_particle_and_phase() {
    let mut sim = moving();
    sim.step(Step::PublishIntention);
    sim.step(Step::ResolveIntentions);
    let n = &sim.nodes[1];
    assert!(!n.feedback.is_empty());
    for f in &n.feedback {
        let p = sim.particle(f.particle).expect("particle");
        assert_eq!(f.phase, p.phase);
        assert!(p.nodes.contains(&n.id));
    }
}

#[test]
fn movement_loop_moves_particles_by_their_feedback() {
    let mut sim = moving();
    let start: Vec<Pos> = sim.particles.iter().map(|p| p.position).collect();
    for _ in 0..3 {
        for step in Step::ALL {
            sim.step(step);
        }
    }
    let moved = sim.particles.iter().zip(&start).filter(|(p, s)| p.position != **s).count();
    assert_eq!(moved, 4);
    assert!(sim.particles.iter().all(|p| p.age >= 1 && p.phase >= 1));
}

#[test]
fn conservation_particles_are_neither_made_nor_lost_by_movement() {
    let mut sim = moving();
    let ids: Vec<Id> = sim.particles.iter().map(|p| p.id).collect();
    for _ in 0..5 {
        for step in Step::ALL {
            sim.step(step);
        }
    }
    assert_eq!(sim.particles.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
}

#[test]
fn self_write_a_node_update_changes_no_particle() {
    let mut sim = moving();
    sim.step(Step::PublishIntention);
    let before = format!("{:?}", sim.particles);
    sim.step(Step::ResolveIntentions);
    assert_eq!(before, format!("{:?}", sim.particles));
}

#[test]
fn order_independence_reversed_entities_reach_the_same_state() {
    let mut a = moving();
    let mut b = a.clone();
    b.nodes.reverse();
    b.particles.reverse();
    for _ in 0..4 {
        for step in Step::ALL {
            a.step(step);
            b.step(step);
        }
    }
    for p in &a.particles {
        let q = b.particle(p.id).expect("same particle");
        assert_eq!(format!("{p:?}"), format!("{q:?}"));
    }
    for n in &a.nodes {
        let m = &b.nodes[b.node_index(n.id).expect("same node")];
        assert_eq!((n.phase, n.feedback.len()), (m.phase, m.feedback.len()));
    }
}

#[test]
fn trace_covers_three_phases_for_every_entity() {
    let sim = moving();
    let ops = crate::trace(&sim, 3);
    let last = &ops.last().expect("operations").1;
    assert!(last.nodes.iter().all(|n| n.phase >= 3));
    assert!(last.particles.iter().all(|p| p.phase >= 3));
    // Every particle operation falls in phases 0..3 (nodes may run on while particles need them),
    // and each update ends by advancing a phase.
    assert!(ops.iter().filter(|(op, _)| matches!(op.entity, crate::Entity::Particle(_))).all(|(op, _)| op.phase < 3));
    let advances = ops.iter().filter(|(op, _)| matches!(op.capability, crate::Capability::AdvancePhase)).count();
    assert!(advances >= 4);
}

#[test]
fn check_local_phases_a_node_behind_updates_while_its_neighbors_sleep() {
    let sim = moving();
    let ops = crate::trace(&sim, 3);
    // Until node 1 (behind) advances, its neighbors 0, 2 and 3 only sleep.
    let caught_up = ops
        .iter()
        .position(|(op, _)| op.entity == crate::Entity::Node(1) && op.capability == crate::Capability::AdvancePhase)
        .expect("node 1 advances");
    let before = &ops[..caught_up];
    for i in [0, 2, 3] {
        let tried: Vec<_> = before.iter().filter(|(op, _)| op.entity == crate::Entity::Node(i)).collect();
        assert!(
            tried
                .iter()
                .all(|(op, _)| matches!(op.capability, crate::Capability::CheckLocalPhases | crate::Capability::Sleep))
        );
    }
}

#[test]
fn check_local_phases_a_particle_waits_for_feedback_from_every_local_node() {
    let mut sim = moving();
    sim.step(Step::PublishIntention);
    // Only node 1 can update yet; particles whose locale holds 0, 2 or 3 have no feedback from them.
    sim.step(Step::ResolveIntentions);
    for j in 0..sim.particles.len() {
        let p = &sim.particles[j];
        let all = p
            .nodes
            .iter()
            .all(|id| sim.nodes[sim.node_index(*id).unwrap()].feedback.iter().any(|f| f.particle == p.id));
        assert_eq!(sim.particle_may_update(j), all);
    }
}

fn walled() -> Sim {
    let physics = Physics {
        barriers: vec![Barrier::bounds(Pos::new(-0.4, -0.4), Pos::new(1.9, 1.3), 1.0)],
        ..Physics::default()
    };
    Sim::new(physics, 7, |_| 0)
}

#[test]
fn resolve_a_node_reports_the_wall_a_path_crosses_where_it_crosses() {
    let sim = walled();
    // From node 0 heading left through the wall at x = -0.4.
    let contacts = sim.physics.ahead(sim.nodes[0].position, Pos::new(-0.3, 0.0), Pos::new(-0.5, 0.0));
    let wall = contacts.iter().find(|c| c.normal == Pos::new(1.0, 0.0)).expect("the left wall");
    assert!((wall.point.x + 0.4).abs() < 1e-5 && wall.point.y.abs() < 1e-5);
    // A node more than its read away from a wall doesn't report it.
    assert!(
        sim.physics
            .ahead(Pos::new(1.5, 0.0), Pos::new(-0.3, 0.0), Pos::new(-0.5, 0.0))
            .iter()
            .all(|c| c.normal != Pos::new(1.0, 0.0))
    );
}

#[test]
fn deflect_a_particle_stops_at_the_wall_and_reflects_its_heading() {
    let sim = walled();
    let walls = sim.physics.barriers[0].surfaces();
    let (path, heading) = sim.physics.walk(Pos::new(-0.3, 0.0), Pos::new(-0.2, 0.1), Pos::new(-0.2, 0.1), &walls);
    let end = *path.last().unwrap();
    // The move ends at the contact; angle in equals angle out for the next phase.
    assert!((end.x + 0.4).abs() < 1e-3 && (end.y - 0.05).abs() < 1e-3, "{end:?}");
    assert!((heading.x - 0.2).abs() < 1e-5 && (heading.y - 0.1).abs() < 1e-5);
}

#[test]
fn deflect_a_corner_takes_two_phases() {
    let sim = walled();
    let walls = sim.physics.barriers[0].surfaces();
    // Aimed just off the corner: it meets the left wall first.
    let (path, heading) = sim.physics.walk(Pos::new(-0.3, -0.25), Pos::new(-0.2, -0.2), Pos::new(-0.2, -0.2), &walls);
    let end = *path.last().unwrap();
    assert!((end.x + 0.4).abs() < 1e-3, "{end:?}");
    assert!(heading.x > 0.0 && heading.y < 0.0);
    // Next phase it meets the bottom wall and turns again.
    let (path, heading) = sim.physics.walk(end, heading, heading, &walls);
    assert!((path.last().unwrap().y + 0.4).abs() < 1e-3);
    assert!(heading.x > 0.0 && heading.y > 0.0);
}

#[test]
fn conservation_no_particle_leaves_the_bounds() {
    let mut sim = walled();
    for k in 0..6 {
        sim.add_wanderer(Pos::new(0.1 + 0.25 * k as f32, 0.4), 0);
    }
    let ops = crate::trace(&sim, 12);
    let last = &ops.last().unwrap().1;
    for p in &last.particles {
        assert!(p.position.x >= -0.4 - 1e-4 && p.position.x <= 1.9 + 1e-4, "{:?}", p.position);
        assert!(p.position.y >= -0.4 - 1e-4 && p.position.y <= 1.3 + 1e-4, "{:?}", p.position);
        assert!(p.phase >= 12);
    }
}

#[test]
fn order_independence_trace_ends_the_same_for_reversed_entities() {
    let a = moving();
    let mut b = a.clone();
    b.nodes.reverse();
    b.particles.reverse();
    let (ta, tb) = (crate::trace(&a, 3), crate::trace(&b, 3));
    let (ea, eb) = (&ta.last().expect("ops").1, &tb.last().expect("ops").1);
    for p in &ea.particles {
        let q = eb.particle(p.id).expect("same particle");
        assert_eq!(format!("{p:?}"), format!("{q:?}"));
    }
}

#[test]
fn render_folds_each_node_to_a_local_particle_or_empty() {
    let sim = moving();
    let ops = crate::trace(&sim, 3);
    let frames = crate::render::frames(&ops);
    // A frame for each phase every node completed, in order.
    assert!(frames.len() >= 3);
    for f in &frames {
        assert_eq!(f.colors.len(), 4);
    }
    // A node's colour is one of its local particles' colours, or empty.
    let (_, after) = ops.iter().find(|(op, _)| op.capability == crate::Capability::ResolveParticles).unwrap();
    for i in 0..after.nodes.len() {
        let c = crate::render::fold(after, i);
        let local: Vec<u32> =
            after.nodes[i].particles.iter().filter_map(|id| after.particle(*id)).map(|p| p.color).collect();
        assert!(local.contains(&c) || (local.is_empty() && c == crate::render::EMPTY));
    }
}

fn brute_neighbors(sim: &Sim, node: usize) -> Vec<usize> {
    let at = sim.nodes[node].position;
    (0..sim.nodes.len()).filter(|&i| i != node && sim.nodes[i].position.distance(at) < 1.01).collect()
}

fn brute_locale(sim: &Sim, intent: Pos) -> Vec<usize> {
    let mut all: Vec<usize> = (0..sim.nodes.len()).collect();
    all.sort_by(|&a, &b| {
        let (da, db) = (sim.nodes[a].position.distance(intent), sim.nodes[b].position.distance(intent));
        da.total_cmp(&db).then(a.cmp(&b))
    });
    all.truncate(3);
    all
}

#[test]
fn arrangement_neighbors_and_locale_match_a_search_of_every_node() {
    let physics = Physics { arrangement: Arrangement::OffsetRows { columns: 9, rows: 7 }, ..Physics::default() };
    let sim = Sim::new(physics, 3, |_| 0);
    for i in 0..sim.nodes.len() {
        assert_eq!(sim.neighbors(i), brute_neighbors(&sim, i), "node {i}");
    }
    for k in 0..400 {
        let x = (k as f32 * 0.618_034).fract() * 12.0 - 2.0;
        let y = (k as f32 * 0.414_214).fract() * 9.0 - 2.0;
        let p = Pos::new(x, y);
        assert_eq!(sim.locale(p), brute_locale(&sim, p), "at {p:?}");
    }
}

/// A larger field: offset rows inside a hexagon around a solid square.
fn bolt(count: usize) -> Sim {
    let (columns, rows) = (24u32, 24u32);
    let center = Pos::new(11.75, 11.5 * crate::physics::ROW);
    let physics = Physics {
        arrangement: Arrangement::OffsetRows { columns, rows },
        barriers: vec![
            Barrier::Enclosure(Polygon::regular(center, 9.5, 6, 0.0, 1.0)),
            Barrier::Solid(Polygon::regular(center, 3.0, 4, std::f32::consts::FRAC_PI_4, 1.0)),
        ],
        ..Physics::default()
    };
    let mut sim = Sim::new(physics, 11, |_| 0);
    let mut k = 0;
    while sim.particles.len() < count {
        k += 1;
        let p = Pos::new((k as f32 * 0.754_877).fract() * 24.0, (k as f32 * 0.569_840).fract() * 20.0);
        if sim.physics.open(p) {
            sim.add_wanderer(p, 0);
        }
    }
    sim
}

#[test]
fn conservation_passes_keep_every_particle_in_open_space() {
    let mut sim = bolt(120);
    let n = sim.particles.len();
    for _ in 0..200 {
        sim.pass();
    }
    assert_eq!(sim.particles.len(), n);
    for p in &sim.particles {
        assert!(sim.physics.open(p.position), "{:?} left open space", p.position);
    }
    assert!(sim.particles.iter().all(|p| p.phase > 50), "particles keep updating");
}

#[test]
fn order_independence_a_pass_matches_the_traced_processes() {
    // The same start reaches the same particle states at phase 6 by passes as by the
    // shuffled trace.
    let start = bolt(24);
    let mut by_pass = start.clone();
    let mut at_six = vec![None; start.particles.len()];
    for _ in 0..60 {
        by_pass.pass();
        for (j, p) in by_pass.particles.iter().enumerate() {
            if p.phase == 6 && at_six[j].is_none() {
                at_six[j] = Some(p.position);
            }
        }
    }
    let traced = crate::trace(&start, 6);
    let end = &traced.last().expect("ops").1;
    for (j, p) in end.particles.iter().enumerate() {
        assert_eq!(p.phase, 6);
        let q = at_six[j].expect("reached phase 6 by passes");
        assert!(q.distance(p.position) < 1e-4, "{:?} vs {q:?}", p.position);
    }
}

#[test]
fn arrangement_nearest_matches_the_sims_locale() {
    let sim = Sim::new(crate::play::physics(crate::play::PlayField::Bolt, 30, 20), 3, |_| 0);
    for k in 0..400u32 {
        let p = Pos::new((k as f32 * 0.754_877).fract() * 31.0 - 0.5, (k as f32 * 0.569_84).fract() * 17.5 - 0.5);
        assert_eq!(sim.physics.arrangement.nearest(p, 3), sim.locale(p), "at {p:?}");
    }
}

#[test]
fn conservation_play_fields_seed_only_open_space_and_keep_it() {
    use crate::play::{PlayField, count, physics, seeds};
    for field in PlayField::ALL {
        let physics = physics(field, 40, 28);
        let n = count(4, 40 * 28);
        let seeded = seeds(&physics, n, 9);
        assert_eq!(seeded.len(), n, "{field:?}");
        let mut sim = Sim::new(physics, 9, |_| 0);
        for (p, c) in seeded {
            sim.add_wanderer(p, c);
        }
        let mut colors = vec![0; sim.nodes.len()];
        for _ in 0..200 {
            sim.pass_drawing(&mut colors);
        }
        assert_eq!(sim.particles.len(), n);
        assert!(sim.particles.iter().all(|p| sim.physics.open(p.position)), "{field:?}: a particle left open space");
        assert!(sim.particles.iter().all(|p| p.phase == 200), "{field:?}: every particle ran each pass");
        assert!(colors.iter().any(|&c| c != crate::render::EMPTY));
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

mod hosted {
    use crate::Pos;
    use crate::hosted::{Particle, World};
    use crate::play::{PlayField, count, world};

    fn brute(w: &World, p: Pos) -> Vec<usize> {
        let mut all: Vec<usize> = (0..w.nodes()).collect();
        let d = |i: usize| {
            let o = w.position(i) - p;
            o.dot(o)
        };
        all.sort_by(|&a, &b| d(a).total_cmp(&d(b)).then(a.cmp(&b)));
        all.truncate(3);
        all
    }

    #[test]
    fn locale_by_arithmetic_matches_a_search_of_every_node() {
        let w = World::new(20, 16, |_| true, &[]);
        for k in 0..20_000 {
            let p = Pos::new((k as f32 * 0.618_034).fract() * 19.5, (k as f32 * 0.414_214).fract() * 15.0 * 0.866);
            assert_eq!(w.locale(p).to_vec(), brute(&w, p), "at {p:?}");
        }
    }

    #[test]
    fn conservation_every_particle_stays_held_by_its_nearest_existing_node() {
        for field in PlayField::ALL {
            let mut w = world(field, 40, 28, count(4, 40 * 28), 9);
            let n = w.total();
            assert!(n > 2000, "{field:?}: {n}");
            for pass in 0..300 {
                if pass == 50 {
                    for k in 0..30 {
                        let heading = crate::heading(1, k, 0.25);
                        w.arrive(Particle {
                            position: Pos::new(12.0, 12.0),
                            heading,
                            color: 0xffffff,
                            phase: w.phase[0],
                        });
                    }
                }
                w.pass();
                let expected = n + if pass >= 50 { 30 } else { 0 };
                assert_eq!(w.total(), expected, "{field:?}: after pass {pass}");
            }
            for i in 0..w.nodes() {
                for p in &w.particles[w.start[i] as usize..(w.start[i] + w.count[i]) as usize] {
                    assert_eq!(w.home(p.position), i, "{field:?}");
                    assert!(w.present[i], "{field:?}: a particle held where no node exists");
                }
            }
            let phases: std::collections::BTreeSet<u32> = w.particles.iter().map(|p| p.phase).collect();
            assert_eq!(phases.into_iter().collect::<Vec<_>>(), vec![300], "{field:?}: every particle ran each pass");
            assert!(w.colors.iter().any(|&c| c != crate::hosted::EMPTY));
        }
    }
}

mod packet {
    use crate::packet::{Field, Packet, World};
    use crate::{Arrangement, Barrier, Physics, Polygon, Pos, Sim};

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

    fn sorted(mut v: Vec<(Pos, Pos, u32, u32)>) -> Vec<(Pos, Pos, u32, u32)> {
        v.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
        v
    }

    /// A measure, never a failure: how closely packets held by their locale move like the v3.07
    /// zoo's particles with IDs (positions, headings, phases and ages), pass by pass.
    /// `cargo test -p v3 measure_packets -- --nocapture`.
    #[test]
    fn measure_packets_against_particles_with_ids() {
        let physics = physics();
        let mut world = World::new(physics.clone());
        let mut sim = Sim::new(physics, 1, |_| 0);
        let push = Pos::new(0.05, 0.02);
        for node in [20, 21, 34] {
            world.nodes[node].fields.push(Field { push, reach: 1.5 });
            sim.add_field(node, push, 1.5);
        }
        for p in seeds(&world.physics, 60) {
            world.add(p);
            sim.add_particle(p.position, p.color, p.heading);
        }
        let mut first_apart = None;
        let mut gap = 0.0f32;
        for pass in 0..300 {
            let packets = sorted(world.packets().iter().map(|p| (p.position, p.heading, p.phase, p.age)).collect());
            let particles = sorted(sim.particles.iter().map(|p| (p.position, p.heading, p.phase, p.age)).collect());
            if packets != particles && first_apart.is_none() {
                first_apart = Some(pass);
            }
            for (a, b) in packets.iter().zip(&particles) {
                gap = gap.max(a.0.distance(b.0));
            }
            world.pass();
            sim.pass();
        }
        let verdict = first_apart.map_or("same every pass".to_string(), |p| format!("apart from pass {p}"));
        println!("measure packets vs particles with IDs, 60 over 300 passes: {verdict}; largest gap {gap:.6}");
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
            assert!(w.nodes.iter().any(|n| n.color != crate::hosted::EMPTY));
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
