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
        barriers: vec![Barrier::Bounds(Bounds {
            min: Pos::new(-0.4, -0.4),
            max: Pos::new(1.9, 1.3),
            restitution: 1.0,
        })],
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
    assert!((end.x + 0.4).abs() < 1e-5 && (end.y - 0.05).abs() < 1e-5, "{end:?}");
    assert!((heading.x - 0.2).abs() < 1e-5 && (heading.y - 0.1).abs() < 1e-5);
}

#[test]
fn deflect_a_corner_takes_two_phases() {
    let sim = walled();
    let walls = sim.physics.barriers[0].surfaces();
    // Aimed just off the corner: it meets the left wall first.
    let (path, heading) = sim.physics.walk(Pos::new(-0.3, -0.25), Pos::new(-0.2, -0.2), Pos::new(-0.2, -0.2), &walls);
    let end = *path.last().unwrap();
    assert!((end.x + 0.4).abs() < 1e-5, "{end:?}");
    assert!(heading.x > 0.0 && heading.y < 0.0);
    // Next phase it meets the bottom wall and turns again.
    let (path, heading) = sim.physics.walk(end, heading, heading, &walls);
    assert!((path.last().unwrap().y + 0.4).abs() < 1e-5);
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
