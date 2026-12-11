//! The capabilities: check local phases, then sleep or update. Movement is a continuous process
//! of four steps, each run by every entity it names, and each entity writes only itself:
//! 1. particle: publish new intention (and its nodes within vicinity);
//! 2. node: resolve all local intentions into feedback;
//! 3. particle: resolve all feedback;
//! 4. particle: find new intention; repeat.

use crate::{Feedback, Pos, Sim};

/// The four steps of movement, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    PublishIntention,
    ResolveIntentions,
    ResolveFeedback,
    FindIntention,
}

impl Step {
    pub const ALL: [Step; 4] =
        [Step::PublishIntention, Step::ResolveIntentions, Step::ResolveFeedback, Step::FindIntention];

    pub fn next(self) -> Step {
        let i = Step::ALL.iter().position(|s| *s == self).expect("a step");
        Step::ALL[(i + 1) % Step::ALL.len()]
    }
}

impl Sim {
    /// Runs one step of movement for every entity it names. Every entity reads only the state
    /// published before the step and writes only itself, so the order they run in can't matter.
    /// Returns which of them updated (the rest slept).
    pub fn step(&mut self, step: Step) -> Vec<bool> {
        let published = self.clone();
        let p = &published;
        match step {
            Step::PublishIntention => (0..self.particles.len()).map(|j| self.publish_intention(p, j)).collect(),
            Step::ResolveIntentions => (0..self.nodes.len()).map(|i| self.update_node(p, i)).collect(),
            Step::ResolveFeedback => (0..self.particles.len()).map(|j| self.resolve_feedback(p, j)).collect(),
            Step::FindIntention => (0..self.particles.len()).map(|j| self.find_intention(j)).collect(),
        }
    }

    /// Check local phases, for a node: is the phase of any neighboring node below its own?
    pub fn node_may_update(&self, node: usize) -> bool {
        let phase = self.nodes[node].phase;
        self.neighbors(node).iter().all(|&n| self.nodes[n].phase >= phase)
    }

    /// Check local phases, for a particle: is the phase of any local node below its own?
    pub fn particle_may_update(&self, particle: usize) -> bool {
        let p = &self.particles[particle];
        p.nodes.iter().filter_map(|id| self.node_index(*id)).all(|n| self.nodes[n].phase >= p.phase)
    }

    /// Particle: find & publish new nodes within vicinity (its locale: the nodes closest to its
    /// intent), with its intention.
    fn publish_intention(&mut self, published: &Sim, particle: usize) -> bool {
        let locale = published.locale(self.particles[particle].intention);
        let ids = locale.into_iter().map(|i| published.nodes[i].id).collect();
        self.particles[particle].nodes = ids;
        true
    }

    /// Update node: mutate fields, mutate particles (resolve all local intentions into feedback),
    /// advance phase. Sleeps instead while a neighbor is behind.
    fn update_node(&mut self, published: &Sim, node: usize) -> bool {
        if !published.node_may_update(node) {
            return false;
        }
        // Mutate fields: read each locally active field, aggregate their influences (additive),
        // publish. The fields hold still for now: physics is deferred.
        // Mutate particles: find each local particle and read its state, then resolve.
        self.observe(published, node);
        let n = &self.nodes[node];
        let feedback = n
            .intentions
            .iter()
            .map(|i| Feedback {
                node: n.id,
                particle: i.particle,
                phase: i.phase,
                position: self.physics.resolve(i.target),
            })
            .collect();
        let n = &mut self.nodes[node];
        n.feedback = feedback;
        n.phase += 1;
        true
    }

    /// Particle: aggregate feedback from local nodes, resolve it (proposals combine), mutate and
    /// evolve state, change position. Sleeps instead while a local node is behind.
    fn resolve_feedback(&mut self, published: &Sim, particle: usize) -> bool {
        if !published.particle_may_update(particle) {
            return false;
        }
        let p = &self.particles[particle];
        let feedback: Vec<Feedback> = p
            .nodes
            .iter()
            .filter_map(|id| published.node_index(*id))
            .flat_map(|n| published.nodes[n].feedback.iter().filter(|f| f.particle == p.id && f.phase == p.phase))
            .copied()
            .collect();
        let p = &mut self.particles[particle];
        p.feedback = feedback;
        if let Some(to) = combine(&p.feedback) {
            p.position = to;
        }
        // Evolve state: the natural process this particle tracks.
        p.age += 1;
        true
    }

    /// Particle: find new intention, then advance local phase.
    fn find_intention(&mut self, particle: usize) -> bool {
        let p = &mut self.particles[particle];
        if p.feedback.iter().all(|f| f.phase != p.phase) {
            return false;
        }
        p.intention = self.physics.intend(p.position, p.heading);
        p.phase += 1;
        true
    }
}

/// Proposals combine: the mean of the proposed positions.
fn combine(feedback: &[Feedback]) -> Option<Pos> {
    if feedback.is_empty() {
        return None;
    }
    let n = feedback.len() as f32;
    let (x, y) = feedback.iter().fold((0.0, 0.0), |(x, y), f| (x + f.position.x, y + f.position.y));
    Some(Pos::new(x / n, y / n))
}
