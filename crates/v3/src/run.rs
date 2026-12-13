//! Running the sim at scale. Every node and particle is its own process; a pass is one valid
//! schedule of them, the one that parallelizes: every node that's ready updates (reading only
//! particles, which no node writes), then every particle that's ready updates (reading only
//! nodes, which no particle writes). Readiness is checked before either half, so each entity
//! reads exactly what was published before it ran, with no snapshot copied.

use crate::{Intention, Sim};

/// What a pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub nodes: usize,
    pub particles: usize,
}

impl Sim {
    /// One pass: each ready node updates, then each ready particle. Returns how many updated.
    pub fn pass(&mut self) -> Pass {
        self.pass_drawing(&mut [])
    }

    /// [`Sim::pass`], with render watching: each node that updates folds its local particles into
    /// its colour in `colors` (by index; nodes past its end aren't drawn).
    pub fn pass_drawing(&mut self, colors: &mut [u32]) -> Pass {
        // Nodes. Each node's local particles: those whose published locale holds it.
        let ready: Vec<bool> = (0..self.nodes.len()).map(|i| self.node_may_update(i)).collect();
        let mut local: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        for (j, p) in self.particles.iter().enumerate() {
            for id in &p.nodes {
                if let Some(i) = self.node_index(*id) {
                    local[i].push(j);
                }
            }
        }
        let edges = self.physics.edges();
        let mut done = Pass::default();
        for i in (0..self.nodes.len()).filter(|&i| ready[i]) {
            let n = &mut self.nodes[i];
            n.particles.clear();
            n.intentions.clear();
            for &j in &local[i] {
                let p = &self.particles[j];
                n.particles.push(p.id);
                n.intentions.push(Intention { particle: p.id, phase: p.phase, from: p.position, target: p.intention });
            }
            if let Some(c) = colors.get_mut(i) {
                let phase = self.nodes[i].phase;
                let winner = local[i].iter().copied().max_by_key(|&j| crate::render::key(i, phase, j));
                *c = winner.map_or(crate::render::EMPTY, |j| self.particles[j].color);
            }
            self.publish_feedback_with(&edges, i);
            self.advance_phase(i);
            done.nodes += 1;
        }
        // Particles.
        let ready: Vec<bool> = (0..self.particles.len()).map(|j| self.particle_may_update(j)).collect();
        for j in (0..self.particles.len()).filter(|&j| ready[j]) {
            let feedback = self.feedback_for(j);
            let (path, heading) = self.resolve_move(j, &feedback);
            let p = &mut self.particles[j];
            p.feedback = feedback;
            p.position = *path.last().expect("a path");
            p.heading = heading;
            p.age += 1;
            self.find_vicinity(j);
            self.publish_intention(j);
            self.advance_local_phase(j);
            done.particles += 1;
        }
        done
    }
}
