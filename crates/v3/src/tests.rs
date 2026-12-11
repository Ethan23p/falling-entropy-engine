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
    let sim = Sim::new(Physics { arrangement: Arrangement::OffsetRows { columns: 5, rows: 4 }, locale: 3 }, 1, |_| 0);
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
    let p = sim.add_particle(Pos::new(0.2, 0.1), 0xff0000, Pos::new(0.3, 0.2));
    let before = sim.particles.clone();
    for i in 0..sim.nodes.len() {
        sim.observe(i);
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
