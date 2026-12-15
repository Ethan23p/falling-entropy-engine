//! The zoo (a mode of the doc's View, opened with `?demo`): the pieces the implementation consists
//! of, drawn straight from `v3`'s own data, so what the zoo shows is what the implementation holds.
//! The entities and capabilities carry the design doc's names; particles are packets
//! (`v3::packet`), held as copies by the nodes of their vicinity, with no ID.
//!
//! One focal point at a time, like a website. The viewport fills the top; the bottom fifth is a
//! strip holding the menu and the panel side by side, with one text size.
//! - The menu is a tree: every entity with its properties, filling its bucket. It selects one item
//!   at a time. Selecting an entity emphasizes it, in full, on every instance; selecting a property
//!   emphasizes it the same way and also its data in the panel.
//! - The panel scrolls (drag it). It holds everything that changes and its context: what's
//!   selected, the zoo's note, Movement's steps, and the visual tags of one instance (tap a node or
//!   particle to pick it), pointing at it with one line.
//! - The phase scrubber steps through a trace of the capabilities over three passes.
//! - Movement runs the packet pass a step at a time, following one particle, lighting what each
//!   step reads (green) and writes (orange).
//!
//! Particles have no identity, so the zoo follows each one as an observer would: by where its
//! step takes it. The sim itself never tracks them.

use std::cell::{Cell, RefCell};

use engine::glam::Vec2;
use engine::{Input, Pointer, Screen, Shapes, rgba};
use v3::colour::{EMPTY, PALETTE, mixed};
use v3::packet::{self, Packet, Stepped, World};
use v3::{Arrangement, Barrier, Capability, Entity, Moment, Op, Physics, Pos};

use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE};
use crate::view::Rect;

/// Movement's steps: the packet pass, a turn at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Nodes: resolve intentions into feedback, mutate fields, advance phase.
    ResolveIntentions,
    /// Particles: resolve feedback into a new position, then find (and publish) a new intention.
    ResolveFeedback,
    /// Nodes: find the particles now claiming them.
    FindParticles,
}

impl Stage {
    const ALL: [Stage; 3] = [Stage::ResolveIntentions, Stage::ResolveFeedback, Stage::FindParticles];

    fn next(self) -> Stage {
        match self {
            Stage::ResolveIntentions => Stage::ResolveFeedback,
            Stage::ResolveFeedback => Stage::FindParticles,
            Stage::FindParticles => Stage::ResolveIntentions,
        }
    }
}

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
    Step(Stage),
    RunStep,
    Reset,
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

const TREE: &[Entry] = &[
    e(
        Item::Node,
        0,
        "Node",
        "Node",
        "Four nodes in offset rows, labelled by their place in the lattice (row, column). Tap one to see its tags.",
    ),
    e(Item::NodePosition, 1, "position", "position", "Each node's x, y, written below it."),
    e(
        Item::NodeColor,
        1,
        "color",
        "color",
        "The disc around each node: the colour render took from a particle it holds (dark while it holds none).",
    ),
    e(Item::NodePhase, 1, "phase", "phase", "The badge on each node."),
    e(
        Item::NodeFields,
        1,
        "fields",
        "fields",
        "The regions around the node in the panel, ringed, and its mix: how many particles of each colour it holds.",
    ),
    e(
        Item::NodeParticles,
        1,
        "particles in vicinity",
        "particles",
        "Particles have no IDs: the node holds a copy of each particle whose vicinity it is in. Lines from the node in the panel to each copy.",
    ),
    e(
        Item::NodeIntentions,
        1,
        "incoming intention of local particles",
        "intentions",
        "Arrows from each particle the node holds to its intended position, as the node's copy holds it.",
    ),
    e(
        Item::NodeFeedback,
        1,
        "feedback for local particles",
        "feedback",
        "Found by the particle's position and phase. At each barrier the node reports: a stroke along the barrier, a tick toward open space, and a thin line on to the node.",
    ),
    e(Item::Field, 0, "field", "field", "Soft regions around each node, one per field, fading to their reach."),
    e(Item::FieldEffect, 1, "effect", "effect", "Dots drifting through each region along its effect."),
    e(
        Item::Particle,
        0,
        "Particle",
        "Particle",
        "Five particles inside the outer bounds, each a packet of values with no ID, labelled here by where it is. A thin line shows where it will travel once its local nodes are ready. Tap one to see its tags.",
    ),
    e(Item::ParticlePosition, 1, "position", "position", "Each particle's x, y, written below it."),
    e(Item::ParticleColor, 1, "color", "color", "The particle's dot."),
    e(Item::ParticlePhase, 1, "phase", "phase", "The badge on each particle."),
    e(
        Item::ParticleNodes,
        1,
        "nodes within vicinity",
        "vicinity",
        "Lines from each particle to the 3 nodes nearest its intention, in its colour: they hold its copies.",
    ),
    e(
        Item::ParticleFeedback,
        1,
        "feedback from local nodes",
        "feedback",
        "The barriers its nodes report for its position, marked the same way, each joined to its node.",
    ),
    e(Item::ParticleIntention, 1, "intention", "intention", "The arrow from each particle."),
    e(Item::ParticleAge, 1, "age", "age", "Written below each particle."),
    e(
        Item::Capabilities,
        0,
        "Capabilities",
        "Capabilities",
        "Each capability is a function an entity runs; a pass is these, in turn. Pick one to see what it reads (green) and writes (orange), or scrub the passes to watch them run.",
    ),
    e(
        Item::Cap(Capability::CheckLocalPhases),
        1,
        "check local phases",
        "check phases",
        "Run by nodes and particles. A node waits for any neighbour behind it; a particle waits for feedback from each node of its vicinity.",
    ),
    e(Item::Cap(Capability::Sleep), 1, "sleep", "sleep", "Run by nodes and particles: zz marks the sleeper."),
    e(
        Item::Cap(Capability::ResolveParticles),
        1,
        "resolve local particles' state & publish feedback",
        "resolve particles",
        "Run by nodes. Lit: the copies it reads, and the feedback it publishes beside them.",
    ),
    e(
        Item::Cap(Capability::MutateFields),
        1,
        "mutate fields",
        "mutate fields",
        "Run by nodes: its mix of colours, and the colour render takes from it.",
    ),
    e(Item::Cap(Capability::AdvancePhase), 1, "advance phase", "advance phase", "Run by nodes. Lit: its badge."),
    e(
        Item::Cap(Capability::MutateStateAndMove),
        1,
        "mutate state & move",
        "move",
        "Run by particles: every copy alike. Lit: the feedback it gathers and where it lands.",
    ),
    e(
        Item::Cap(Capability::PublishIntention),
        1,
        "publish new intention",
        "publish intention",
        "Run by particles. The 3 nodes nearest the intention are its new vicinity: a particle doesn't find its nodes, its claim is enough.",
    ),
    e(
        Item::Cap(Capability::AdvanceLocalPhase),
        1,
        "advance local phase",
        "advance local",
        "Run by particles. Lit: its badge.",
    ),
    e(
        Item::Cap(Capability::FindLocalParticles),
        1,
        "find local particles",
        "find particles",
        "Run by nodes, after the particles: each node reads its own and its neighbours' copies and keeps those claiming it. Up to 32; past that a particle is destroyed.",
    ),
    e(
        Item::View,
        0,
        "View",
        "View",
        "Each node as a disc in the colour render gives it. Scrub the passes to watch the picture change.",
    ),
    e(
        Item::ViewAccumulate,
        1,
        "accumulate colors",
        "accumulate",
        "Lines from each node to the particles it holds of the colour it took (picked at random among them).",
    ),
    e(Item::ViewDisplay, 1, "display in renderer", "display", "The discs alone, as the screen would show them."),
    e(
        Item::Movement,
        0,
        "Movement",
        "Movement",
        "The packet pass, one step at a time, following one particle. Tap another particle to follow it. Green: read; orange: written; zz: slept.",
    ),
    e(
        Item::Step(Stage::ResolveIntentions),
        1,
        "1 resolve intentions",
        "1 resolve intentions",
        "Nodes: feedback for each particle they hold, then their mix and colour, then advance.",
    ),
    e(
        Item::Step(Stage::ResolveFeedback),
        1,
        "2 resolve feedback & find intention",
        "2 resolve feedback",
        "Particles: every copy moves by its nodes' feedback, then publishes its new intention, then advances.",
    ),
    e(
        Item::Step(Stage::FindParticles),
        1,
        "3 find local particles",
        "3 find particles",
        "Nodes: keep the copies now claiming them; the particle has handed itself over.",
    ),
    e(Item::RunStep, 1, "run next step", "run >", "Runs the step marked >."),
    e(Item::Reset, 1, "reset", "reset", "Back to the starting scene."),
];

const ENTITIES: [Item; 6] = [Item::Node, Item::Field, Item::Particle, Item::Capabilities, Item::View, Item::Movement];
const FIELD_COLORS: [u32; 4] = [0x4fc3b5, 0xa77bf3, 0xf2a65a, 0x6aa9ff];
const READS: u32 = 0x7ee0a0;
const WRITES: u32 = 0xff8a2a;

/// The instance whose tags the panel holds: a node by its place, a particle by the zoo's count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Instance {
    Node(usize),
    Particle(usize),
}

pub struct Zoo3 {
    /// The live world, and where the zoo finds each particle it follows.
    world: World,
    particles: Vec<Option<Packet>>,
    /// Between Movement's second and third steps: the copies the nodes find from.
    stepped: Option<Stepped>,
    selected: Item,
    instance: Instance,
    time: f32,
    /// The step Movement runs next.
    next: Stage,
    /// Entities that slept through the last step.
    slept: Vec<Instance>,
    /// The tappable chips (menu and panel) as last drawn.
    hits: RefCell<Vec<(Rect, Item)>>,
    /// How far the panel is scrolled, in pixels.
    scroll: f32,
    /// The panel content's height as last drawn.
    content: Cell<f32>,
    /// Where the drag scrolling the panel last was.
    dragging: Option<f32>,
    /// Every operation over three passes of the starting scene, with the state after it.
    trace: Vec<(Op, Moment)>,
    /// Each operation's place along the scrubber, 0..1.
    marks: Vec<f32>,
    /// The operation the scrubber is on; None shows the live world.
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
        let world = scene();
        let particles = world.packets().into_iter().map(Some).collect();
        let trace = v3::trace(&world, BANDS);
        let marks = marks(&trace);
        Zoo3 {
            world,
            particles,
            stepped: None,
            selected: Item::Node,
            instance: Instance::Node(1),
            time: 0.0,
            next: Stage::ResolveIntentions,
            slept: Vec::new(),
            hits: RefCell::new(Vec::new()),
            scroll: 0.0,
            content: Cell::new(0.0),
            dragging: None,
            trace,
            marks,
            scrub: None,
            expanded: false,
            scrubbing: false,
        }
    }
}

/// Four nodes, several fields each, one node a phase behind, and five particles at the phase
/// their nodes give feedback at.
fn scene() -> World {
    let physics = Physics {
        arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 },
        // Every stretch of the bounds lies within a node's read (one spacing), corners included.
        barriers: vec![Barrier::bounds(Pos::new(-0.4, -0.4), Pos::new(1.9, 1.26), 1.0)],
        ..Physics::default()
    };
    let mut w = World::new(physics);
    let fields: [&[(f32, f32, f32)]; 4] = [
        &[(0.025, 0.01, 0.9), (0.0, -0.02, 0.55)],
        &[(-0.015, 0.02, 0.95), (0.022, 0.0, 0.7), (0.0, -0.012, 0.45)],
        &[(0.018, -0.018, 0.8)],
        &[(-0.025, 0.0, 0.9), (0.008, 0.022, 0.55)],
    ];
    for (node, list) in fields.iter().enumerate() {
        w.nodes[node].fields =
            list.iter().map(|&(x, y, reach)| packet::Field { push: Pos::new(x, y), reach }).collect();
    }
    for (i, phase) in [1, 0, 1, 1].into_iter().enumerate() {
        w.nodes[i].phase = phase;
    }
    // Random headings at a quarter of a node spacing per phase.
    let speed = w.physics.speed;
    for (k, &(x, y, color)) in [
        (0.2, 0.15, 0xe8a23a),
        (0.85, 0.3, 0x4fb3a9),
        (1.2, 0.7, 0xe8a23a),
        (0.55, 0.55, 0x8f7ad8),
        (1.4, 0.15, 0x4fb3a9),
    ]
    .iter()
    .enumerate()
    {
        let p = Packet::new(Pos::new(x, y), v3::heading(20_261_210, k as u32, speed), color);
        w.add(Packet { phase: 1, ..p });
    }
    w
}

fn entry(item: Item) -> &'static Entry {
    TREE.iter().find(|t| t.item == item).expect("item in tree")
}

/// The entity an item belongs to (an entity belongs to itself).
fn entity_of(item: Item) -> Item {
    let i = TREE.iter().position(|t| t.item == item).expect("item in tree");
    TREE[..=i].iter().rev().find(|t| t.depth == 0).expect("an entity").item
}

/// An entity's items below it, in order.
fn children(entity: Item) -> Vec<Item> {
    let i = TREE.iter().position(|t| t.item == entity).expect("entity in tree");
    TREE[i + 1..].iter().take_while(|t| t.depth > 0).map(|t| t.item).collect()
}

/// What a Movement step reads and writes, as items of the menu.
fn reads_writes(stage: Stage) -> (&'static [Item], &'static [Item]) {
    match stage {
        Stage::ResolveIntentions => (
            &[Item::NodePhase, Item::NodeParticles, Item::NodeIntentions, Item::NodeFields],
            &[Item::NodeFeedback, Item::NodeColor, Item::NodePhase],
        ),
        Stage::ResolveFeedback => (
            &[Item::NodeFeedback, Item::NodeFields, Item::ParticlePhase],
            &[
                Item::ParticlePosition,
                Item::ParticleIntention,
                Item::ParticleNodes,
                Item::ParticlePhase,
                Item::ParticleAge,
            ],
        ),
        Stage::FindParticles => (&[Item::ParticleNodes], &[Item::NodeParticles, Item::NodeIntentions]),
    }
}

/// What a capability reads and writes, as items of the menu.
fn cap_reads_writes(c: Capability) -> (&'static [Item], &'static [Item]) {
    match c {
        Capability::CheckLocalPhases => (&[Item::NodePhase, Item::ParticlePhase, Item::NodeFeedback], &[]),
        Capability::Sleep => (&[], &[]),
        Capability::ResolveParticles => {
            (&[Item::NodeParticles, Item::NodeIntentions, Item::NodeFields, Item::FieldEffect], &[Item::NodeFeedback])
        }
        Capability::MutateFields => (&[Item::NodeParticles, Item::ParticleColor], &[Item::NodeFields, Item::NodeColor]),
        Capability::AdvancePhase => (&[], &[Item::NodePhase]),
        Capability::MutateStateAndMove => (
            &[Item::NodeFeedback, Item::NodeFields, Item::ParticlePhase],
            &[Item::ParticlePosition, Item::ParticleColor, Item::ParticleAge],
        ),
        Capability::PublishIntention => (&[Item::ParticlePosition], &[Item::ParticleIntention, Item::ParticleNodes]),
        Capability::AdvanceLocalPhase => (&[], &[Item::ParticlePhase]),
        Capability::FindLocalParticles => (&[Item::ParticleNodes], &[Item::NodeParticles, Item::NodeIntentions]),
    }
}

/// The phase scrubber's bands: three passes.
const BANDS: u32 = 3;

/// Where each operation of a trace sits along the scrubber, 0..1: its pass's band, then its order
/// among that band's operations.
fn marks(trace: &[(Op, Moment)]) -> Vec<f32> {
    let band = |op: &Op| op.pass.min(BANDS - 1) as usize;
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

/// A node's label: its place in the lattice.
fn place(w: &World, i: usize) -> String {
    let c = w.columns as usize;
    format!("r{} c{}", i / c, i % c)
}

fn pt(p: Pos) -> String {
    format!("{:.2}, {:.2}", p.x, p.y)
}

/// A colour as a name from the palette's cycle, else as hex.
fn colour_name(c: u32) -> String {
    const NAMES: [&str; 5] = ["amber", "green", "teal", "violet", "rose"];
    if c == EMPTY {
        return "empty".into();
    }
    PALETTE.iter().position(|&p| p == c).map_or(format!("#{c:06x}"), |k| NAMES[k].to_string())
}

impl Zoo3 {
    /// The state shown: the scrubbed operation's, else the live world.
    fn world(&self) -> &World {
        match self.scrub {
            Some(k) => &self.trace[k].1.world,
            None => &self.world,
        }
    }

    /// The particles shown, as the zoo follows them.
    fn particles(&self) -> &[Option<Packet>] {
        match self.scrub {
            Some(k) => &self.trace[k].1.particles,
            None => &self.particles,
        }
    }

    fn particle(&self, j: usize) -> Option<Packet> {
        self.particles().get(j).copied().flatten()
    }

    /// The scrubbed operation (expanded only: collapsed, the scrubber steps whole passes).
    fn op(&self) -> Option<Op> {
        if !self.expanded {
            return None;
        }
        self.scrub.map(|k| self.trace[k].0)
    }

    /// The band (0..3) an operation falls in.
    fn band(&self, k: usize) -> u32 {
        self.trace[k].0.pass.min(BANDS - 1)
    }

    /// The end of band `b`: the operation after which every entity has run that pass.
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
            || (entity == Item::Field && self.selected == Item::Cap(Capability::ResolveParticles))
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

    /// Did this instance sleep: through Movement's last step, or in the scrubbed operation?
    fn slept(&self, who: Instance) -> bool {
        if let Some(op) = self.op() {
            let ran = match op.entity {
                Entity::Node(i) => Instance::Node(i),
                Entity::Particle(j) => Instance::Particle(j),
            };
            return op.capability == Capability::Sleep && ran == who;
        }
        self.entity() == Item::Movement && self.slept.contains(&who)
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
    }

    /// Runs Movement's next step on the live world, the very turn [`World::pass`] runs.
    fn run_step(&mut self) {
        let w = &mut self.world;
        self.slept = match self.next {
            Stage::ResolveIntentions => {
                let present: Vec<usize> = (0..w.nodes.len()).filter(|&i| w.nodes[i].present).collect();
                let ran = w.pass_nodes();
                present.into_iter().filter(|i| !ran.contains(i)).map(Instance::Node).collect()
            }
            Stage::ResolveFeedback => {
                // The zoo follows each particle by working out its step as its copies take it.
                let mut slept = Vec::new();
                for (j, slot) in self.particles.iter_mut().enumerate() {
                    if let Some(p) = *slot {
                        if w.packet_lost(&p) {
                            *slot = None;
                        } else if w.packet_ready(&p) {
                            *slot = Some(w.step(&p));
                        } else {
                            slept.push(Instance::Particle(j));
                        }
                    }
                }
                self.stepped = Some(w.pass_packets().0);
                slept
            }
            Stage::FindParticles => {
                if let Some(stepped) = self.stepped.take() {
                    w.pass_remember(&stepped);
                }
                Vec::new()
            }
        };
        self.next = self.next.next();
    }

    fn reset(&mut self) {
        self.world = scene();
        self.particles = self.world.packets().into_iter().map(Some).collect();
        self.stepped = None;
        self.next = Stage::ResolveIntentions;
        self.slept.clear();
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
        let lanes = (self.world.nodes.len() + self.particles.len()) as f32;
        let scrub_h = s.em(2.4) + if self.expanded { lanes * s.em(0.62) + s.em(0.3) } else { 0.0 };
        let scrub = Rect::new(Vec2::new(g, top - g - scrub_h), Vec2::new(menu_w, scrub_h));
        let view = Rect::new(Vec2::splat(g), Vec2::new(width, scrub.min.y - 2.0 * g));
        // Fit the bounds, or else the nodes padded by their fields' reach.
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for c in self.world.physics.barriers.iter().flat_map(|b| &b.polygon().corners) {
            lo = lo.min(Vec2::new(c.x, c.y) - Vec2::splat(0.08));
            hi = hi.max(Vec2::new(c.x, c.y) + Vec2::splat(0.08));
        }
        for n in self.world.nodes.iter().filter(|_| self.world.physics.barriers.is_empty()) {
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
                // Collapsing keeps the pass, at its end.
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
            // Movement runs the live world; everything else keeps the scrubbed state.
            if entity_of(item) == Item::Movement {
                self.scrub = None;
            }
            match item {
                Item::RunStep => self.run_step(),
                Item::Reset => self.reset(),
                _ => self.select(item),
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
                Instance::Node(_) if !matches!(self.entity(), Item::Node | Item::Field | Item::View) => {
                    self.selected = Item::Node
                }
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

    /// The scrubber's track: where its passes lie, left to right.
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
            // Collapsed: the nearest pass, at its end; the selection stays.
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

    /// The first particle the zoo still finds.
    fn first_particle(&self) -> Instance {
        Instance::Particle((0..self.particles().len()).find(|&j| self.particle(j).is_some()).unwrap_or(0))
    }

    fn select(&mut self, item: Item) {
        let (before, after) = (self.entity(), entity_of(item));
        if before != after || after != Item::Movement {
            self.scroll = 0.0;
        }
        self.selected = item;
        // Keep the panel's instance matched to the entity: Movement follows a particle.
        match (after, self.instance) {
            (Item::Particle | Item::Movement, Instance::Node(_)) => self.instance = self.first_particle(),
            (Item::Node | Item::Field | Item::View, Instance::Particle(_)) => self.instance = Instance::Node(1),
            _ => {}
        }
        // A capability's subject is an entity that runs it.
        if let Item::Cap(c) = item {
            match (c.users(), self.instance) {
                ((false, true), Instance::Node(_)) => self.instance = self.first_particle(),
                ((true, false), Instance::Particle(_)) => self.instance = Instance::Node(1),
                _ => {}
            }
        }
    }

    /// The particle or node under `p`: particles first, as they float over the nodes.
    fn instance_at(&self, a: &Areas, p: Vec2) -> Option<Instance> {
        let near = |at: Pos| to_screen(a, at).distance(p);
        let reach = (a.scale * 0.1).max(a.size * 1.6);
        let particle = (0..self.particles().len())
            .filter_map(|j| self.particle(j).map(|q| (j, near(q.position))))
            .filter(|&(_, d)| d < reach)
            .min_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((j, _)) = particle {
            return Some(Instance::Particle(j));
        }
        self.world().nodes.iter().position(|n| near(n.position) < a.scale * 0.35).map(Instance::Node)
    }

    /// Where the subject instance is, and what to call it.
    fn subject(&self) -> (String, Pos) {
        let w = self.world();
        match self.instance {
            Instance::Node(i) => (format!("node {}", place(w, i)), w.nodes[i].position),
            Instance::Particle(j) => match self.particle(j) {
                Some(p) => (format!("the particle at {}", pt(p.position)), p.position),
                None => ("a destroyed particle".into(), Pos::new(0.0, 0.0)),
            },
        }
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_fields(shapes, a, s);
        self.draw_view(shapes, a, s);
        self.draw_bounds(shapes, a, s);
        self.draw_lines(shapes, a, s);
        self.draw_nodes(shapes, a, s);
        self.draw_particles(shapes, a, s);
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
                    let push = Vec2::new(f.push.x, f.push.y);
                    let color = self.lit(Item::FieldEffect).unwrap_or(color);
                    overlay::drift(shapes, c, f.reach * a.scale, push, self.time + k as f32 * 0.37, color, s.em(0.11));
                }
            }
        }
    }

    /// Lines and arrows between entities: what a node holds, intentions and feedback.
    fn draw_lines(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let w = self.world();
        let thin = s.em(0.06);
        if let Instance::Node(i) = self.instance {
            let node = &w.nodes[i];
            let at = to_screen(a, node.position);
            if self.on(Item::NodeParticles) || self.on(Item::NodeIntentions) {
                let lit = self.lit(Item::NodeParticles).or(self.lit(Item::NodeIntentions));
                for p in &node.held {
                    overlay::line(shapes, to_screen(a, p.position), at, thin, rgba(lit.unwrap_or(p.color), 0.7));
                }
            }
            if self.on(Item::NodeIntentions) {
                let color = self.lit(Item::NodeIntentions).unwrap_or(INK);
                for p in &node.held {
                    let (from, to) = (to_screen(a, p.position), to_screen(a, p.intention));
                    overlay::arrow(shapes, from, to, s.em(0.08), rgba(color, 0.9));
                }
            }
        }
        // A node's feedback, at each particle it's for: the selected node's, or (while Movement
        // or a capability lights it) every node's for the followed particle.
        if self.on(Item::NodeFeedback) {
            let color = self.lit(Item::NodeFeedback).unwrap_or(INK);
            let followed = self.focus().and_then(|j| self.particle(j));
            for (i, n) in w.nodes.iter().enumerate() {
                if matches!(self.instance, Instance::Node(k) if k != i) {
                    continue;
                }
                for f in n.feedback.iter().filter(|f| followed.is_none_or(|p| f.at == p.position)) {
                    self.contacts(shapes, a, s, &f.contacts, n.position, color);
                }
            }
        }
        for j in 0..self.particles().len() {
            let Some(p) = self.particle(j) else { continue };
            if !self.follows(j) {
                continue;
            }
            let at = to_screen(a, p.position);
            if self.on(Item::ParticleNodes) || self.focus() == Some(j) {
                let color = self.lit(Item::ParticleNodes).unwrap_or(p.color);
                for k in w.locale(&p) {
                    overlay::line(shapes, at, to_screen(a, w.nodes[k].position), thin, rgba(color, 0.6));
                }
            }
            if self.on(Item::ParticleFeedback) {
                let color = self.lit(Item::ParticleFeedback).unwrap_or(INK);
                for k in w.locale(&p) {
                    let n = &w.nodes[k];
                    if let Some(f) = n.feedback.iter().find(|f| f.at == p.position && f.phase == p.phase) {
                        self.contacts(shapes, a, s, &f.contacts, n.position, color);
                    }
                }
            }
            // Where it will travel once its local nodes are ready, deflecting off what they report.
            if self.full(Item::Particle) && w.packet_ready(&p) {
                let color = self.lit(Item::ParticlePosition).unwrap_or(p.color);
                let end = to_screen(a, w.move_packet(&p).position);
                overlay::line(shapes, at, end, s.em(0.05), rgba(color, 0.5));
                shapes.circle(end, s.em(0.14), rgba(color, 0.0)).outline(s.em(0.04), rgba(color, 0.6));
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

    /// The view: each node as a disc in its render colour.
    fn draw_view(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if self.entity() != Item::View {
            return;
        }
        let w = self.world();
        for n in &w.nodes {
            let c = to_screen(a, n.position);
            shapes.circle(c, a.scale * 0.5, rgba(n.color, 0.9)).outline(s.em(0.04), rgba(BACKDROP, 1.0));
            if self.selected == Item::ViewAccumulate {
                let l = overlay::pulse(self.time);
                for p in n.held.iter().filter(|p| p.color == n.color) {
                    let at = to_screen(a, p.position);
                    overlay::line(shapes, c, at, s.em(0.06), rgba(l, 0.9));
                    shapes.circle(at, s.em(0.45), rgba(l, 0.0)).outline(s.em(0.08), rgba(l, 0.9));
                }
            }
        }
    }

    fn draw_nodes(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Node);
        let w = self.world();
        for (i, n) in w.nodes.iter().enumerate() {
            let c = to_screen(a, n.position);
            if !full {
                shapes.circle(c, s.em(0.16), rgba(INK, 0.45));
                continue;
            }
            let disc = if n.color == EMPTY { MUTED } else { n.color };
            let overlay = shapes.circle(c, s.em(0.7), rgba(disc, if n.color == EMPTY { 0.15 } else { 0.45 }));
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
            shapes.text(c + Vec2::new(0.0, s.em(1.2)), s.em(0.6), &place(w, i), rgba(MUTED, 1.0));
            let mut below = s.em(1.95);
            if self.on(Item::NodeParticles) {
                let ink = self.lit(Item::NodeParticles).unwrap_or(INK);
                let text = format!("{} held", n.held.len());
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &text, rgba(ink, 1.0));
                below += s.em(0.75);
            }
            if self.on(Item::NodePosition) {
                let ink = self.lit(Item::NodePosition).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &pt(n.position), rgba(ink, 1.0));
            }
            if self.slept(Instance::Node(i)) {
                zz(shapes, c + Vec2::new(-s.em(0.85), -s.em(0.8)), s.em(0.7));
            }
        }
    }

    fn draw_particles(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Particle);
        for j in 0..self.particles().len() {
            let Some(p) = self.particle(j) else { continue };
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
            let mut below = s.em(1.0);
            if self.on(Item::ParticlePosition) {
                let ink = self.lit(Item::ParticlePosition).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &pt(p.position), rgba(ink, 1.0));
                below += s.em(0.75);
            }
            if self.on(Item::ParticleAge) {
                let ink = self.lit(Item::ParticleAge).unwrap_or(INK);
                shapes.text(c + Vec2::new(0.0, below), s.em(0.6), &format!("age {}", p.age), rgba(ink, 1.0));
            }
            if self.slept(Instance::Particle(j)) {
                zz(shapes, c + Vec2::new(-s.em(0.6), -s.em(0.55)), s.em(0.6));
            }
        }
    }

    /// The phase scrubber: a track over three passes with a notch each; expanded, a lane per
    /// entity with a point per operation it runs. The handle sits on the scrubbed operation.
    fn draw_scrubber(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let r = a.scrub;
        shapes.rounded_rect(r.center(), r.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let track = self.scrub_track(a);
        let x_at = |t: f32| track.min.x + t * track.size.x;
        let y = r.min.y + s.em(0.9);
        let (left, right) = (Vec2::new(track.min.x, y), Vec2::new(track.max().x, y));
        overlay::line(shapes, left, right, s.em(0.08), rgba(MUTED, 0.7));
        for b in 0..=BANDS {
            let x = x_at(b as f32 / BANDS as f32);
            let h = s.em(0.25);
            overlay::line(shapes, Vec2::new(x, y - h), Vec2::new(x, y + h), s.em(0.04), rgba(MUTED, 0.6));
        }
        let current = self.scrub.map(|k| self.band(k));
        for b in 0..BANDS {
            let x = x_at((b as f32 + 0.5) / BANDS as f32);
            let h = s.em(0.4);
            let on = current == Some(b);
            let ink = if on { INK } else { NOTE_INK };
            overlay::line(shapes, Vec2::new(x, y - h), Vec2::new(x, y + h), s.em(0.1), rgba(ink, 0.9));
            let label = format!("pass {}", b + 1);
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
            let nodes = self.world.nodes.len();
            let lane = |e: Entity| match e {
                Entity::Node(i) => i,
                Entity::Particle(j) => nodes + j,
            };
            let top = r.min.y + s.em(2.4) + s.em(0.15);
            let lane_y = |l: usize| top + (l as f32 + 0.5) * s.em(0.62);
            if let Some((_, start)) = self.trace.first() {
                let nodes_ink = start.world.nodes.iter().map(|_| (INK, 0.5));
                let particles_ink = start.particles.iter().map(|p| (p.map_or(MUTED, |p| p.color), 1.0));
                for (l, (color, alpha)) in nodes_ink.chain(particles_ink).enumerate() {
                    let at = Vec2::new(r.min.x + a.size * 0.6, lane_y(l));
                    shapes.circle(at, s.em(0.14), rgba(color, alpha));
                }
            }
            if let Some(x) = handle {
                let (from, to) = (Vec2::new(x, top), Vec2::new(x, r.max().y - s.em(0.15)));
                overlay::line(shapes, from, to, s.em(0.05), rgba(pulse, 0.5));
            }
            for (k, (op, after)) in self.trace.iter().enumerate() {
                let at = Vec2::new(x_at(self.marks[k]), lane_y(lane(op.entity)));
                let color = match op.entity {
                    Entity::Node(_) => INK,
                    Entity::Particle(j) => after.particles[j].map_or(MUTED, |p| p.color),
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
            for item in children(entity).into_iter().filter(|i| !is_movement_control(*i)) {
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
        let (subject, at) = self.subject();
        let movement = self.entity() == Item::Movement;
        let title = match () {
            _ if movement => format!("Movement, following {subject}"),
            _ if sel.depth == 0 => format!("{}: {subject}", sel.name),
            _ => format!("{subject}  >  {}", sel.name),
        };
        f.text(shapes, &title, size, INK);
        if let (Some(k), Some(op)) = (self.scrub, self.op()) {
            let line =
                format!("operation {} of {}, pass {}, at phase {}", k + 1, self.trace.len(), op.pass + 1, op.phase);
            f.text(shapes, &line, size * 0.85, overlay::pulse(self.time));
        } else if let Some(k) = self.scrub {
            let line = format!("end of pass {}", self.band(k) + 1);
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
        let mut rows = self.rows();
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
        let mut items: Vec<Item> = Stage::ALL.iter().map(|s| Item::Step(*s)).collect();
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
        let w = self.world();
        let mut rows = Vec::new();
        if let Item::Cap(c) = self.selected {
            let (nodes, particles) = c.users();
            let by = [("nodes", nodes), ("particles", particles)].into_iter().filter(|u| u.1).map(|u| u.0.to_string());
            rows.push((Item::Capabilities, "run by", by.collect()));
        }
        if let Some((reads, writes)) = self.lens() {
            let names = |items: &[Item]| items.iter().map(|i| full_name(*i)).collect();
            rows.push((Item::Movement, "reads", names(reads)));
            rows.push((Item::Movement, "writes", names(writes)));
        }
        if self.entity() == Item::View {
            for (i, n) in w.nodes.iter().enumerate() {
                let from = match n.held.iter().filter(|p| p.color == n.color).count() {
                    0 => "no local particles".to_string(),
                    k => format!("{k} held of its colour"),
                };
                let row = vec![place(w, i), from, colour_name(n.color)];
                rows.push((Item::ViewAccumulate, "node", row));
            }
            return rows;
        }
        match self.instance {
            Instance::Node(i) => {
                let n = &w.nodes[i];
                if self.entity() == Item::Field {
                    let list = n.fields.iter().map(|f| format!("reach {:.2}", f.reach));
                    rows.push((Item::Field, "fields", list.collect()));
                    let list = n.fields.iter().map(|f| format!("push {}", pt(f.push)));
                    rows.push((Item::FieldEffect, "effects", list.collect()));
                    let total = n.fields.iter().fold(Pos::new(0.0, 0.0), |t, f| t + f.push);
                    rows.push((Item::FieldEffect, "effects added", vec![format!("push {}", pt(total))]));
                    return self.relevant(rows);
                }
                rows.push((Item::NodePosition, "position", vec![pt(n.position)]));
                rows.push((Item::NodeColor, "color", vec![colour_name(n.color)]));
                rows.push((Item::NodePhase, "phase", vec![n.phase.to_string()]));
                let fields = n.fields.iter().map(|f| format!("push {} reach {:.2}", pt(f.push), f.reach));
                rows.push((Item::NodeFields, "fields", fields.collect()));
                let mix = (0..PALETTE.len())
                    .filter(|&c| mixed(n.mix, c) > 0)
                    .map(|c| format!("{} {}", mixed(n.mix, c), colour_name(PALETTE[c])));
                rows.push((Item::NodeFields, "mix", mix.collect()));
                let held = n.held.iter().map(|p| format!("at {}", pt(p.position)));
                rows.push((Item::NodeParticles, "particles", held.collect()));
                rows.push((Item::NodeParticles, "holds", vec![format!("{} of {}", n.held.len(), packet::CAPACITY)]));
                let list = n.held.iter().map(|p| format!("@{}: {}", p.phase, pt(p.intention)));
                rows.push((Item::NodeIntentions, "intentions", list.collect()));
                let list = n.feedback.iter().map(|f| format!("{}@{}: {}", pt(f.at), f.phase, ahead(f)));
                rows.push((Item::NodeFeedback, "feedback", list.collect()));
                let neighbors =
                    w.neighbors(i).into_iter().map(|k| format!("{} phase {}", place(w, k), w.nodes[k].phase));
                rows.push((Item::NodePhase, "neighbors", neighbors.collect()));
            }
            Instance::Particle(j) => {
                let Some(p) = self.particle(j) else {
                    rows.push((Item::Particle, "destroyed", vec!["a node of its vicinity had no room".into()]));
                    return rows;
                };
                rows.push((Item::ParticlePosition, "position", vec![pt(p.position)]));
                rows.push((Item::ParticleColor, "color", vec![colour_name(p.color)]));
                rows.push((Item::ParticlePhase, "phase", vec![p.phase.to_string()]));
                let vicinity = w.locale(&p).into_iter().map(|k| place(w, k));
                rows.push((Item::ParticleNodes, "vicinity", vicinity.collect()));
                let feedback = w.locale(&p).into_iter().filter_map(|k| {
                    w.nodes[k]
                        .feedback
                        .iter()
                        .find(|f| f.at == p.position && f.phase == p.phase)
                        .map(|f| format!("{}@{}: {}", place(w, k), f.phase, ahead(f)))
                });
                rows.push((Item::ParticleFeedback, "feedback", feedback.collect()));
                rows.push((Item::ParticleIntention, "intention", vec![pt(p.intention)]));
                rows.push((Item::ParticleAge, "age", vec![p.age.to_string()]));
                let ready = if w.packet_ready(&p) { "ready" } else { "waiting on feedback" };
                rows.push((Item::ParticlePhase, "local phases", vec![ready.into()]));
                // Context: what each node of its vicinity holds for it.
                for k in w.locale(&p) {
                    let node = &w.nodes[k];
                    let mut items = vec![place(w, k), format!("phase {}", node.phase)];
                    let copy = node.held.contains(&p);
                    items.push(if copy { "holds its copy" } else { "no copy yet" }.into());
                    match node.feedback.iter().find(|f| f.at == p.position && f.phase == p.phase) {
                        Some(f) => items.push(format!("feedback @{}: {}", f.phase, ahead(f))),
                        None => items.push("no feedback yet".into()),
                    }
                    let label = if self.slept(Instance::Node(k)) { "local node (zz)" } else { "local node" };
                    rows.push((Item::NodeFeedback, label, items));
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
                Item::Capabilities | Item::Movement | Item::Particle => true,
                Item::Field => touched(Item::NodeFields),
                // A local node's row holds its phase, its copy and its feedback.
                _ if label.starts_with("local node") => touched(Item::NodePhase) || touched(Item::NodeFeedback),
                _ => touched(*item),
            })
            .collect()
    }
}

/// Movement's steps and actions, which live in the panel rather than the menu.
fn is_movement_control(item: Item) -> bool {
    matches!(item, Item::Step(_) | Item::RunStep | Item::Reset)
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
fn ahead(f: &packet::Feedback) -> String {
    let mut parts: Vec<String> = f.contacts.iter().map(|c| format!("barrier at {}", pt(c.point))).collect();
    if parts.is_empty() {
        parts.push("clear".into());
    }
    if f.push.length() > 1e-6 {
        parts.push(format!("push {}", pt(f.push)));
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
