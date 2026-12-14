//! v3.03: particles as headless packets, held in the perception of their locale ("kinetic
//! Margolus"). A packet has no ID and no home of its own: it is a few values (where it is, where
//! it intends to go, how it's heading, its colour, phase and age), and it exists as identical
//! copies in each of the three nodes of its locale, the nodes nearest its intention.
//!
//! Each node, in its own turn:
//! - **reads** the packets in its own and its neighbours' published state, intentions included;
//! - gives **feedback** to every packet intending to move into it (its locale holds the node),
//!   keyed by where that packet is: the packet's position is the only handle on it;
//! - **remembers** into its next phase only the packets that claim it as their locale.
//!
//! Each packet runs its own step once its local nodes have caught up: it reads their feedback for
//! its position, moves, ages, and publishes a new intention, so a new locale. Every copy runs the
//! same step on the same published state and comes out the same. Only the packet decides when
//! its position is handed off; the nodes it leaves and the nodes it joins agree because they read
//! the same claim (an implicit handshake: nothing is offered, nothing accepted).

use crate::{Arrangement, Contact, Physics, Pos};

/// A packet: a particle's values, nothing more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    pub position: Pos,
    pub intention: Pos,
    /// The step it keeps intending, in node spacings per phase.
    pub heading: Pos,
    pub color: u32,
    pub phase: u32,
    /// Phases lived: its evolving state.
    pub age: u32,
}

/// What a node tells packets intending into it: for the packet at `at`, at `phase`, what lies
/// ahead of its intention and this node's fields' push there.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub at: Pos,
    pub phase: u32,
    pub contacts: Vec<Contact>,
    pub push: Pos,
}

/// A field a node carries: a push within its reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub push: Pos,
    pub reach: f32,
}

/// A node: a position on the lattice, its fields, and what it perceives.
#[derive(Clone, Debug)]
pub struct Node {
    pub position: Pos,
    pub phase: u32,
    pub fields: Vec<Field>,
    /// The packets that claim this node as their locale: copies, the same in every node of the
    /// locale.
    pub held: Vec<Packet>,
    /// Its feedback for the packets intending into it, at their phase.
    pub feedback: Vec<Feedback>,
}

/// The nodes of the universe, and its physics.
#[derive(Clone, Debug)]
pub struct World {
    pub physics: Physics,
    pub nodes: Vec<Node>,
}

/// What a pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub nodes: usize,
    pub packets: usize,
}

impl Packet {
    /// A packet at `position` heading by `heading` each phase, intending one step ahead.
    pub fn new(position: Pos, heading: Pos, color: u32) -> Packet {
        Packet { position, intention: position + heading, heading, color, phase: 0, age: 0 }
    }
}

impl World {
    /// Nodes placed by the physics' arrangement, none holding anything yet.
    pub fn new(physics: Physics) -> World {
        let nodes = physics
            .arrangement
            .positions()
            .into_iter()
            .map(|position| Node { position, phase: 0, fields: Vec::new(), held: Vec::new(), feedback: Vec::new() })
            .collect();
        World { physics, nodes }
    }

    fn arrangement(&self) -> Arrangement {
        self.physics.arrangement
    }

    /// A packet's locale, its claim: the nodes nearest its intention, nearest first.
    pub fn locale(&self, p: &Packet) -> Vec<usize> {
        self.arrangement().nearest(p.intention, self.physics.locale)
    }

    pub fn neighbors(&self, node: usize) -> Vec<usize> {
        self.arrangement().adjacent(node)
    }

    /// Places a packet: a copy goes to each node of its locale.
    pub fn add(&mut self, p: Packet) {
        for i in self.locale(&p) {
            self.nodes[i].held.push(p);
        }
    }

    /// The packets, once each: every copy is held by its locale, so the first node of each
    /// locale lists it.
    pub fn packets(&self) -> Vec<Packet> {
        (0..self.nodes.len())
            .flat_map(|i| self.nodes[i].held.iter().filter(move |p| self.locale(p)[0] == i).copied())
            .collect()
    }

    /// Check local phases, for a node: is any neighbour's phase below its own?
    pub fn node_ready(&self, node: usize) -> bool {
        let phase = self.nodes[node].phase;
        self.neighbors(node).iter().all(|&k| self.nodes[k].phase >= phase)
    }

    /// Check local phases, for a packet: has each node of its locale given feedback at its phase?
    pub fn packet_ready(&self, p: &Packet) -> bool {
        self.locale(p).iter().all(|&k| self.nodes[k].feedback.iter().any(|f| f.at == p.position && f.phase == p.phase))
    }

    /// Node: resolve the intentions of the packets intending into it (those it holds: their
    /// locale is it) into feedback, keyed by where each packet is.
    fn resolve(&self, edges: &[crate::Edge], node: usize) -> Vec<Feedback> {
        let n = &self.nodes[node];
        n.held
            .iter()
            .map(|p| {
                let push = n
                    .fields
                    .iter()
                    .filter(|f| n.position.distance(p.position) <= f.reach)
                    .fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
                Feedback {
                    at: p.position,
                    phase: p.phase,
                    contacts: self.physics.ahead_of(edges, n.position, p.position, p.intention + push),
                    push,
                }
            })
            .collect()
    }

    /// The packet step, as any copy runs it: gather its local nodes' feedback for its position
    /// (each node's entry for where it is),
    /// travel (deflecting like a Roomba), age, and intend anew.
    pub fn step(&self, p: &Packet) -> Packet {
        let feedback: Vec<&Feedback> = self
            .locale(p)
            .into_iter()
            .filter_map(|k| self.nodes[k].feedback.iter().find(|f| f.at == p.position && f.phase == p.phase))
            .collect();
        let push = feedback.iter().fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
        let contacts: Vec<Contact> = feedback.iter().flat_map(|f| f.contacts.iter().copied()).collect();
        let (path, heading) = self.physics.walk(p.position, p.intention - p.position + push, p.heading, &contacts);
        let position = *path.last().expect("a path");
        Packet {
            position,
            intention: self.physics.intend(position, heading),
            heading,
            color: p.color,
            phase: p.phase + 1,
            age: p.age + 1,
        }
    }

    /// Node: remember the packets claiming it, from what it and its neighbours hold. Copies of
    /// one packet are the same values, so each is taken once (as many times as any one node
    /// holds it, should two packets ever coincide).
    fn remember(&self, node: usize) -> Vec<Packet> {
        let mut out: Vec<Packet> = Vec::new();
        let mut counted: Vec<(Packet, usize)> = Vec::new();
        for k in std::iter::once(node).chain(self.neighbors(node)) {
            let claiming: Vec<Packet> =
                self.nodes[k].held.iter().filter(|p| self.locale(p).contains(&node)).copied().collect();
            for p in &claiming {
                let here = claiming.iter().filter(|q| *q == p).count();
                match counted.iter_mut().find(|(q, _)| q == p) {
                    Some((_, n)) if *n >= here => {}
                    Some((_, n)) => {
                        *n += 1;
                        out.push(*p);
                    }
                    None => {
                        counted.push((*p, 1));
                        out.push(*p);
                    }
                }
            }
        }
        out
    }

    /// One pass, one valid schedule of every entity: each ready node gives feedback and advances;
    /// then each ready packet steps (every copy alike); then each node remembers the packets now
    /// claiming it.
    pub fn pass(&mut self) -> Pass {
        self.pass_watching(None).0
    }

    /// [`World::pass`], with an observer watching one packet: returns where that packet is after
    /// the pass (its step, worked out the moment its copies take it). Watching changes nothing.
    pub fn pass_watching(&mut self, watched: Option<Packet>) -> (Pass, Option<Packet>) {
        let mut done = Pass::default();
        let edges = self.physics.edges();
        let ready: Vec<bool> = (0..self.nodes.len()).map(|i| self.node_ready(i)).collect();
        let feedback: Vec<Option<Vec<Feedback>>> =
            (0..self.nodes.len()).map(|i| ready[i].then(|| self.resolve(&edges, i))).collect();
        for (i, f) in feedback.into_iter().enumerate() {
            if let Some(f) = f {
                self.nodes[i].feedback = f;
                self.nodes[i].phase += 1;
                done.nodes += 1;
            }
        }
        let watched = watched.map(|p| if self.packet_ready(&p) { self.step(&p) } else { p });
        // Packets: each copy steps where it is held.
        let stepped: Vec<Vec<Packet>> = (0..self.nodes.len())
            .map(|i| self.nodes[i].held.iter().map(|p| if self.packet_ready(p) { self.step(p) } else { *p }).collect())
            .collect();
        done.packets = (0..self.nodes.len())
            .map(|i| {
                self.nodes[i].held.iter().zip(&stepped[i]).filter(|(a, b)| a != b && self.locale(a)[0] == i).count()
            })
            .sum();
        for (i, s) in stepped.into_iter().enumerate() {
            self.nodes[i].held = s;
        }
        // Nodes: remember what claims them.
        let remembered: Vec<Vec<Packet>> = (0..self.nodes.len()).map(|i| self.remember(i)).collect();
        for (i, r) in remembered.into_iter().enumerate() {
            self.nodes[i].held = r;
        }
        (done, watched)
    }
}
