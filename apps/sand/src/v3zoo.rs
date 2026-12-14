//! The v3 zoo (a mode of the doc's View, opened with `?demo`): the conceptual model's entities,
//! drawn straight from `v3`'s own data, so what the zoo shows is what the implementation holds.
//!
//! One focal point at a time, like a website. The viewport fills the top; the bottom fifth is a
//! strip holding the menu and the panel side by side, with one text size.
//! - The menu is a tree: every entity with its properties, filling its bucket. It selects one item
//!   at a time. Selecting an entity emphasizes it, in full, on every instance; selecting a property
//!   emphasizes it the same way and also its data in the panel.
//! - The panel scrolls (drag it). It holds everything that changes and its context: what's
//!   selected, the zoo's note, Movement's steps, and the visual tags of one instance (tap a node or
//!   particle to pick it), pointing at it with one line.
//! - Movement walks the loop with one particle at a time, lighting what each step reads (green)
//!   and writes (orange).
//! - Packet (v3.03) shows the same particles as headless packets (`v3::packet`): each held as a
//!   copy by the three nodes of its locale, with no ID. The zoo follows one by where it moves,
//!   as an observer would; the sim itself never tracks it.

use std::cell::{Cell, RefCell};

use engine::glam::Vec2;
use engine::{Input, Pointer, Screen, Shapes, rgba};
use v3::packet::{self, Packet};
use v3::{Arrangement, Barrier, Capability, Entity, Id, Op, Physics, Pos, Sim, Step};

use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE};
use crate::view::Rect;

/// Every item of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Node,
    NodePosition,
    NodeColor,
    NodePhase,
    NodeFields,
    NodeParticles,
    NodeIntentions,
    NodeFeedback,
    Field,
    FieldEffect,
    Particle,
    ParticleId,
    ParticlePosition,
    ParticleColor,
    ParticlePhase,
    ParticleNodes,
    ParticleFeedback,
    ParticleIntention,
    ParticleAge,
    Capabilities,
    Cap(Capability),
    View,
    ViewAccumulate,
    ViewDisplay,
    Movement,
    Step(Step),
    RunStep,
    Reset,
    Packet,
    PacketPosition,
    PacketIntention,
    PacketPhase,
    PacketAge,
    PacketHeld,
    PacketFeedback,
    PacketPass,
}

struct Entry {
    item: Item,
    /// 0 for an entity, 1 for its properties (and Movement's steps and actions).
    depth: u8,
    /// The doc's words.
    name: &'static str,
    /// The menu's label.
    short: &'static str,
    /// The zoo's own note.
    note: &'static str,
}

const fn e(item: Item, depth: u8, name: &'static str, short: &'static str, note: &'static str) -> Entry {
    Entry { item, depth, name, short, note }
}

const TREE: [Entry; 46] = [
    e(Item::Node, 0, "Node", "Node", "Four nodes in offset rows. Tap one to see its tags."),
    e(Item::NodePosition, 1, "position", "position", "Each node's x, y, written below it."),
    e(Item::NodeColor, 1, "color", "color", "The disc around each node."),
    e(Item::NodePhase, 1, "phase", "phase", "The badge on each node."),
    e(Item::NodeFields, 1, "fields", "fields", "The regions around the node in the panel, ringed."),
    e(
        Item::NodeParticles,
        1,
        "ID of particles in vicinity",
        "particles",
        "Lines from the node in the panel to each particle it observed.",
    ),
    e(
        Item::NodeIntentions,
        1,
        "incoming intention of local particles",
        "intentions",
        "Arrows from each observed particle to its intended position, as the node holds it.",
    ),
    e(
        Item::NodeFeedback,
        1,
        "feedback for local particles",
        "feedback",
        "At each barrier the node reports for a particle: a stroke along the barrier, a tick toward open space, and a thin line on to the node.",
    ),
    e(Item::Field, 0, "field", "field", "Soft regions around each node, one per field, fading to their reach."),
    e(Item::FieldEffect, 1, "effect", "effect", "Dots drifting through each region along its effect."),
    e(
        Item::Particle,
        0,
        "Particle",
        "Particle",
        "Five particles inside the outer bounds. A thin line shows where each will travel once its local nodes are ready. Tap one to see its tags.",
    ),
    e(Item::ParticleId, 1, "ID", "ID", "The name below each particle."),
    e(Item::ParticlePosition, 1, "position", "position", "Each particle's x, y, written below it."),
    e(Item::ParticleColor, 1, "color", "color", "The particle's dot."),
    e(Item::ParticlePhase, 1, "phase", "phase", "The badge on each particle."),
    e(
        Item::ParticleNodes,
        1,
        "nodes within vicinity",
        "vicinity",
        "Lines from each particle to its 3 local nodes, in its colour.",
    ),
    e(
        Item::ParticleFeedback,
        1,
        "feedback from local nodes",
        "feedback",
        "The barriers its nodes reported for its last move, marked the same way, each joined to its node.",
    ),
    e(Item::ParticleIntention, 1, "intention", "intention", "The arrow from each particle."),
    e(Item::ParticleAge, 1, "age", "age", "Written below each particle."),
    e(
        Item::Capabilities,
        0,
        "Capabilities",
        "Capabilities",
        "Each capability is a function an entity runs. Pick one to see what it reads (green) and writes (orange), or scrub the phases to watch them run.",
    ),
    e(
        Item::Cap(Capability::CheckLocalPhases),
        1,
        "check local phases",
        "check phases",
        "Run by nodes and particles. Lit: the phases it compares.",
    ),
    e(Item::Cap(Capability::Sleep), 1, "sleep", "sleep", "Run by nodes and particles: zz marks the sleeper."),
    e(Item::Cap(Capability::MutateFields), 1, "mutate fields", "mutate fields", "Run by nodes. Lit: its fields."),
    e(
        Item::Cap(Capability::ResolveParticles),
        1,
        "resolve local particles' state & publish feedback",
        "resolve particles",
        "Run by nodes. Lit: what it observes, and the feedback it publishes.",
    ),
    e(Item::Cap(Capability::AdvancePhase), 1, "advance phase", "advance phase", "Run by nodes. Lit: its badge."),
    e(
        Item::Cap(Capability::MutateStateAndMove),
        1,
        "mutate state & move",
        "move",
        "Run by particles. Lit: the feedback it gathers and where it lands.",
    ),
    e(
        Item::Cap(Capability::FindVicinity),
        1,
        "find & publish new nodes within vicinity",
        "find vicinity",
        "Run by particles. Lit: its lines to its local nodes.",
    ),
    e(
        Item::Cap(Capability::PublishIntention),
        1,
        "publish new intention",
        "publish intention",
        "Run by particles. Lit: its arrow.",
    ),
    e(
        Item::Cap(Capability::AdvanceLocalPhase),
        1,
        "advance local phase",
        "advance local",
        "Run by particles. Lit: its badge.",
    ),
    e(
        Item::View,
        0,
        "View",
        "View",
        "Each node as a disc in the colour render gives it. Scrub the phases to watch the picture change.",
    ),
    e(
        Item::ViewAccumulate,
        1,
        "accumulate colors",
        "accumulate",
        "A line from each node to the local particle whose colour it took (ringed).",
    ),
    e(Item::ViewDisplay, 1, "display in renderer", "display", "The discs alone, as the screen would show them."),
    e(
        Item::Movement,
        0,
        "Movement",
        "Movement",
        "The movement loop, one step at a time, following one particle. Tap another particle to follow it. Green: read; orange: written; zz: slept.",
    ),
    e(Item::Step(Step::PublishIntention), 1, "1 publish intention", "1 publish", "Particles."),
    e(Item::Step(Step::ResolveIntentions), 1, "2 resolve intentions", "2 resolve intentions", "Nodes."),
    e(Item::Step(Step::ResolveFeedback), 1, "3 resolve feedback", "3 resolve feedback", "Particles."),
    e(Item::Step(Step::FindIntention), 1, "4 find intention", "4 find intention", "Particles."),
    e(Item::RunStep, 1, "run next step", "run >", "Runs the step marked >."),
    e(
        Item::Packet,
        0,
        "Packet",
        "Packet",
        "The same particles as headless packets: no ID, just values, each held as a copy by the 3 nodes of its locale (the lines). Only a packet's own step hands it to new nodes. Tap one to follow it.",
    ),
    e(
        Item::PacketPosition,
        1,
        "position",
        "position",
        "Each packet's x, y, written below it. Feedback is keyed by it.",
    ),
    e(
        Item::PacketIntention,
        1,
        "intention",
        "intention",
        "The arrow from each packet: its claim, whose 3 nearest nodes hold it.",
    ),
    e(Item::PacketPhase, 1, "phase", "phase", "The badge on each packet."),
    e(Item::PacketAge, 1, "age", "age", "Written below each packet."),
    e(
        Item::PacketHeld,
        1,
        "held by its locale",
        "held by",
        "Lines from each packet to the nodes holding a copy of it; each node's count of copies on its badge's left.",
    ),
    e(
        Item::PacketFeedback,
        1,
        "feedback for its position",
        "feedback",
        "The barriers each holder reports for the followed packet, found by its position.",
    ),
    e(
        Item::PacketPass,
        1,
        "run a pass",
        "pass >",
        "Every ready node gives feedback, every ready packet steps (each copy alike), every node remembers the packets claiming it.",
    ),
];

const RESET: Entry = e(Item::Reset, 1, "reset", "reset", "Back to the starting scene.");

const ENTITIES: [Item; 7] =
    [Item::Node, Item::Field, Item::Particle, Item::Capabilities, Item::View, Item::Movement, Item::Packet];
const NODE_COLORS: [u32; 4] = [0xe06c75, 0x98c379, 0x61afef, 0xe5c07b];
const FIELD_COLORS: [u32; 4] = [0x4fc3b5, 0xa77bf3, 0xf2a65a, 0x6aa9ff];
const READS: u32 = 0x7ee0a0;
const WRITES: u32 = 0xff8a2a;

/// The instance whose tags the panel holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Instance {
    Node(usize),
    Particle(usize),
}

pub struct Zoo3 {
    pub sim: Sim,
    /// The same scene as headless packets.
    packets: packet::World,
    /// The packet the zoo follows, by its values.
    followed: Option<Packet>,
    selected: Item,
    instance: Instance,
    time: f32,
    /// The step the loop runs next.
    next: Step,
    /// Entities that slept through the last step.
    slept: Vec<Id>,
    /// The tappable chips (menu and panel) as last drawn.
    hits: RefCell<Vec<(Rect, Item)>>,
    /// How far the panel is scrolled, in pixels.
    scroll: f32,
    /// The panel content's height as last drawn.
    content: Cell<f32>,
    /// Where the drag scrolling the panel last was.
    dragging: Option<f32>,
    /// Every operation over three phases of the starting scene, with the state after it.
    trace: Vec<(Op, Sim)>,
    /// Each operation's place along the scrubber, 0..1.
    marks: Vec<f32>,
    /// The operation the scrubber is on; None shows the live sim.
    scrub: Option<usize>,
    /// Is the scrubber expanded to show a point per operation?
    expanded: bool,
    /// Is a drag moving the scrubber?
    scrubbing: bool,
}

/// Where everything sits this frame.
#[derive(Clone, Copy)]
pub struct Areas {
    pub view: Rect,
    pub menu: Rect,
    panel: Rect,
    /// The phase scrubber, above the menu.
    scrub: Rect,
    /// The one text size of the strip.
    size: f32,
    /// Sim units to pixels.
    scale: f32,
    origin: Vec2,
}

impl Default for Zoo3 {
    fn default() -> Self {
        Zoo3 {
            sim: scene(),
            packets: packets(&scene()),
            followed: None,
            selected: Item::Node,
            instance: Instance::Node(1),
            time: 0.0,
            next: Step::PublishIntention,
            slept: Vec::new(),
            hits: RefCell::new(Vec::new()),
            scroll: 0.0,
            content: Cell::new(0.0),
            dragging: None,
            trace: Vec::new(),
            marks: Vec::new(),
            scrub: None,
            expanded: false,
            scrubbing: false,
        }
        .traced()
    }
}

/// Four nodes, several fields each, and a few particles at phase 0, one node a phase behind.
fn scene() -> Sim {
    let physics = Physics {
        arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 },
        barriers: vec![Barrier::bounds(Pos::new(-0.45, -0.45), Pos::new(1.95, 1.32), 1.0)],
        ..Physics::default()
    };
    let mut sim = Sim::new(physics, 20_261_210, |i| NODE_COLORS[i % NODE_COLORS.len()]);
    let fields: [&[(f32, f32, f32)]; 4] = [
        &[(0.025, 0.01, 0.9), (0.0, -0.02, 0.55)],
        &[(-0.015, 0.02, 0.95), (0.022, 0.0, 0.7), (0.0, -0.012, 0.45)],
        &[(0.018, -0.018, 0.8)],
        &[(-0.025, 0.0, 0.9), (0.008, 0.022, 0.55)],
    ];
    for (node, list) in fields.iter().enumerate() {
        for &(x, y, reach) in *list {
            sim.add_field(node, Pos::new(x, y), reach);
        }
    }
    // Random headings at a quarter of a node spacing per phase.
    for &(x, y, color) in &[
        (0.2, 0.15, 0xdeb76e),
        (0.85, 0.3, 0x2a69c5),
        (1.2, 0.7, 0xdeb76e),
        (0.55, 0.55, 0x9aa6c8),
        (1.4, 0.15, 0x2a69c5),
    ] {
        sim.add_wanderer(Pos::new(x, y), color);
    }
    for (i, phase) in [1, 0, 1, 1].into_iter().enumerate() {
        sim.nodes[i].phase = phase;
    }
    sim
}

/// The scene's particles as packets in the same nodes, phases and fields.
fn packets(sim: &Sim) -> packet::World {
    let mut w = packet::World::new(sim.physics.clone());
    for (i, n) in sim.nodes.iter().enumerate() {
        w.nodes[i].phase = n.phase;
        w.nodes[i].fields = n.fields.iter().map(|f| packet::Field { push: f.effect.push, reach: f.reach }).collect();
    }
    for p in &sim.particles {
        w.add(Packet::new(p.position, p.heading, p.color));
    }
    w
}

fn entry(item: Item) -> &'static Entry {
    if item == Item::Reset { &RESET } else { TREE.iter().find(|t| t.item == item).expect("item in tree") }
}

/// The entity an item belongs to (an entity belongs to itself).
fn entity_of(item: Item) -> Item {
    if item == Item::Reset {
        return Item::Movement;
    }
    let i = TREE.iter().position(|t| t.item == item).expect("item in tree");
    TREE[..=i].iter().rev().find(|t| t.depth == 0).expect("an entity").item
}

/// An entity's items below it, in order.
fn children(entity: Item) -> Vec<Item> {
    let i = TREE.iter().position(|t| t.item == entity).expect("entity in tree");
    let mut items: Vec<Item> = TREE[i + 1..].iter().take_while(|t| t.depth > 0).map(|t| t.item).collect();
    if entity == Item::Movement {
        items.push(Item::Reset);
    }
    items
}

/// What a step reads and writes, as items of the menu.
fn reads_writes(step: Step) -> (&'static [Item], &'static [Item]) {
    match step {
        Step::PublishIntention => (&[Item::ParticleIntention], &[Item::ParticleNodes]),
        Step::ResolveIntentions => (
            &[Item::NodePhase, Item::ParticleNodes, Item::ParticleIntention, Item::ParticlePhase],
            &[Item::NodeParticles, Item::NodeIntentions, Item::NodeFeedback, Item::NodePhase],
        ),
        Step::ResolveFeedback => (
            &[Item::NodeFeedback, Item::NodePhase, Item::ParticlePhase],
            &[Item::ParticleFeedback, Item::ParticlePosition, Item::ParticleAge],
        ),
        Step::FindIntention => {
            (&[Item::ParticlePosition, Item::ParticleFeedback], &[Item::ParticleIntention, Item::ParticlePhase])
        }
    }
}

/// What a capability reads and writes, as items of the menu.
fn cap_reads_writes(c: Capability) -> (&'static [Item], &'static [Item]) {
    match c {
        Capability::CheckLocalPhases => (&[Item::NodePhase, Item::ParticlePhase, Item::ParticleNodes], &[]),
        Capability::Sleep => (&[], &[]),
        Capability::MutateFields => (&[Item::NodeFields, Item::FieldEffect], &[Item::NodeFields]),
        Capability::ResolveParticles => (
            &[Item::ParticleNodes, Item::ParticleIntention, Item::ParticlePhase],
            &[Item::NodeParticles, Item::NodeIntentions, Item::NodeFeedback],
        ),
        Capability::AdvancePhase => (&[], &[Item::NodePhase]),
        Capability::MutateStateAndMove => (
            &[Item::NodeFeedback, Item::ParticlePhase],
            &[Item::ParticleFeedback, Item::ParticlePosition, Item::ParticleAge],
        ),
        Capability::FindVicinity => (&[Item::ParticlePosition], &[Item::ParticleNodes]),
        Capability::PublishIntention => (&[Item::ParticlePosition], &[Item::ParticleIntention]),
        Capability::AdvanceLocalPhase => (&[], &[Item::ParticlePhase]),
    }
}

/// Which entities run a capability: (nodes, particles).
fn users(c: Capability) -> (bool, bool) {
    match c {
        Capability::CheckLocalPhases | Capability::Sleep => (true, true),
        Capability::MutateFields | Capability::ResolveParticles | Capability::AdvancePhase => (true, false),
        _ => (false, true),
    }
}

/// The phase scrubber's bands: three phases.
const BANDS: u32 = 3;

/// Where each operation of a trace sits along the scrubber, 0..1: its phase's band, then its
/// order among that band's operations.
fn marks(trace: &[(Op, Sim)]) -> Vec<f32> {
    let base = trace.iter().map(|t| t.0.phase).min().unwrap_or(0);
    let band = |op: &Op| (op.phase - base).min(BANDS - 1) as usize;
    let mut counts = [0usize; BANDS as usize];
    for (op, _) in trace {
        counts[band(op)] += 1;
    }
    let mut seen = [0usize; BANDS as usize];
    trace
        .iter()
        .map(|(op, _)| {
            let b = band(op);
            let rank = seen[b];
            seen[b] += 1;
            (b as f32 + (rank as f32 + 0.5) / counts[b].max(1) as f32) / BANDS as f32
        })
        .collect()
}

impl Zoo3 {
    fn traced(mut self) -> Self {
        self.trace = v3::trace(&scene(), BANDS);
        self.marks = marks(&self.trace);
        self
    }

    /// The state shown: the scrubbed operation's, else the live sim.
    fn world(&self) -> &Sim {
        match self.scrub {
            Some(k) => &self.trace[k].1,
            None => &self.sim,
        }
    }

    /// The scrubbed operation (expanded only: collapsed, the scrubber steps whole phases).
    fn op(&self) -> Option<Op> {
        if !self.expanded {
            return None;
        }
        self.scrub.map(|k| self.trace[k].0)
    }

    /// The trace's lowest phase.
    fn base(&self) -> u32 {
        self.trace.iter().map(|t| t.0.phase).min().unwrap_or(0)
    }

    /// The band (0..3) an operation falls in.
    fn band(&self, k: usize) -> u32 {
        (self.trace[k].0.phase - self.base()).min(BANDS - 1)
    }

    /// The end of band `b`: the operation after which every entity has run that phase.
    fn band_end(&self, b: u32) -> Option<usize> {
        (0..self.trace.len()).rev().find(|&k| self.band(k) == b)
    }

    fn entity(&self) -> Item {
        entity_of(self.selected)
    }

    /// What the lens lights: the selected capability's or step's reads and writes; Movement's next
    /// step otherwise.
    fn lens(&self) -> Option<(&'static [Item], &'static [Item])> {
        match self.selected {
            Item::Cap(c) => Some(cap_reads_writes(c)),
            Item::Step(s) => Some(reads_writes(s)),
            _ if self.entity() == Item::Movement => Some(reads_writes(self.next)),
            _ => None,
        }
    }

    /// Movement and Capabilities show nodes and particles together.
    fn joint(&self) -> bool {
        matches!(self.entity(), Item::Movement | Item::Capabilities)
    }

    /// The particle Movement or a capability follows.
    fn focus(&self) -> Option<usize> {
        match self.instance {
            Instance::Particle(j) if self.joint() => Some(j),
            _ => None,
        }
    }

    /// Does particle `j` show its relations (all of them, except while one is followed)?
    fn follows(&self, j: usize) -> bool {
        self.focus().is_none_or(|f| f == j)
    }

    /// Is `entity` shown in full (selected, or alongside the others in Movement and Capabilities)?
    fn full(&self, entity: Item) -> bool {
        self.entity() == entity
            || (self.joint() && entity != Item::Field)
            || (entity == Item::Field && self.selected == Item::Cap(Capability::MutateFields))
    }

    /// Is this property's overlay drawn: selected, or lit by the lens?
    fn on(&self, item: Item) -> bool {
        self.selected == item || self.lens().is_some_and(|(r, w)| r.contains(&item) || w.contains(&item))
    }

    /// The highlight for `item`: a pulse if it's selected; else the lens's colour.
    fn lit(&self, item: Item) -> Option<u32> {
        if self.selected == item {
            return Some(overlay::pulse(self.time));
        }
        let (reads, writes) = self.lens()?;
        if writes.contains(&item) {
            Some(WRITES)
        } else if reads.contains(&item) {
            Some(READS)
        } else {
            None
        }
    }

    /// Did this entity sleep: through Movement's last step, or in the scrubbed operation?
    fn slept(&self, id: Id) -> bool {
        if let Some(op) = self.op() {
            let w = self.world();
            let ran = match op.entity {
                Entity::Node(i) => w.nodes[i].id,
                Entity::Particle(j) => w.particles[j].id,
            };
            return op.capability == Capability::Sleep && ran == id;
        }
        self.entity() == Item::Movement && self.slept.contains(&id)
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
    }

    /// A pass of the packets. The zoo keeps following its packet by working out, as any copy
    /// would, where its step takes it.
    fn run_pass(&mut self) {
        let next = self.followed().map(|p| if self.packets.packet_ready(&p) { self.packets.step(&p) } else { p });
        self.packets.pass();
        self.followed = next;
    }

    /// The followed packet (the first, until one is tapped).
    fn followed(&self) -> Option<Packet> {
        let list = self.packets.packets();
        self.followed.filter(|p| list.contains(p)).or_else(|| list.first().copied())
    }

    fn run_step(&mut self) {
        let updated = self.sim.step(self.next);
        let ids: Vec<Id> = if self.next == Step::ResolveIntentions {
            self.sim.nodes.iter().map(|n| n.id).collect()
        } else {
            self.sim.particles.iter().map(|p| p.id).collect()
        };
        self.slept = ids.into_iter().zip(updated).filter(|(_, u)| !u).map(|(id, _)| id).collect();
        self.next = self.next.next();
    }

    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.5);
        let portrait = s.size.y > s.size.x;
        // The strip: the bottom fifth.
        let strip_h = (s.size.y * 0.2).max(s.em(7.5));
        let width = s.size.x - 2.0 * g;
        let top = s.size.y - g - strip_h;
        let menu_w = (width - g) * if portrait { 0.5 } else { 0.42 };
        let menu = Rect::new(Vec2::new(g, top), Vec2::new(menu_w, strip_h));
        let panel = Rect::new(Vec2::new(g * 2.0 + menu_w, top), Vec2::new(width - g - menu_w, strip_h));
        let size = (strip_h / 7.0).clamp(s.em(0.5), s.em(1.1));
        // The phase scrubber: in the menu's column, just above it.
        let lanes = (self.sim.nodes.len() + self.sim.particles.len()) as f32;
        let scrub_h = s.em(2.4) + if self.expanded { lanes * s.em(0.62) + s.em(0.3) } else { 0.0 };
        let scrub = Rect::new(Vec2::new(g, top - g - scrub_h), Vec2::new(menu_w, scrub_h));
        let view = Rect::new(Vec2::splat(g), Vec2::new(width, scrub.min.y - 2.0 * g));
        // Fit the bounds, or else the nodes padded by their fields' reach.
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for c in self.sim.physics.barriers.iter().flat_map(|b| &b.polygon().corners) {
            lo = lo.min(Vec2::new(c.x, c.y) - Vec2::splat(0.08));
            hi = hi.max(Vec2::new(c.x, c.y) + Vec2::splat(0.08));
        }
        for n in self.sim.nodes.iter().filter(|_| self.sim.physics.barriers.is_empty()) {
            let reach = n.fields.iter().map(|f| f.reach).fold(0.3, f32::max) * 0.8;
            let p = Vec2::new(n.position.x, n.position.y);
            lo = lo.min(p - Vec2::splat(reach));
            hi = hi.max(p + Vec2::splat(reach));
        }
        let scale = (view.size.x / (hi.x - lo.x)).min(view.size.y / (hi.y - lo.y));
        let origin = view.center() - (lo + hi) * 0.5 * scale;
        Areas { view, menu, panel, scrub, size, scale, origin }
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas) {
        if a.scrub.contains(p) {
            if self.scrub_toggle(a).contains(p) {
                self.expanded = !self.expanded;
                // Collapsing keeps the phase, at its end.
                if !self.expanded {
                    self.scrub = self.scrub.and_then(|k| self.band_end(self.band(k)));
                }
            } else {
                self.scrub_to(p.x, a);
            }
            return;
        }
        let hit = self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|h| h.1);
        if let Some(item) = hit {
            // Movement runs the live sim; everything else keeps the scrubbed state.
            if entity_of(item) == Item::Movement {
                self.scrub = None;
            }
            match item {
                Item::RunStep => self.run_step(),
                Item::PacketPass => self.run_pass(),
                Item::Reset => {
                    self.sim = scene();
                    self.packets = packets(&self.sim);
                    self.followed = None;
                    self.next = Step::PublishIntention;
                    self.slept.clear();
                }
                _ => self.select(item),
            }
            return;
        }
        if a.view.contains(p) && self.entity() == Item::Packet {
            let near = |at: Pos| to_screen(a, at).distance(p);
            let reach = (a.scale * 0.1).max(a.size * 1.6);
            let list = self.packets.packets();
            if let Some(k) = (0..list.len())
                .filter(|&k| near(list[k].position) < reach)
                .min_by(|&x, &y| near(list[x].position).total_cmp(&near(list[y].position)))
            {
                self.followed = Some(list[k]);
                self.scroll = 0.0;
            }
            return;
        }
        if a.view.contains(p)
            && let Some(instance) = self.instance_at(a, p)
        {
            if self.joint() {
                // Movement follows a particle; a node can't be followed.
                if let Instance::Particle(_) = instance {
                    self.instance = instance;
                }
                return;
            }
            self.instance = instance;
            // Tapping an instance of another entity selects that entity.
            match instance {
                Instance::Node(_) if !matches!(self.entity(), Item::Node | Item::Field) => self.selected = Item::Node,
                Instance::Particle(_) if self.entity() != Item::Particle => self.selected = Item::Particle,
                _ => {}
            }
            self.scroll = 0.0;
        }
    }

    pub fn pointer(&mut self, _p: Pointer, _a: &Areas) {}

    /// Dragging in the panel scrolls it; dragging along the scrubber moves it.
    pub fn drag(&mut self, input: Input, a: &Areas) {
        match input {
            Input::DragStart(p) if a.panel.contains(p) => self.dragging = Some(p.y),
            Input::DragStart(p) if a.scrub.contains(p) && !self.scrub_toggle(a).contains(p) => {
                self.scrubbing = true;
                self.scrub_to(p.x, a);
            }
            Input::Drag(p) if self.scrubbing => self.scrub_to(p.x, a),
            Input::DragEnd(_) if self.scrubbing => self.scrubbing = false,
            Input::Drag(p) => {
                if let Some(last) = self.dragging {
                    let room = (self.content.get() - a.panel.size.y).max(0.0);
                    self.scroll = (self.scroll - (p.y - last)).clamp(0.0, room);
                    self.dragging = Some(p.y);
                }
            }
            Input::DragEnd(_) => self.dragging = None,
            _ => {}
        }
    }

    /// The scrubber's track: where its phases lie, left to right.
    fn scrub_track(&self, a: &Areas) -> Rect {
        let r = a.scrub;
        let pad = a.size * 1.2;
        let toggle = self.scrub_toggle(a);
        Rect::new(Vec2::new(r.min.x + pad, r.min.y), Vec2::new(toggle.min.x - pad * 0.6 - r.min.x - pad, r.size.y))
    }

    /// The chip expanding or collapsing the scrubber.
    fn scrub_toggle(&self, a: &Areas) -> Rect {
        let r = a.scrub;
        let side = a.size * 1.7;
        Rect::new(Vec2::new(r.max().x - side - a.size * 0.5, r.min.y + a.size * 0.35), Vec2::splat(side))
    }

    /// Moves the scrubber to the operation nearest `x`, and shows it: its capability selected, its
    /// entity the subject.
    fn scrub_to(&mut self, x: f32, a: &Areas) {
        let track = self.scrub_track(a);
        let t = ((x - track.min.x) / track.size.x).clamp(0.0, 1.0);
        if !self.expanded {
            // Collapsed: the nearest phase, at its end; the selection stays.
            let b = ((t * BANDS as f32) as u32).min(BANDS - 1);
            if let Some(k) = self.band_end(b) {
                self.scrub = Some(k);
            }
            return;
        }
        let Some(k) =
            (0..self.marks.len()).min_by(|&i, &j| (self.marks[i] - t).abs().total_cmp(&(self.marks[j] - t).abs()))
        else {
            return;
        };
        if self.scrub != Some(k) {
            self.scroll = 0.0;
        }
        self.scrub = Some(k);
        let op = self.trace[k].0;
        self.selected = Item::Cap(op.capability);
        self.instance = match op.entity {
            Entity::Node(i) => Instance::Node(i),
            Entity::Particle(j) => Instance::Particle(j),
        };
    }

    fn select(&mut self, item: Item) {
        let (before, after) = (self.entity(), entity_of(item));
        if before != after || after != Item::Movement {
            self.scroll = 0.0;
        }
        self.selected = item;
        // Keep the panel's instance matched to the entity: Movement follows a particle.
        match (after, self.instance) {
            (Item::Particle | Item::Movement, Instance::Node(_)) => self.instance = Instance::Particle(0),
            (Item::Node | Item::Field | Item::View, Instance::Particle(_)) => self.instance = Instance::Node(1),
            _ => {}
        }
        // A capability's subject is an entity that runs it.
        if let Item::Cap(c) = item {
            match (users(c), self.instance) {
                ((false, true), Instance::Node(_)) => self.instance = Instance::Particle(0),
                ((true, false), Instance::Particle(_)) => self.instance = Instance::Node(1),
                _ => {}
            }
        }
    }

    /// The particle or node under `p`: particles first, as they float over the nodes.
    fn instance_at(&self, a: &Areas, p: Vec2) -> Option<Instance> {
        let near = |at: Pos| to_screen(a, at).distance(p);
        let reach = (a.scale * 0.1).max(a.size * 1.6);
        let particle =
            (0..self.world().particles.len()).filter(|&j| near(self.world().particles[j].position) < reach).min_by(
                |&x, &y| near(self.world().particles[x].position).total_cmp(&near(self.world().particles[y].position)),
            );
        if let Some(j) = particle {
            return Some(Instance::Particle(j));
        }
        self.world().nodes.iter().position(|n| near(n.position) < a.scale * 0.35).map(Instance::Node)
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_fields(shapes, a, s);
        self.draw_view(shapes, a, s);
        self.draw_bounds(shapes, a, s);
        if self.entity() == Item::Packet {
            self.draw_packets(shapes, a, s);
        } else {
            self.draw_lines(shapes, a, s);
            self.draw_nodes(shapes, a, s);
            self.draw_particles(shapes, a, s);
        }
        let size = self.strip_size(shapes, a);
        self.hits.borrow_mut().clear();
        self.draw_scrubber(shapes, a, s);
        self.draw_menu(shapes, a, s, size);
        self.draw_panel(shapes, a, s, size);
    }

    fn draw_fields(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Field);
        for (i, n) in self.world().nodes.iter().enumerate() {
            let c = to_screen(a, n.position);
            let own = self.selected == Item::NodeFields && self.instance == Instance::Node(i);
            for (k, f) in n.fields.iter().enumerate() {
                let color = FIELD_COLORS[k % FIELD_COLORS.len()];
                let alpha = if full || own { 0.32 } else { 0.1 };
                overlay::region(shapes, c, f.reach * a.scale, color, alpha);
                if own {
                    let l = overlay::pulse(self.time);
                    shapes.circle(c, f.reach * a.scale, rgba(l, 0.0)).outline(s.em(0.06), rgba(l, 0.6));
                }
                if full {
                    let push = Vec2::new(f.effect.push.x, f.effect.push.y);
                    let color = self.lit(Item::FieldEffect).unwrap_or(color);
                    overlay::drift(shapes, c, f.reach * a.scale, push, self.time + k as f32 * 0.37, color, s.em(0.11));
                }
            }
        }
    }

    /// Lines and arrows between entities: who is local to whom, intentions and feedback.
    fn draw_lines(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let sim = self.world();
        let thin = s.em(0.06);
        let followed = |id: Id| sim.particles.iter().position(|p| p.id == id).is_some_and(|j| self.follows(j));
        if let Instance::Node(i) = self.instance {
            let node = &sim.nodes[i];
            let at = to_screen(a, node.position);
            if self.on(Item::NodeParticles) || self.on(Item::NodeIntentions) {
                let lit = self.lit(Item::NodeParticles).or(self.lit(Item::NodeIntentions));
                for p in node.particles.iter().filter_map(|id| sim.particle(*id)) {
                    overlay::line(shapes, to_screen(a, p.position), at, thin, rgba(lit.unwrap_or(p.color), 0.7));
                }
            }
            if self.on(Item::NodeIntentions) {
                let color = self.lit(Item::NodeIntentions).unwrap_or(INK);
                for it in &node.intentions {
                    if let Some(p) = sim.particle(it.particle) {
                        let (from, to) = (to_screen(a, p.position), to_screen(a, it.target));
                        overlay::arrow(shapes, from, to, s.em(0.08), rgba(color, 0.9));
                    }
                }
            }
        }
        // A node's feedback, drawn from each particle to the position proposed to it: the
        // selected node's, or (while Movement lights it) every node's for the followed particle.
        if self.on(Item::NodeFeedback) {
            let color = self.lit(Item::NodeFeedback).unwrap_or(INK);
            for (i, n) in sim.nodes.iter().enumerate() {
                if matches!(self.instance, Instance::Node(k) if k != i) {
                    continue;
                }
                for f in n.feedback.iter().filter(|f| followed(f.particle)) {
                    self.contacts(shapes, a, s, &f.contacts, n.position, color);
                }
            }
        }
        for (j, p) in sim.particles.iter().enumerate() {
            if !self.follows(j) {
                continue;
            }
            let at = to_screen(a, p.position);
            if self.on(Item::ParticleNodes) || self.focus() == Some(j) {
                let color = self.lit(Item::ParticleNodes).unwrap_or(p.color);
                for n in p.nodes.iter().filter_map(|id| sim.node_index(*id)) {
                    overlay::line(shapes, at, to_screen(a, sim.nodes[n].position), thin, rgba(color, 0.6));
                }
            }
            if self.on(Item::ParticleFeedback) {
                let color = self.lit(Item::ParticleFeedback).unwrap_or(INK);
                for f in &p.feedback {
                    if let Some(n) = sim.node_index(f.node) {
                        self.contacts(shapes, a, s, &f.contacts, sim.nodes[n].position, color);
                    }
                }
            }
            // Where it will travel once its local nodes are ready, deflecting off what they report.
            if self.full(Item::Particle)
                && let Some(path) = sim.plan(j)
            {
                let color = self.lit(Item::ParticlePosition).unwrap_or(p.color);
                for w in path.windows(2) {
                    overlay::line(shapes, to_screen(a, w[0]), to_screen(a, w[1]), s.em(0.05), rgba(color, 0.5));
                }
                if let Some(end) = path.last() {
                    let at = to_screen(a, *end);
                    shapes.circle(at, s.em(0.14), rgba(color, 0.0)).outline(s.em(0.04), rgba(color, 0.6));
                }
            }
            if self.full(Item::Particle) {
                let color = self.lit(Item::ParticleIntention).unwrap_or(p.color);
                overlay::arrow(shapes, at, to_screen(a, p.intention), s.em(0.1), rgba(color, 0.95));
            }
        }
    }

    /// Barriers a node reports: at each contact, a short stroke along the barrier with a tick
    /// toward its open side, and a thin line on to the node.
    fn contacts(&self, shapes: &mut Shapes, a: &Areas, s: Screen, contacts: &[v3::Contact], node: Pos, color: u32) {
        for c in contacts {
            let at = to_screen(a, c.point);
            let n = Vec2::new(c.normal.x, c.normal.y);
            let along = n.perp() * s.em(0.7);
            overlay::line(shapes, at - along, at + along, s.em(0.1), rgba(color, 0.9));
            overlay::line(shapes, at, at + n * s.em(0.4), s.em(0.05), rgba(color, 0.9));
            overlay::line(shapes, at, to_screen(a, node), s.em(0.03), rgba(color, 0.35));
        }
    }

    /// The outer bounds: the barrier around everything.
    fn draw_bounds(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        for b in &self.world().physics.barriers {
            let corners = &b.polygon().corners;
            for (k, &c) in corners.iter().enumerate() {
                let next = corners[(k + 1) % corners.len()];
                overlay::line(shapes, to_screen(a, c), to_screen(a, next), s.em(0.12), rgba(MUTED, 0.7));
            }
        }
    }

    /// Each node's colour as render gives it: the last fold of that node up to the scrubbed
    /// operation, or a fold of the live state.
    fn view_colors(&self) -> Vec<(u32, Option<usize>)> {
        let w = self.world();
        (0..w.nodes.len())
            .map(|i| {
                let folded = self.scrub.and_then(|k| {
                    self.trace[..=k]
                        .iter()
                        .rev()
                        .find(|(op, _)| op.entity == Entity::Node(i) && op.capability == Capability::ResolveParticles)
                });
                let at = folded.map_or(w, |t| &t.1);
                let winner = v3::render::winner(at, i).and_then(|j| w.particle(at.particles[j].id).map(|_| j));
                (v3::render::fold(at, i), winner)
            })
            .collect()
    }

    /// The view: each node as a disc in its render colour.
    fn draw_view(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if self.entity() != Item::View {
            return;
        }
        let w = self.world();
        for (i, (color, winner)) in self.view_colors().into_iter().enumerate() {
            let c = to_screen(a, w.nodes[i].position);
            shapes.circle(c, a.scale * 0.5, rgba(color, 0.9)).outline(s.em(0.04), rgba(BACKDROP, 1.0));
            if self.selected == Item::ViewAccumulate
                && let Some(j) = winner
            {
                let p = to_screen(a, w.particles[j].position);
                let l = overlay::pulse(self.time);
                overlay::line(shapes, c, p, s.em(0.06), rgba(l, 0.9));
                shapes.circle(p, s.em(0.45), rgba(l, 0.0)).outline(s.em(0.08), rgba(l, 0.9));
            }
        }
    }

    fn draw_nodes(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Node);
        for (i, n) in self.world().nodes.iter().enumerate() {
            let c = to_screen(a, n.position);
            if !full {
                shapes.circle(c, s.em(0.16), rgba(INK, 0.45));
                continue;
            }
            let overlay = shapes.circle(c, s.em(0.7), rgba(n.color, 0.45));
            if let Some(l) = self.lit(Item::NodeColor) {
                overlay.outline(s.em(0.1), rgba(l, 1.0));
            }
            if self.instance == Instance::Node(i) {
                let ring = overlay::pulse(self.time);
                shapes.circle(c, s.em(1.0), rgba(ring, 0.0)).outline(s.em(0.1), rgba(ring, 0.8));
            }
            // The node itself: an immaterial point.
            shapes.circle(c, s.em(0.22), rgba(INK, 1.0));
            let at = c + Vec2::new(s.em(0.75), -s.em(0.75));
            overlay::badge(shapes, at, &n.phase.to_string(), s.em(0.8), self.lit(Item::NodePhase));
            if self.on(Item::NodePosition) {
                let text = format!("{:.2}, {:.2}", n.position.x, n.position.y);
                let ink = self.lit(Item::NodePosition).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, s.em(1.3)), s.em(0.65), &text, rgba(ink, 1.0));
            }
            if self.slept(n.id) {
                zz(shapes, c + Vec2::new(-s.em(0.85), -s.em(0.8)), s.em(0.7));
            }
        }
    }

    fn draw_particles(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Particle);
        for (j, p) in self.world().particles.iter().enumerate() {
            let c = to_screen(a, p.position);
            if !full || !self.follows(j) {
                shapes.circle(c, s.em(0.2), rgba(p.color, 0.4));
                continue;
            }
            let blob = shapes.circle(c, s.em(0.32), rgba(p.color, 0.95));
            if let Some(l) = self.lit(Item::ParticleColor) {
                blob.outline(s.em(0.08), rgba(l, 1.0));
            }
            if self.instance == Instance::Particle(j) {
                let ring = overlay::pulse(self.time);
                shapes.circle(c, s.em(0.62), rgba(ring, 0.0)).outline(s.em(0.1), rgba(ring, 0.9));
            }
            if let Some(l) = self.lit(Item::ParticlePosition) {
                shapes.circle(c, s.em(0.12), rgba(l, 1.0));
            }
            let at = c + Vec2::new(s.em(0.55), -s.em(0.55));
            overlay::badge(shapes, at, &p.phase.to_string(), s.em(0.65), self.lit(Item::ParticlePhase));
            let ink = self.lit(Item::ParticleId).unwrap_or(MUTED);
            shapes.text(c + Vec2::new(0.0, s.em(0.95)), s.em(0.6), &p.id.name(), rgba(ink, 1.0));
            let mut below = s.em(1.7);
            if self.on(Item::ParticlePosition) {
                let text = format!("{:.2}, {:.2}", p.position.x, p.position.y);
                let ink = self.lit(Item::ParticlePosition).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &text, rgba(ink, 1.0));
                below += s.em(0.75);
            }
            if self.on(Item::ParticleAge) {
                let ink = self.lit(Item::ParticleAge).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &format!("age {}", p.age), rgba(ink, 1.0));
            }
            if self.slept(p.id) {
                zz(shapes, c + Vec2::new(-s.em(0.6), -s.em(0.55)), s.em(0.6));
            }
        }
    }

    /// Packets: nodes as points with their phase and how many copies they hold; each packet as a
    /// dot with lines to its holders, its intention, phase and age; the followed one ringed, with
    /// its holders' feedback for its position.
    fn draw_packets(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let w = &self.packets;
        let followed = self.followed();
        let thin = s.em(0.06);
        for p in w.packets() {
            let at = to_screen(a, p.position);
            let color = self.lit(Item::PacketHeld).unwrap_or(p.color);
            let alpha = if followed == Some(p) { 0.8 } else { 0.35 };
            for k in w.locale(&p) {
                overlay::line(shapes, at, to_screen(a, w.nodes[k].position), thin, rgba(color, alpha));
            }
        }
        if let Some(p) = followed
            && self.on(Item::PacketFeedback)
        {
            let color = self.lit(Item::PacketFeedback).unwrap_or(INK);
            for k in w.locale(&p) {
                let n = &w.nodes[k];
                if let Some(f) = n.feedback.iter().find(|f| f.at == p.position && f.phase == p.phase) {
                    self.contacts(shapes, a, s, &f.contacts, n.position, color);
                }
            }
        }
        for (i, n) in w.nodes.iter().enumerate() {
            let c = to_screen(a, n.position);
            shapes.circle(c, s.em(0.7), rgba(self.sim.nodes[i].color, 0.3));
            shapes.circle(c, s.em(0.22), rgba(INK, 1.0));
            overlay::badge(shapes, c + Vec2::new(s.em(0.75), -s.em(0.75)), &n.phase.to_string(), s.em(0.8), None);
            let held = format!("{} held", n.held.len());
            let ink = self.lit(Item::PacketHeld).unwrap_or(MUTED);
            shapes.text(c + Vec2::new(0.0, s.em(1.2)), s.em(0.6), &held, rgba(ink, 1.0));
        }
        for p in w.packets() {
            let c = to_screen(a, p.position);
            let color = self.lit(Item::PacketIntention).unwrap_or(p.color);
            overlay::arrow(shapes, c, to_screen(a, p.intention), s.em(0.1), rgba(color, 0.95));
            shapes.circle(c, s.em(0.32), rgba(p.color, 0.95));
            if followed == Some(p) {
                let ring = overlay::pulse(self.time);
                shapes.circle(c, s.em(0.62), rgba(ring, 0.0)).outline(s.em(0.1), rgba(ring, 0.9));
            }
            overlay::badge(
                shapes,
                c + Vec2::new(s.em(0.55), -s.em(0.55)),
                &p.phase.to_string(),
                s.em(0.65),
                self.lit(Item::PacketPhase),
            );
            let mut below = s.em(1.0);
            if self.on(Item::PacketPosition) {
                let ink = self.lit(Item::PacketPosition).unwrap_or(INK);
                let text = format!("{:.2}, {:.2}", p.position.x, p.position.y);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &text, rgba(ink, 1.0));
                below += s.em(0.75);
            }
            if self.on(Item::PacketAge) {
                let ink = self.lit(Item::PacketAge).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &format!("age {}", p.age), rgba(ink, 1.0));
            }
        }
    }

    /// The pass and reset chips for packets, in the panel.
    fn packet_controls(&self, shapes: &mut Shapes, f: &mut Flow) {
        let size = f.size;
        let h = size * 1.6;
        let mut x = f.left;
        let mut hits = self.hits.borrow_mut();
        for item in [Item::PacketPass, Item::Reset] {
            let label = entry(item).short;
            let w = shapes.text_width(size, label) + size * 1.1;
            let r = Rect::new(Vec2::new(x, f.y - h * 0.5), Vec2::new(w, h));
            if f.shows(f.y, h) {
                shapes
                    .rounded_rect(r.center(), r.size, size * 0.4, rgba(SURFACE, 1.0))
                    .outline(size * 0.08, rgba(NOTE_INK, 0.85));
                shapes.text(r.center(), size, label, rgba(NOTE_INK, 1.0));
                hits.push((r, item));
            }
            x += w + size * 0.4;
        }
        f.y += h + size * 0.4;
    }

    /// The followed packet's tags, and what each of its holders has for it.
    fn packet_rows(&self) -> Vec<(Item, &'static str, Vec<String>)> {
        let w = &self.packets;
        let pt = |p: Pos| format!("{:.2}, {:.2}", p.x, p.y);
        let mut rows = Vec::new();
        let Some(p) = self.followed() else { return rows };
        rows.push((Item::PacketPosition, "position", vec![pt(p.position)]));
        rows.push((Item::PacketIntention, "intention", vec![pt(p.intention)]));
        rows.push((Item::PacketPhase, "phase", vec![p.phase.to_string()]));
        rows.push((Item::PacketAge, "age", vec![p.age.to_string()]));
        rows.push((Item::Packet, "color", vec![format!("#{:06x}", p.color)]));
        let names = w.locale(&p).into_iter().map(|k| self.sim.nodes[k].id.name()).collect();
        rows.push((Item::PacketHeld, "held by", names));
        rows.push((
            Item::PacketHeld,
            "ready",
            vec![if w.packet_ready(&p) { "yes" } else { "waiting on feedback" }.into()],
        ));
        for k in w.locale(&p) {
            let n = &w.nodes[k];
            let mut items =
                vec![self.sim.nodes[k].id.name(), format!("phase {}", n.phase), format!("{} held", n.held.len())];
            match n.feedback.iter().find(|f| f.at == p.position && f.phase == p.phase) {
                Some(f) => {
                    let mut parts: Vec<String> =
                        f.contacts.iter().map(|c| format!("barrier at {}", pt(c.point))).collect();
                    if parts.is_empty() {
                        parts.push("clear".into());
                    }
                    if f.push.length() > 1e-6 {
                        parts.push(format!("push {}", pt(f.push)));
                    }
                    items.push(format!("feedback @{}: {}", f.phase, parts.join("; ")));
                }
                None => items.push("no feedback yet".into()),
            }
            rows.push((Item::PacketFeedback, "holder", items));
        }
        rows
    }

    /// The phase scrubber: a track over three phases with a notch each; expanded, a lane per
    /// entity with a point per operation it runs. The handle sits on the scrubbed operation.
    fn draw_scrubber(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let r = a.scrub;
        shapes.rounded_rect(r.center(), r.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let track = self.scrub_track(a);
        let x_at = |t: f32| track.min.x + t * track.size.x;
        let y = r.min.y + s.em(0.9);
        let (left, right) = (Vec2::new(track.min.x, y), Vec2::new(track.max().x, y));
        overlay::line(shapes, left, right, s.em(0.08), rgba(MUTED, 0.7));
        let base = self.base();
        for b in 0..=BANDS {
            let x = x_at(b as f32 / BANDS as f32);
            let h = s.em(0.25);
            overlay::line(shapes, Vec2::new(x, y - h), Vec2::new(x, y + h), s.em(0.04), rgba(MUTED, 0.6));
        }
        let current = self.scrub.map(|k| base + self.band(k));
        for b in 0..BANDS {
            let x = x_at((b as f32 + 0.5) / BANDS as f32);
            let h = s.em(0.4);
            let on = current == Some(base + b);
            let ink = if on { INK } else { NOTE_INK };
            overlay::line(shapes, Vec2::new(x, y - h), Vec2::new(x, y + h), s.em(0.1), rgba(ink, 0.9));
            let label = format!("phase {}", base + b);
            shapes.text(Vec2::new(x, y + s.em(0.9)), s.em(0.6), &label, rgba(if on { INK } else { MUTED }, 1.0));
        }
        let t = self.scrub_toggle(a);
        shapes
            .rounded_rect(t.center(), t.size, s.em(0.3), rgba(SURFACE, 1.0))
            .outline(s.em(0.06), rgba(NOTE_INK, 0.85));
        shapes.text(t.center(), s.em(0.9), if self.expanded { "-" } else { "+" }, rgba(NOTE_INK, 1.0));
        let pulse = overlay::pulse(self.time);
        let handle = match self.expanded {
            true => self.scrub.map(|k| x_at(self.marks[k])),
            false => self.scrub.map(|k| x_at((self.band(k) as f32 + 0.5) / BANDS as f32)),
        };
        if self.expanded {
            let nodes = self.sim.nodes.len();
            let lane = |e: Entity| match e {
                Entity::Node(i) => i,
                Entity::Particle(j) => nodes + j,
            };
            let top = r.min.y + s.em(2.4) + s.em(0.15);
            let lane_y = |l: usize| top + (l as f32 + 0.5) * s.em(0.62);
            let start = &self.trace.first().map(|t| &t.1);
            if let Some(start) = start {
                for (l, color) in
                    start.nodes.iter().map(|n| n.color).chain(start.particles.iter().map(|p| p.color)).enumerate()
                {
                    let at = Vec2::new(r.min.x + a.size * 0.6, lane_y(l));
                    shapes.circle(at, s.em(0.14), rgba(color, if l < nodes { 0.8 } else { 1.0 }));
                }
            }
            if let Some(x) = handle {
                let (from, to) = (Vec2::new(x, top), Vec2::new(x, r.max().y - s.em(0.15)));
                overlay::line(shapes, from, to, s.em(0.05), rgba(pulse, 0.5));
            }
            for (k, (op, after)) in self.trace.iter().enumerate() {
                let at = Vec2::new(x_at(self.marks[k]), lane_y(lane(op.entity)));
                let color = match op.entity {
                    Entity::Node(i) => after.nodes[i].color,
                    Entity::Particle(j) => after.particles[j].color,
                };
                let dot = match op.capability {
                    Capability::CheckLocalPhases => shapes.circle(at, s.em(0.07), rgba(MUTED, 0.8)),
                    Capability::Sleep => {
                        shapes.circle(at, s.em(0.1), rgba(MUTED, 0.0)).outline(s.em(0.03), rgba(MUTED, 0.9))
                    }
                    _ => shapes.circle(at, s.em(0.1), rgba(color, 1.0)),
                };
                if self.scrub == Some(k) {
                    dot.outline(s.em(0.06), rgba(pulse, 1.0));
                    shapes.circle(at, s.em(0.22), rgba(pulse, 0.0)).outline(s.em(0.05), rgba(pulse, 0.9));
                }
            }
        }
        match handle {
            Some(x) => {
                shapes.circle(Vec2::new(x, y), s.em(0.3), rgba(pulse, 1.0));
            }
            None => {
                let at = Vec2::new(track.min.x, y);
                shapes.circle(at, s.em(0.3), rgba(PANEL, 1.0)).outline(s.em(0.06), rgba(MUTED, 0.9));
            }
        }
    }

    /// The menu as a tree at text size `size`: each entity on the left, its properties flowing
    /// beside it. None if it overflows the bucket.
    fn menu_layout(&self, shapes: &Shapes, m: Rect, size: f32, strict: bool) -> Option<Vec<(Rect, Item)>> {
        let pad = size * 0.7;
        let gap = size * 0.4;
        let h = size * 1.6;
        let width = |item: Item| shapes.text_width(size, entry(item).short) + size * 1.1;
        let column = ENTITIES.iter().map(|e| width(*e)).fold(0.0, f32::max);
        let (left, right) = (m.min.x + pad, m.max().x - pad);
        let indent = left + column + gap * 2.0;
        let mut chips = Vec::new();
        let mut y = m.min.y + pad + h * 0.5;
        for &entity in &ENTITIES {
            chips.push((Rect::new(Vec2::new(left, y - h * 0.5), Vec2::new(width(entity), h)), entity));
            let mut x = indent;
            for item in children(entity).into_iter().filter(|i| entry(*i).depth > 0 && !is_movement_control(*i)) {
                let w = width(item);
                if x > indent && x + w > right {
                    x = indent;
                    y += h + gap * 0.6;
                }
                if strict && indent + w > right {
                    return None;
                }
                chips.push((Rect::new(Vec2::new(x, y - h * 0.5), Vec2::new(w, h)), item));
                x += w + gap;
            }
            if strict && y + h * 0.5 > m.max().y - pad * 0.4 {
                return None;
            }
            y += h + gap * 1.4;
        }
        Some(chips)
    }

    /// The strip's one text size: the largest that fits the menu's tree in its bucket.
    fn strip_size(&self, shapes: &Shapes, a: &Areas) -> f32 {
        let mut size = a.size;
        while size > a.size * 0.25 && self.menu_layout(shapes, a.menu, size, true).is_none() {
            size *= 0.94;
        }
        size
    }

    fn draw_menu(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let m = a.menu;
        shapes.rounded_rect(m.center(), m.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let entity = self.entity();
        // Strictly fitted if it can be; else at the smallest size, overflowing rather than empty.
        let chips = self
            .menu_layout(shapes, m, size, true)
            .or_else(|| self.menu_layout(shapes, m, size, false))
            .unwrap_or_default();
        // The tree's branches: a rule from each entity to its properties.
        for (r, item) in &chips {
            if ENTITIES.contains(item) {
                continue;
            }
            let parent = chips.iter().find(|(_, e)| *e == entity_of(*item)).map(|c| c.0);
            if let Some(pr) = parent
                && (r.center().y - pr.center().y).abs() < 1.0
                && chips
                    .iter()
                    .filter(|c| entity_of(c.1) == entity_of(*item) && !ENTITIES.contains(&c.1))
                    .map(|c| c.0.min.x)
                    .fold(f32::MAX, f32::min)
                    == r.min.x
            {
                let from = Vec2::new(pr.max().x, pr.center().y);
                overlay::line(shapes, from, Vec2::new(r.min.x, r.center().y), s.em(0.04), rgba(MUTED, 0.6));
            }
        }
        let mut hits = self.hits.borrow_mut();
        for (r, item) in chips {
            let is_entity = ENTITIES.contains(&item);
            let in_focus = entity_of(item) == entity;
            let fill = if is_entity && in_focus { SURFACE } else { PANEL };
            let chip = shapes.rounded_rect(r.center(), r.size, size * 0.4, rgba(fill, 1.0));
            match () {
                _ if item == self.selected => chip.outline(size * 0.12, rgba(overlay::pulse(self.time), 1.0)),
                _ if is_entity && in_focus => chip.outline(size * 0.08, rgba(NOTE_INK, 0.85)),
                _ => chip.outline(size * 0.05, rgba(MUTED, 0.5)),
            };
            let ink = if in_focus || item == self.selected { INK } else { MUTED };
            shapes.text(r.center(), size, entry(item).short, rgba(ink, 1.0));
            hits.push((r, item));
        }
    }

    /// The panel: everything that changes, with its context, scrolled by dragging. Rows outside
    /// the panel aren't drawn.
    fn draw_panel(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let p = a.panel;
        shapes.rounded_rect(p.center(), p.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let pad = size * 0.8;
        let mut f = Flow {
            left: p.min.x + pad,
            right: p.max().x - pad,
            top: p.min.y + pad * 0.4,
            bottom: p.max().y - pad * 0.4,
            y: p.min.y + pad + size * 0.5 - self.scroll,
            size,
        };
        let start = f.y;
        let sel = entry(self.selected);
        let sim = self.world();
        let (subject, at) = match self.instance {
            Instance::Node(i) => (format!("node {}", sim.nodes[i].id.name()), sim.nodes[i].position),
            Instance::Particle(j) => (format!("particle {}", sim.particles[j].id.name()), sim.particles[j].position),
        };
        let movement = self.entity() == Item::Movement;
        let packet_view = self.entity() == Item::Packet;
        let (subject, at) = match (packet_view, self.followed()) {
            (true, Some(p)) => (format!("the packet at {:.2}, {:.2}", p.position.x, p.position.y), p.position),
            _ => (subject, at),
        };
        let title = match () {
            _ if movement => format!("Movement, following {subject}"),
            _ if packet_view => format!("Packet, following {subject}"),
            _ if sel.depth == 0 => format!("{}: {subject}", sel.name),
            _ => format!("{subject}  >  {}", sel.name),
        };
        f.text(shapes, &title, size, INK);
        if let (Some(k), Some(op)) = (self.scrub, self.op()) {
            let line = format!("operation {} of {}, at phase {}", k + 1, self.trace.len(), op.phase);
            f.text(shapes, &line, size * 0.85, overlay::pulse(self.time));
        } else if let Some(k) = self.scrub {
            let line = format!("end of phase {}", self.base() + self.band(k));
            f.text(shapes, &line, size * 0.85, overlay::pulse(self.time));
        }
        f.y += size * 0.2;
        for line in wrap(shapes, sel.note, size * 0.85, f.right - f.left) {
            f.text(shapes, &line, size * 0.85, NOTE_INK);
        }
        f.y += size * 0.5;
        if movement {
            self.movement_controls(shapes, &mut f);
        }
        if packet_view {
            self.packet_controls(shapes, &mut f);
        }
        let mut rows = if packet_view { self.packet_rows() } else { self.rows() };
        if let Some(k) = rows.iter().position(|r| r.0 == self.selected && !r.2.is_empty()) {
            let row = rows.remove(k);
            rows.insert(0, row);
        }
        for (item, label, items) in &rows {
            let lit = match *label {
                "reads" => Some(READS),
                "writes" => Some(WRITES),
                _ if *item == self.selected => Some(overlay::pulse(self.time)),
                _ => self.lit(*item),
            };
            f.tags(shapes, label, items, lit);
        }
        self.content.set(f.y - start + pad * 1.5);
        // A scroll bar, when the content overflows.
        let content = self.content.get();
        if content > p.size.y {
            let track = p.size.y - pad;
            let bar = track * p.size.y / content;
            let y = p.min.y + pad * 0.5 + (track - bar) * self.scroll / (content - p.size.y);
            let x = p.max().x - pad * 0.35;
            overlay::line(shapes, Vec2::new(x, y), Vec2::new(x, y + bar), size * 0.2, rgba(MUTED, 0.6));
        }
        // One line from the panel to its instance.
        let subject = to_screen(a, at);
        let edge = p.min.y - s.em(0.25);
        let color = rgba(overlay::pulse(self.time), 0.5);
        overlay::pointer(shapes, subject, Vec2::new(p.min.x, edge), Vec2::new(p.max().x, edge), s.em(0.05), color);
    }

    /// Movement's steps, as chips in the panel: tap a step to see what it reads and writes; run the
    /// next (marked >), or reset.
    fn movement_controls(&self, shapes: &mut Shapes, f: &mut Flow) {
        let size = f.size;
        let mut items: Vec<Item> = Step::ALL.iter().map(|s| Item::Step(*s)).collect();
        items.extend([Item::RunStep, Item::Reset]);
        let h = size * 1.6;
        let mut x = f.left;
        let mut hits = self.hits.borrow_mut();
        for item in items {
            let label = match item {
                Item::Step(step) if step == self.next => format!("> {}", entry(item).name),
                _ => entry(item).name.to_string(),
            };
            let w = shapes.text_width(size, &label) + size * 1.1;
            if x > f.left && x + w > f.right {
                x = f.left;
                f.y += h + size * 0.3;
            }
            let r = Rect::new(Vec2::new(x, f.y - h * 0.5), Vec2::new(w, h));
            if f.shows(f.y, h) {
                let action = matches!(item, Item::RunStep | Item::Reset);
                let chip = shapes.rounded_rect(
                    r.center(),
                    r.size,
                    size * 0.4,
                    rgba(if action { SURFACE } else { PANEL }, 1.0),
                );
                match () {
                    _ if item == self.selected => chip.outline(size * 0.12, rgba(overlay::pulse(self.time), 1.0)),
                    _ if action => chip.outline(size * 0.08, rgba(NOTE_INK, 0.85)),
                    _ => chip.outline(size * 0.05, rgba(MUTED, 0.6)),
                };
                shapes.text(r.center(), size, &label, rgba(if action { NOTE_INK } else { INK }, 1.0));
                hits.push((r, item));
            }
            x += w + size * 0.4;
        }
        f.y += h + size * 0.4;
        if let Item::Step(_) = self.selected {
            let note = entry(self.selected).note;
            for line in wrap(shapes, note, size * 0.85, f.right - f.left) {
                f.text(shapes, &line, size * 0.85, NOTE_INK);
            }
            f.y += size * 0.4;
        }
    }

    /// The panel's visual tags: what the lensed step reads and writes, the instance's own data,
    /// and its context.
    fn rows(&self) -> Vec<(Item, &'static str, Vec<String>)> {
        let sim = self.world();
        let pt = |p: Pos| format!("{:.2}, {:.2}", p.x, p.y);
        let mut rows = Vec::new();
        if let Item::Cap(c) = self.selected {
            let (nodes, particles) = users(c);
            let by = [("nodes", nodes), ("particles", particles)].into_iter().filter(|u| u.1).map(|u| u.0.to_string());
            rows.push((Item::Capabilities, "run by", by.collect()));
        }
        if let Some((reads, writes)) = self.lens() {
            let names = |items: &[Item]| items.iter().map(|i| full_name(*i)).collect();
            rows.push((Item::Movement, "reads", names(reads)));
            rows.push((Item::Movement, "writes", names(writes)));
        }
        if self.entity() == Item::View {
            for (i, (color, winner)) in self.view_colors().into_iter().enumerate() {
                let from = winner.map_or("no local particles".to_string(), |j| sim.particles[j].id.name());
                let row = vec![sim.nodes[i].id.name(), from, format!("#{color:06x}")];
                rows.push((Item::ViewAccumulate, "node", row));
            }
            return rows;
        }
        match self.instance {
            Instance::Node(i) => {
                let n = &sim.nodes[i];
                if self.entity() == Item::Field || self.selected == Item::Cap(Capability::MutateFields) {
                    let list = n.fields.iter().map(|f| format!("{} reach {:.2}", f.id.name(), f.reach));
                    rows.push((Item::Field, "fields", list.collect()));
                    let list = n.fields.iter().map(|f| format!("{} push {}", f.id.name(), pt(f.effect.push)));
                    rows.push((Item::FieldEffect, "effects", list.collect()));
                    let total = n
                        .fields
                        .iter()
                        .fold(Pos::new(0.0, 0.0), |t, f| Pos::new(t.x + f.effect.push.x, t.y + f.effect.push.y));
                    rows.push((Item::FieldEffect, "effects added", vec![format!("push {}", pt(total))]));
                    return self.relevant(rows);
                }
                rows.push((Item::NodePosition, "position", vec![pt(n.position)]));
                rows.push((Item::NodeColor, "color", vec![format!("#{:06x}", n.color)]));
                rows.push((Item::NodePhase, "phase", vec![n.phase.to_string()]));
                rows.push((Item::NodeFields, "fields", n.fields.iter().map(|f| f.id.name()).collect()));
                rows.push((Item::NodeParticles, "particles", n.particles.iter().map(|p| p.name()).collect()));
                let list = n.intentions.iter().map(|i| format!("{}@{}: {}", i.particle.name(), i.phase, pt(i.target)));
                rows.push((Item::NodeIntentions, "intentions", list.collect()));
                let list = n.feedback.iter().map(|f| format!("{}@{}: {}", f.particle.name(), f.phase, ahead(f)));
                rows.push((Item::NodeFeedback, "feedback", list.collect()));
                let neighbors = sim.neighbors(i).into_iter().map(|k| {
                    let m = &sim.nodes[k];
                    format!("{} phase {}", m.id.name(), m.phase)
                });
                rows.push((Item::NodePhase, "neighbors", neighbors.collect()));
            }
            Instance::Particle(j) => {
                let p = &sim.particles[j];
                let uuid = p.id.uuid();
                rows.push((Item::ParticleId, "ID", vec![p.id.name(), format!("{}..", &uuid[..13])]));
                rows.push((Item::ParticlePosition, "position", vec![pt(p.position)]));
                rows.push((Item::ParticleColor, "color", vec![format!("#{:06x}", p.color)]));
                rows.push((Item::ParticlePhase, "phase", vec![p.phase.to_string()]));
                rows.push((Item::ParticleNodes, "vicinity", p.nodes.iter().map(|n| n.name()).collect()));
                let list = p.feedback.iter().map(|f| format!("{}@{}: {}", f.node.name(), f.phase, ahead(f)));
                rows.push((Item::ParticleFeedback, "feedback", list.collect()));
                rows.push((Item::ParticleIntention, "intention", vec![pt(p.intention)]));
                rows.push((Item::ParticleAge, "age", vec![p.age.to_string()]));
                // Context: what each local node holds for this particle.
                for n in p.nodes.iter().filter_map(|id| sim.node_index(*id)) {
                    let node = &sim.nodes[n];
                    let mut items = vec![format!("phase {}", node.phase)];
                    items.extend(
                        node.intentions
                            .iter()
                            .filter(|i| i.particle == p.id)
                            .map(|i| format!("intention @{}: {}", i.phase, pt(i.target))),
                    );
                    items.extend(
                        node.feedback
                            .iter()
                            .filter(|f| f.particle == p.id)
                            .map(|f| format!("feedback @{}: {}", f.phase, ahead(f))),
                    );
                    let label = if self.slept(node.id) { "local node (zz)" } else { "local node" };
                    rows.push((Item::NodeFeedback, label, std::iter::once(node.id.name()).chain(items).collect()));
                }
            }
        }
        self.relevant(rows)
    }

    /// For a capability, only the rows it reads or writes (and what it runs on).
    fn relevant(&self, rows: Vec<(Item, &'static str, Vec<String>)>) -> Vec<(Item, &'static str, Vec<String>)> {
        let Item::Cap(c) = self.selected else {
            return rows;
        };
        let (reads, writes) = cap_reads_writes(c);
        let touched = |item: Item| reads.contains(&item) || writes.contains(&item);
        rows.into_iter()
            .filter(|(item, label, _)| match *item {
                Item::Capabilities | Item::Movement => true,
                Item::Field => touched(Item::NodeFields),
                // A local node's row holds its phase, its intentions and its feedback.
                _ if label.starts_with("local node") => touched(Item::NodePhase) || touched(Item::NodeFeedback),
                _ => touched(*item),
            })
            .collect()
    }
}

/// Movement's steps and actions, which live in the panel rather than the menu.
fn is_movement_control(item: Item) -> bool {
    matches!(item, Item::Step(_) | Item::RunStep | Item::Reset | Item::PacketPass)
}

/// The panel's content, laid out top to bottom; anything outside `top..bottom` isn't drawn.
struct Flow {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// The middle of the next line.
    y: f32,
    size: f32,
}

impl Flow {
    fn shows(&self, y: f32, h: f32) -> bool {
        y - h * 0.5 >= self.top && y + h * 0.5 <= self.bottom
    }

    fn text(&mut self, shapes: &mut Shapes, text: &str, size: f32, ink: u32) {
        if self.shows(self.y, size) {
            let w = shapes.text_width(size, text);
            shapes.text(Vec2::new(self.left + w * 0.5, self.y), size, text, rgba(ink, 1.0));
        }
        self.y += size * 1.3;
    }

    /// A label and its chips, wrapping before `right`.
    fn tags(&mut self, shapes: &mut Shapes, label: &str, items: &[String], lit: Option<u32>) {
        let size = self.size;
        let h = size * 1.7;
        let label_w = shapes.text_width(size * 0.8, label);
        if self.shows(self.y, size) {
            shapes.text(Vec2::new(self.left + label_w * 0.5, self.y), size * 0.8, label, rgba(MUTED, 1.0));
        }
        let start = self.left + label_w + size * 0.5;
        let mut x = start;
        let empty = ["none".to_string()];
        let shown = if items.is_empty() { &empty[..] } else { items };
        for item in shown {
            let w = shapes.text_width(size, item) + size * 0.9;
            if x > start && x + w > self.right {
                x = start;
                self.y += h;
            }
            if self.shows(self.y, size * 1.45) {
                let ink = if items.is_empty() { MUTED } else { INK };
                overlay::chip(shapes, Vec2::new(x, self.y), item, size, ink, lit);
            }
            x += w + size * 0.3;
        }
        self.y += h;
    }
}

/// A feedback's content in words: clear, or where each barrier is.
fn ahead(f: &v3::Feedback) -> String {
    let mut parts: Vec<String> =
        f.contacts.iter().map(|c| format!("barrier at {:.2}, {:.2}", c.point.x, c.point.y)).collect();
    if parts.is_empty() {
        parts.push("clear".into());
    }
    if f.push.length() > 1e-6 {
        parts.push(format!("push {:.2}, {:.2}", f.push.x, f.push.y));
    }
    parts.join("; ")
}

/// An item's name with its entity, e.g. "particle phase".
fn full_name(item: Item) -> String {
    format!("{} {}", entry(entity_of(item)).name.to_lowercase(), entry(item).short)
}

/// The mark of an entity that slept through the last step.
fn zz(shapes: &mut Shapes, at: Vec2, size: f32) {
    shapes.text(at, size, "zz", rgba(NOTE_INK, 0.9));
}

fn to_screen(a: &Areas, p: Pos) -> Vec2 {
    a.origin + Vec2::new(p.x, p.y) * a.scale
}

/// `text` broken into lines no wider than `width`.
fn wrap(shapes: &Shapes, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().expect("a line");
        let candidate = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if shapes.text_width(size, &candidate) > width && !last.is_empty() {
            lines.push(word.to_string());
        } else {
            *last = candidate;
        }
    }
    lines
}
