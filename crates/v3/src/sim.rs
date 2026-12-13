use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::{Field, Id, Intention, Kind, Node, Particle, Physics, Pos};

/// Represents the simulation: this universe. Its nodes, its particles, and its physics.
#[derive(Clone, Debug)]
pub struct Sim {
    pub physics: Physics,
    pub nodes: Vec<Node>,
    pub particles: Vec<Particle>,
    /// Where every ID comes from: the same seed, the same IDs.
    pub seed: u64,
    fields_made: u32,
    /// Where each node is in `nodes`, by ID, as built (checked on use).
    node_at: HashMap<Id, usize, BuildHasherDefault<IdHasher>>,
    /// Each node's ID and adjacent nodes, in the order built.
    built: Vec<Id>,
    adjacent: Vec<Vec<usize>>,
}

impl Sim {
    /// Nodes placed by the physics' arrangement, each colored by `color(index)`.
    pub fn new(physics: Physics, seed: u64, color: impl Fn(usize) -> u32) -> Sim {
        let nodes = physics
            .arrangement
            .positions()
            .into_iter()
            .enumerate()
            .map(|(i, p)| Node::new(Id::new(Kind::Node, i as u32, seed), p, color(i)))
            .collect();
        let built: Vec<Id> = (0..nodes_len(&physics)).map(|i| Id::new(Kind::Node, i as u32, seed)).collect();
        let node_at = built.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let adjacent = (0..built.len()).map(|i| physics.arrangement.adjacent(i)).collect();
        Sim { physics, nodes, particles: Vec::new(), seed, fields_made: 0, node_at, built, adjacent }
    }

    /// Gives node `node` a field with this push and reach.
    pub fn add_field(&mut self, node: usize, push: Pos, reach: f32) -> Id {
        let id = Id::new(Kind::Field, self.fields_made, self.seed);
        self.fields_made += 1;
        self.nodes[node].fields.push(Field { id, effect: crate::node::Effect { push }, reach });
        id
    }

    /// Adds a particle at `position` heading by `heading` each phase, and lets it find its locale.
    pub fn add_particle(&mut self, position: Pos, color: u32, heading: Pos) -> Id {
        let id = Id::new(Kind::Particle, self.particles.len() as u32, self.seed);
        let mut p = Particle::new(id, position, color, heading);
        p.nodes = self.locale(p.intention).into_iter().map(|i| self.nodes[i].id).collect();
        self.particles.push(p);
        id
    }

    /// Adds a particle at `position` with a random heading at the physics' speed: the angle comes
    /// from its ID.
    pub fn add_wanderer(&mut self, position: Pos, color: u32) -> Id {
        let heading = heading(self.seed, self.particles.len() as u32, self.physics.speed);
        self.add_particle(position, color, heading)
    }

    /// A node's neighbors: the nodes adjacent to it.
    pub fn neighbors(&self, node: usize) -> Vec<usize> {
        let mut out: Vec<usize> = self.adjacent[self.built_of(node)].iter().filter_map(|&k| self.current(k)).collect();
        out.sort_unstable();
        out
    }

    /// A locale: the nodes closest to `intent`, nearest first (ties by index).
    pub fn locale(&self, intent: Pos) -> Vec<usize> {
        // Keep the nearest few as the window goes by, ordered by distance, then index.
        let want = self.physics.locale;
        let mut best: Vec<(f32, usize)> = Vec::with_capacity(want + 1);
        for i in self.physics.arrangement.near(intent).into_iter().filter_map(|k| self.current(k)) {
            let d = self.nodes[i].position.distance(intent);
            let at = best.partition_point(|&(bd, bi)| bd < d || (bd == d && bi < i));
            if at < want {
                best.insert(at, (d, i));
                best.truncate(want);
            }
        }
        best.into_iter().map(|(_, i)| i).collect()
    }

    /// Where the `k`th node as built is now.
    fn current(&self, k: usize) -> Option<usize> {
        let id = self.built[k];
        if self.nodes.get(k).is_some_and(|n| n.id == id) { Some(k) } else { self.node_index(id) }
    }

    /// Where node `node` was as built.
    fn built_of(&self, node: usize) -> usize {
        let id = self.nodes[node].id;
        if self.built.get(node) == Some(&id) { node } else { self.node_at[&id] }
    }

    /// Check local phases, for a node, without allocating: is no adjacent node behind it?
    pub(crate) fn node_ready(&self, node: usize) -> bool {
        let phase = self.nodes[node].phase;
        self.adjacent[self.built_of(node)].iter().all(|&k| self.current(k).is_none_or(|n| self.nodes[n].phase >= phase))
    }

    pub fn node_index(&self, id: Id) -> Option<usize> {
        match self.node_at.get(&id) {
            Some(&i) if self.nodes.get(i).is_some_and(|n| n.id == id) => Some(i),
            _ => self.nodes.iter().position(|n| n.id == id),
        }
    }

    pub fn particle(&self, id: Id) -> Option<&Particle> {
        self.particles.iter().find(|p| p.id == id)
    }

    /// Node `node` observes its local particles' published state, as at the beginning of its turn:
    /// the particles whose locale holds it, and their intentions, indexed by ID and phase. It
    /// writes only itself.
    pub fn observe(&mut self, published: &Sim, node: usize) {
        let id = self.nodes[node].id;
        let local: Vec<&Particle> = published.particles.iter().filter(|p| p.nodes.contains(&id)).collect();
        let particles = local.iter().map(|p| p.id).collect();
        let intentions = local
            .iter()
            .map(|p| Intention { particle: p.id, phase: p.phase, from: p.position, target: p.intention })
            .collect();
        let n = &mut self.nodes[node];
        n.particles = particles;
        n.intentions = intentions;
    }
}

fn nodes_len(physics: &Physics) -> usize {
    let (c, r) = physics.arrangement.size();
    c * r
}

/// A wanderer's heading: the `index`th particle of a sim from `seed` heads at an angle taken
/// from its ID, at `speed`.
pub fn heading(seed: u64, index: u32, speed: f32) -> Pos {
    let id = Id::new(Kind::Particle, index, seed);
    // The top 48 bits: below them sit the UUID's fixed version and variant bits.
    let angle = (id.0 >> 80) as f32 / (1u64 << 48) as f32 * std::f32::consts::TAU;
    Pos::new(angle.cos() * speed, angle.sin() * speed)
}

/// IDs are already well mixed: hash one by taking its bits as they are.
#[derive(Default)]
pub(crate) struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = self.0.rotate_left(8) ^ *b as u64;
        }
    }

    fn write_u128(&mut self, n: u128) {
        self.0 ^= n as u64 ^ (n >> 64) as u64;
    }
}
