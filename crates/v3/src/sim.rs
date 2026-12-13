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
        Sim { physics, nodes, particles: Vec::new(), seed, fields_made: 0 }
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
        let id = Id::new(Kind::Particle, self.particles.len() as u32, self.seed);
        let angle = (id.0 as u64 >> 11) as f32 / (1u64 << 53) as f32 * std::f32::consts::TAU;
        let s = self.physics.speed;
        self.add_particle(position, color, Pos::new(angle.cos() * s, angle.sin() * s))
    }

    /// A node's neighbors: the nodes adjacent to it.
    pub fn neighbors(&self, node: usize) -> Vec<usize> {
        let at = self.nodes[node].position;
        (0..self.nodes.len()).filter(|&i| i != node && self.nodes[i].position.distance(at) < 1.01).collect()
    }

    /// A locale: the nodes closest to `intent`, nearest first (ties by index).
    pub fn locale(&self, intent: Pos) -> Vec<usize> {
        let mut by_distance: Vec<usize> = (0..self.nodes.len()).collect();
        by_distance.sort_by(|&a, &b| {
            let (da, db) = (self.nodes[a].position.distance(intent), self.nodes[b].position.distance(intent));
            da.total_cmp(&db).then(a.cmp(&b))
        });
        by_distance.truncate(self.physics.locale);
        by_distance
    }

    pub fn node_index(&self, id: Id) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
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
