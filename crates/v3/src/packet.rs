//! v3.03: particles as headless packets, held in the perception of their locale ("kinetic
//! Margolus"). A packet has no ID and no home of its own: it is a few values (where it is, where
//! it intends to go, how it's heading, its colour, phase and age), and it exists as identical
//! copies in each of the (existing) nodes of its locale, the three nearest its intention.
//!
//! Each node, in its own turn:
//! - **reads** the packets in its own and its neighbours' published state, intentions included;
//! - gives **feedback** to every packet intending to move into it (its locale holds the node),
//!   kept beside its copy and found by where the packet is: its position is the only handle;
//! - publishes its **mix**: how many of the packets it holds are of each colour;
//! - **remembers** into its next phase only the packets that claim it as their locale.
//!
//! Each packet runs its own step once its local nodes have caught up: it reads their feedback for
//! its position, moves, settles its heading against its local nodes' mix (turning away from other
//! colours, perhaps taking the next colour in the cycle), ages, and publishes a new intention, so
//! a new locale. Every copy runs the same step on the same published state and comes out the
//! same. Only the packet decides when its position is handed off; the nodes it leaves and the
//! nodes it joins agree because they read the same claim (an implicit handshake).
//!
//! v3.04: at play-field scale. The play field is which nodes exist; a node missing a neighbour in
//! some direction is an outer bound, and reports the line halfway to that neighbour as a barrier
//! (its bound field, static, from the lattice alone). No global barrier list is needed.
//!
//! v3.05: a node's perception is finite. Each node holds at most [`CAPACITY`] packets, a constant
//! of the universe. When remembering would overfill it, the node keeps its own packets first, then
//! its neighbours' in order, then arrivals, and the rest are lost to it. A packet missing from one
//! of its locale's nodes is gone: once that node has moved on without giving it feedback, every
//! remaining copy sees the gap and is destroyed, so no partial packet lives on. Destruction is
//! loud: [`World::destroyed`] counts it.

use crate::colour::{EMPTY, PALETTE, Rules, hue, key, mix_add, mixed};
use crate::lattice::{around, nearest3, spot};
use crate::{Contact, Physics, Pos};

/// How many packets a node can hold: the bound on its perception.
pub const CAPACITY: usize = 32;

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

/// What a node tells a packet intending into it: for the packet at `at`, at `phase`, what lies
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
    /// Constant: whether it exists (the play field), and its outer-bound field: the unit normal
    /// away from its missing neighbours, zero where it has them all (or bounds come from physics).
    pub present: bool,
    pub bound: Pos,
    pub phase: u32,
    pub fields: Vec<Field>,
    /// The packets that claim this node as their locale: copies, the same in every node of the
    /// locale.
    pub held: Vec<Packet>,
    /// Its feedback for each packet it holds (same order), at that packet's phase.
    pub feedback: Vec<Feedback>,
    /// How many of its packets are of each colour.
    pub mix: u32,
    /// Its colour, as render picks it from its packets.
    pub color: u32,
}

/// What a ready node publishes in a pass: its feedback, then its mix and colour.
type NodeUpdate = (Vec<Feedback>, (u32, u32));

/// The nodes of the universe, and its physics.
#[derive(Clone, Debug)]
pub struct World {
    pub physics: Physics,
    pub columns: u32,
    pub rows: u32,
    pub rules: Rules,
    pub nodes: Vec<Node>,
    /// How many packets a node can hold ([`CAPACITY`]).
    pub capacity: usize,
    /// Packets placed so far (seeds and arrivals), for the ledger: those not alive were destroyed.
    pub placed: usize,
    /// Packets placed from outside (a touch): each node of their locale takes them in when it next
    /// remembers.
    arrivals: Vec<Packet>,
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

    /// Its draw for this step, from its position and phase.
    fn draw(&self) -> u32 {
        let h = crate::render::hash;
        h(self.position.x.to_bits() ^ h(self.position.y.to_bits() ^ h(self.phase ^ 0x9e37_79b9)))
    }
}

/// Did a path from `from` to `to` cross the line of `c` (from its open side)? Where, if so.
fn crosses(c: &Contact, from: Pos, to: Pos) -> Option<Contact> {
    let (s0, s1) = (c.side(from), c.side(to));
    (s0 >= -1e-5 && s1 < 0.0).then(|| {
        let s0 = s0.max(0.0);
        Contact { point: from + (to - from) * (s0 / (s0 - s1)), ..*c }
    })
}

impl World {
    /// Every node of the physics' arrangement existing, with bounds from the physics' barriers
    /// (the zoo); no meetings between colours.
    pub fn new(physics: Physics) -> World {
        let mut w = World::field(physics, |_| true);
        for n in &mut w.nodes {
            n.bound = Pos::new(0.0, 0.0);
        }
        w.rules = Rules { convert: 0, collide: false };
        w
    }

    /// A play field: the physics' arrangement, its nodes existing where `present` says, each
    /// with its outer-bound field from the lattice.
    pub fn field(physics: Physics, present: impl Fn(Pos) -> bool) -> World {
        let (columns, rows) = physics.arrangement.size();
        let (columns, rows) = (columns as u32, rows as u32);
        let nodes = physics
            .arrangement
            .positions()
            .into_iter()
            .map(|position| Node {
                position,
                present: present(position),
                bound: Pos::new(0.0, 0.0),
                phase: 0,
                fields: Vec::new(),
                held: Vec::new(),
                feedback: Vec::new(),
                mix: 0,
                color: EMPTY,
            })
            .collect();
        let mut w = World {
            physics,
            columns,
            rows,
            rules: Rules::default(),
            nodes,
            capacity: CAPACITY,
            placed: 0,
            arrivals: Vec::new(),
        };
        for i in 0..w.nodes.len() {
            w.nodes[i].bound = w.bound_of(i);
        }
        w
    }

    /// The node at (r, c), if it's on the lattice.
    fn at(&self, r: i64, c: i64) -> Option<usize> {
        ((0..self.rows as i64).contains(&r) && (0..self.columns as i64).contains(&c))
            .then(|| r as usize * self.columns as usize + c as usize)
    }

    /// A node's neighbours on the lattice, in [`around`]'s order (existing or not).
    pub fn neighbors(&self, node: usize) -> Vec<usize> {
        let c = self.columns as usize;
        around((node / c) as i64, (node % c) as i64).into_iter().filter_map(|(r, c)| self.at(r, c)).collect()
    }

    /// The outer-bound field: each missing neighbour (off the lattice or not existing) adds the
    /// direction from it to this node; normalized; zero for a node with all six.
    fn bound_of(&self, i: usize) -> Pos {
        if !self.nodes[i].present {
            return Pos::new(0.0, 0.0);
        }
        let c = self.columns as usize;
        let (r, col) = ((i / c) as i64, (i % c) as i64);
        let me = spot(r, col);
        let mut sum = Pos::new(0.0, 0.0);
        for (nr, nc) in around(r, col) {
            if !self.at(nr, nc).is_some_and(|k| self.nodes[k].present) {
                sum = sum + (me - spot(nr, nc));
            }
        }
        let len = sum.length();
        if len > 1e-6 { sum * (1.0 / len) } else { sum }
    }

    /// A point's three nearest nodes on the lattice, nearest first.
    pub fn nearest(&self, p: Pos) -> [usize; 3] {
        nearest3(self.columns, self.rows, p)
    }

    /// A packet's claim: the existing nodes of the locale of its intention, nearest first.
    pub fn locale(&self, p: &Packet) -> Vec<usize> {
        self.nearest(p.intention).into_iter().filter(|&k| self.nodes[k].present).collect()
    }

    /// Places a packet straight away: a copy goes to each node of its locale with room (for
    /// setting up); where a node is full, the packet is partial and is destroyed in the next pass.
    pub fn add(&mut self, p: Packet) {
        let locale = self.locale(&p);
        self.placed += usize::from(!locale.is_empty());
        for i in locale {
            if self.nodes[i].held.len() < self.capacity {
                self.nodes[i].held.push(p);
            }
        }
    }

    /// Places a packet from outside, where nodes are: its locale takes it in when the nodes next
    /// remember. Its phase starts at its nearest node's.
    pub fn arrive(&mut self, mut p: Packet) -> bool {
        let lives = |q: Pos| self.nodes[self.nearest(q)[0]].present;
        let locale = self.locale(&p);
        let Some(&first) = locale.first() else { return false };
        if !lives(p.position) || !lives(p.intention) {
            return false;
        }
        p.phase = self.nodes[first].phase;
        self.arrivals.push(p);
        self.placed += 1;
        true
    }

    /// The packets, once each: every copy is held by its locale, so the first node of each
    /// locale lists it.
    pub fn packets(&self) -> Vec<Packet> {
        (0..self.nodes.len())
            .flat_map(|i| self.nodes[i].held.iter().filter(move |p| self.locale(p).first() == Some(&i)).copied())
            .collect()
    }

    /// How many packets there are (arrivals included).
    pub fn total(&self) -> usize {
        self.packets().len() + self.arrivals.len()
    }

    /// How many packets have been destroyed by a node's bound: placed, and no longer alive.
    pub fn destroyed(&self) -> usize {
        self.placed - self.total()
    }

    /// Check local phases, for a node: it exists, and no existing neighbour's phase is below its own.
    pub fn node_ready(&self, node: usize) -> bool {
        let phase = self.nodes[node].phase;
        self.nodes[node].present
            && self.neighbors(node).iter().all(|&k| !self.nodes[k].present || self.nodes[k].phase >= phase)
    }

    /// A local node's feedback for the packet at `p`'s position and phase.
    fn feedback_of(&self, node: usize, p: &Packet) -> Option<&Feedback> {
        self.nodes[node].feedback.iter().find(|f| f.at == p.position && f.phase == p.phase)
    }

    /// Check local phases, for a packet: has each node of its locale given feedback at its phase?
    pub fn packet_ready(&self, p: &Packet) -> bool {
        self.locale(p).iter().all(|&k| self.feedback_of(k, p).is_some())
    }

    /// Is the packet missing from its locale: has a node of it moved past the packet's phase
    /// without giving it feedback (because the node had no room for it)?
    pub fn packet_lost(&self, p: &Packet) -> bool {
        self.locale(p).iter().any(|&k| self.nodes[k].phase > p.phase && self.feedback_of(k, p).is_none())
    }

    /// Node: resolve the intentions of the packets intending into it into feedback: the barriers
    /// ahead (physics' barriers it reads, and its own outer bound), and its fields' push.
    fn resolve(&self, edges: &[crate::Edge], node: usize) -> Vec<Feedback> {
        let n = &self.nodes[node];
        let bound = (n.bound.length() > 0.0).then(|| Contact {
            point: n.position - n.bound * 0.5,
            normal: n.bound,
            restitution: 1.0,
        });
        n.held
            .iter()
            .map(|p| {
                let push = n
                    .fields
                    .iter()
                    .filter(|f| n.position.distance(p.position) <= f.reach)
                    .fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
                let to = p.intention + push;
                let mut contacts = self.physics.ahead_of(edges, n.position, p.position, to);
                contacts.extend(bound.and_then(|b| crosses(&b, p.position, to)));
                Feedback { at: p.position, phase: p.phase, contacts, push }
            })
            .collect()
    }

    /// Node: its mix and its colour (a random pick among its packets), from what it holds.
    fn fold(&self, node: usize) -> (u32, u32) {
        let n = &self.nodes[node];
        let mix = n.held.iter().filter_map(|p| hue(p.color)).fold(0, mix_add);
        let (mut best, mut color) = (0, EMPTY);
        for (k, p) in n.held.iter().enumerate() {
            let draw = key(node as u32, n.phase, 0, k as u32);
            if draw > best {
                (best, color) = (draw, p.color);
            }
        }
        (mix, color)
    }

    /// The packet step, as any copy runs it: gather its local nodes' feedback for its position,
    /// travel (deflecting like a Roomba), settle its heading and colour against its local nodes'
    /// mix, age, and intend anew.
    pub fn step(&self, p: &Packet) -> Packet {
        let locale = self.locale(p);
        let feedback: Vec<&Feedback> = locale.iter().filter_map(|&k| self.feedback_of(k, p)).collect();
        let push = feedback.iter().fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
        let contacts: Vec<Contact> = feedback.iter().flat_map(|f| f.contacts.iter().copied()).collect();
        let (path, mut heading) = self.physics.walk(p.position, p.intention - p.position + push, p.heading, &contacts);
        let mut position = *path.last().expect("a path");
        // Never to where no node is: stay, turned back off the local bounds.
        if !self.nodes[self.nearest(position)[0]].present {
            position = p.position;
            let n = locale.iter().fold(Pos::new(0.0, 0.0), |t, &k| t + self.nodes[k].bound);
            if n.length() > 1e-6 && heading.dot(n) < 0.0 {
                heading = heading.reflect(n * (1.0 / n.length()));
            }
        }
        let mut color = p.color;
        if let Some(c) = hue(p.color) {
            let next = (c + 1) % PALETTE.len();
            let (mut toward, mut own, mut takers) = (Pos::new(0.0, 0.0), 0, 0);
            for &k in &locale {
                let m = self.nodes[k].mix;
                let all: u32 = (0..PALETTE.len()).map(|h| mixed(m, h)).sum();
                toward = toward + (self.nodes[k].position - p.position) * (all - mixed(m, c)) as f32;
                own += mixed(m, c);
                takers += mixed(m, next);
            }
            let g = toward.dot(toward);
            if self.rules.collide && g > 0.0 && heading.dot(toward) > 0.0 {
                heading = heading - toward * (2.0 * heading.dot(toward) / g);
            }
            if takers > 0 && (p.draw() & 0xffff) < self.rules.convert * takers / (takers + own) {
                color = PALETTE[next];
            }
        }
        // Never to intend where no node is: turn back off the local bounds (a packet always lives
        // where nodes are, so turning back finds them).
        if !self.nodes[self.nearest(self.physics.intend(position, heading))[0]].present {
            let n = locale.iter().fold(Pos::new(0.0, 0.0), |t, &k| t + self.nodes[k].bound);
            heading = if n.length() > 1e-6 && heading.dot(n) < 0.0 {
                heading.reflect(n * (1.0 / n.length()))
            } else {
                heading * -1.0
            };
            if !self.nodes[self.nearest(self.physics.intend(position, heading))[0]].present {
                heading = heading * -1.0;
            }
        }
        Packet {
            position,
            intention: self.physics.intend(position, heading),
            heading,
            color,
            phase: p.phase + 1,
            age: p.age + 1,
        }
    }

    /// Which of node `i`'s sources (itself, then its neighbours) a packet held under the claim
    /// `before` is taken from: the first of them holding it, by that claim's locale. None if none.
    fn source_of(&self, i: usize, before: &Packet) -> Option<usize> {
        let held_by = self.locale(before);
        std::iter::once(i).chain(self.neighbors(i)).position(|k| held_by.contains(&k))
    }

    /// Node: remember the packets claiming it, from itself, then its neighbours, then arrivals;
    /// each packet from the first source holding it. Up to its capacity: the rest are lost to it.
    fn remember(&self, node: usize, stepped: &[Vec<(Packet, Packet)>]) -> Vec<Packet> {
        let mut out: Vec<Packet> = Vec::new();
        let sources: Vec<usize> = std::iter::once(node).chain(self.neighbors(node)).collect();
        for (s, &k) in sources.iter().enumerate() {
            for (before, p) in &stepped[k] {
                if self.locale(p).contains(&node) && self.source_of(node, before) == Some(s) {
                    out.push(*p);
                }
            }
        }
        out.extend(self.arrivals.iter().filter(|p| self.locale(p).contains(&node)));
        out.truncate(self.capacity);
        out
    }

    /// One pass, one valid schedule of every entity: each ready node gives feedback, folds its mix
    /// and colour, and advances; then each ready packet steps (every copy alike); then each
    /// existing node remembers the packets now claiming it.
    pub fn pass(&mut self) -> Pass {
        self.pass_watching(None).0
    }

    /// [`World::pass`], with an observer watching one packet: returns where that packet is after
    /// the pass (its step, worked out the moment its copies take it). Watching changes nothing.
    pub fn pass_watching(&mut self, watched: Option<Packet>) -> (Pass, Option<Packet>) {
        let mut done = Pass::default();
        let edges = self.physics.edges();
        let ready: Vec<bool> = (0..self.nodes.len()).map(|i| self.node_ready(i)).collect();
        let updates: Vec<Option<NodeUpdate>> =
            (0..self.nodes.len()).map(|i| ready[i].then(|| (self.resolve(&edges, i), self.fold(i)))).collect();
        for (i, u) in updates.into_iter().enumerate() {
            if let Some((feedback, (mix, color))) = u {
                let n = &mut self.nodes[i];
                n.feedback = feedback;
                n.mix = mix;
                n.color = color;
                n.phase += 1;
                done.nodes += 1;
            }
        }
        let watched = watched.map(|p| if self.packet_ready(&p) { self.step(&p) } else { p });
        // Packets: each copy steps where it is held (kept beside the claim it was held under); a
        // packet missing from its locale is destroyed, every copy alike.
        let stepped: Vec<Vec<(Packet, Packet)>> = (0..self.nodes.len())
            .map(|i| {
                let n = &self.nodes[i];
                n.held
                    .iter()
                    .filter(|p| !self.packet_lost(p))
                    .map(|p| (*p, if self.packet_ready(p) { self.step(p) } else { *p }))
                    .collect()
            })
            .collect();
        done.packets = (0..self.nodes.len())
            .map(|i| stepped[i].iter().filter(|(a, b)| a != b && self.locale(a).first() == Some(&i)).count())
            .sum();
        // Nodes: remember what claims them.
        let remembered: Vec<Vec<Packet>> = (0..self.nodes.len())
            .map(|i| if self.nodes[i].present { self.remember(i, &stepped) } else { Vec::new() })
            .collect();
        for (i, r) in remembered.into_iter().enumerate() {
            self.nodes[i].held = r;
        }
        self.arrivals.clear();
        (done, watched)
    }
}
