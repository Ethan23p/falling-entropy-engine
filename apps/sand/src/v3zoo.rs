//! The v3 zoo (a mode of the doc's View, opened with `?demo`): the conceptual model's entities,
//! drawn straight from `v3`'s own data, so what the zoo shows is what the implementation holds.
//!
//! One focal point at a time, like a website. The viewport fills the top; the bottom fifth is a
//! strip holding the menu and the panel side by side, each a bucket with one text size.
//! - The menu selects one item at a time. Selecting an entity emphasizes it, in full, on every
//!   instance; selecting a property emphasizes it the same way and also its data in the panel.
//! - The panel holds the visual tags of one instance (tap a node or particle to pick it), and
//!   points at it with one line.
//! - Movement steps the loop, lighting what each step reads (green) and writes (orange).

use std::cell::RefCell;

use engine::glam::Vec2;
use engine::{Pointer, Screen, Shapes, rgba};
use v3::{Arrangement, Id, Physics, Pos, Sim, Step};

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
    Movement,
    Step(Step),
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

const TREE: [Entry; 25] = [
    e(
        Item::Node,
        0,
        "Node",
        "Node",
        "The environment: four nodes in offset rows, one node within the context of four. Tap one to see its tags.",
    ),
    e(
        Item::NodePosition,
        1,
        "position",
        "position",
        "Static, global, constant: in node spacings, adjacent nodes one apart.",
    ),
    e(Item::NodeColor, 1, "color", "color", "Set per node, for demonstration: an overlay on the node."),
    e(Item::NodePhase, 1, "phase", "phase", "A badge on each node. It advances when the node resolves intentions."),
    e(Item::NodeFields, 1, "fields", "fields", "The fields this node carries, by pronounceable ID."),
    e(
        Item::NodeParticles,
        1,
        "ID of particles in vicinity",
        "particles",
        "Observed at the start of the node's update: the particles whose published locale holds this node.",
    ),
    e(
        Item::NodeIntentions,
        1,
        "incoming intention of local particles",
        "intentions",
        "Indexed by ID and phase: each local particle's intended next position, as the node observed it.",
    ),
    e(
        Item::NodeFeedback,
        1,
        "feedback for local particles",
        "feedback",
        "Indexed by ID and phase: the position this node proposes to each local particle, drawn from the particle. Placeholder: physics is deferred, so it proposes the intended position unchanged.",
    ),
    e(
        Item::Field,
        0,
        "field",
        "field",
        "The arbiter of physics: a soft region from its node, full at the node, transparent at its reach. Placeholder: the reach is a number the zoo chose.",
    ),
    e(
        Item::FieldEffect,
        1,
        "effect",
        "effect",
        "Placeholder: an effect here is a push, drawn as dots drifting through the region. Effects add across fields; nothing reads them until physics arrives.",
    ),
    e(
        Item::Particle,
        0,
        "Particle",
        "Particle",
        "The things of the simulation: immaterial points, free-floating relative to the nodes. Tap one to see its tags.",
    ),
    e(Item::ParticleId, 1, "ID", "ID", "A UUID and its derived pronounceable ID."),
    e(
        Item::ParticlePosition,
        1,
        "position",
        "position",
        "Global here, for simplicity: where the particle reports itself.",
    ),
    e(Item::ParticleColor, 1, "color", "color", "Simple, for demonstration."),
    e(
        Item::ParticlePhase,
        1,
        "phase",
        "phase",
        "A badge on each particle. It advances when the particle finds its new intention.",
    ),
    e(
        Item::ParticleNodes,
        1,
        "nodes within vicinity",
        "vicinity",
        "Its locale: the 3 nodes closest to its intent, published with its intention.",
    ),
    e(
        Item::ParticleFeedback,
        1,
        "feedback from local nodes",
        "feedback",
        "Gathered from its local nodes at its own phase, then resolved into its new position. Each proposal is a ring, joined to its node. Placeholder: proposals combine as their mean.",
    ),
    e(
        Item::ParticleIntention,
        1,
        "intention",
        "intention",
        "Its intended next position: an arrow from the particle. Placeholder: until physics arrives, it keeps intending the same step.",
    ),
    e(Item::ParticleAge, 1, "age", "age", "Evolve state: phases lived, the natural process these particles track."),
    e(
        Item::Movement,
        0,
        "Movement",
        "Movement",
        "A step at a time: green is read, orange is written; zz slept (a neighbor behind its phase). Each entity reads what was published before the step and writes only itself.",
    ),
    e(
        Item::Step(Step::PublishIntention),
        1,
        "1 publish intention",
        "1 publish",
        "Particle: find & publish new nodes within vicinity, with its intention.",
    ),
    e(
        Item::Step(Step::ResolveIntentions),
        1,
        "2 resolve intentions",
        "2 resolve intentions",
        "Node: check local phases; then observe local particles, resolve their intentions into feedback, advance phase.",
    ),
    e(
        Item::Step(Step::ResolveFeedback),
        1,
        "3 resolve feedback",
        "3 resolve feedback",
        "Particle: check local phases; then aggregate feedback from local nodes, resolve it, change position, evolve state (age).",
    ),
    e(
        Item::Step(Step::FindIntention),
        1,
        "4 find intention",
        "4 find intention",
        "Particle: find its new intention from where it is now, then advance phase. Repeat.",
    ),
    e(Item::RunStep, 1, "run next step", "run >", "Runs the next step (marked >) for every entity it names."),
];

const RESET: Entry = e(
    Item::Reset,
    1,
    "reset",
    "reset",
    "Back to the start: every particle at phase 0, one node a phase behind its neighbors.",
);

const ENTITIES: [Item; 4] = [Item::Node, Item::Field, Item::Particle, Item::Movement];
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
    selected: Item,
    instance: Instance,
    time: f32,
    /// The step the loop runs next.
    next: Step,
    /// Entities that slept through the last step.
    slept: Vec<Id>,
    /// The menu's tappable chips as last drawn.
    hits: RefCell<Vec<(Rect, Item)>>,
}

/// Where everything sits this frame.
#[derive(Clone, Copy)]
pub struct Areas {
    pub view: Rect,
    pub menu: Rect,
    panel: Rect,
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
            selected: Item::Node,
            instance: Instance::Node(1),
            time: 0.0,
            next: Step::PublishIntention,
            slept: Vec::new(),
            hits: RefCell::new(Vec::new()),
        }
    }
}

/// Four nodes, several fields each, and a few particles at phase 0, one node a phase behind.
fn scene() -> Sim {
    let physics = Physics { arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 }, ..Physics::default() };
    let mut sim = Sim::new(physics, 20_261_210, |i| NODE_COLORS[i % NODE_COLORS.len()]);
    let fields: [&[(f32, f32, f32)]; 4] = [
        &[(0.1, 0.04, 0.9), (0.0, -0.08, 0.55)],
        &[(-0.06, 0.08, 0.95), (0.09, 0.0, 0.7), (0.0, -0.05, 0.45)],
        &[(0.07, -0.07, 0.8)],
        &[(-0.1, 0.0, 0.9), (0.03, 0.09, 0.55)],
    ];
    for (node, list) in fields.iter().enumerate() {
        for &(x, y, reach) in *list {
            sim.add_field(node, Pos::new(x, y), reach);
        }
    }
    for &(x, y, dx, dy, color) in &[
        (0.2, 0.15, 0.12, 0.08, 0xdeb76e),
        (0.85, 0.3, -0.12, 0.1, 0x2a69c5),
        (1.2, 0.7, 0.04, -0.12, 0xdeb76e),
        (0.55, 0.55, 0.14, 0.0, 0x9aa6c8),
        (1.4, 0.15, -0.04, 0.12, 0x2a69c5),
    ] {
        sim.add_particle(Pos::new(x, y), color, Pos::new(dx, dy));
    }
    for (i, phase) in [1, 0, 1, 1].into_iter().enumerate() {
        sim.nodes[i].phase = phase;
    }
    sim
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

impl Zoo3 {
    fn entity(&self) -> Item {
        entity_of(self.selected)
    }

    /// The step Movement shows: the selected step, else the next one.
    fn lens(&self) -> Option<Step> {
        match self.selected {
            Item::Step(s) => Some(s),
            _ if self.entity() == Item::Movement => Some(self.next),
            _ => None,
        }
    }

    /// Is `entity` shown in full (selected, or Movement, which shows nodes and particles together)?
    fn full(&self, entity: Item) -> bool {
        let e = self.entity();
        e == entity || (e == Item::Movement && entity != Item::Field)
    }

    /// Is this property's overlay drawn: selected, or read or written by the lensed step?
    fn on(&self, item: Item) -> bool {
        self.selected == item
            || self.lens().is_some_and(|s| reads_writes(s).0.contains(&item) || reads_writes(s).1.contains(&item))
    }

    /// The highlight for `item`: a pulse if it's selected; else the lens's colour.
    fn lit(&self, item: Item) -> Option<u32> {
        if self.selected == item {
            return Some(overlay::pulse(self.time));
        }
        let (reads, writes) = reads_writes(self.lens()?);
        if writes.contains(&item) {
            Some(WRITES)
        } else if reads.contains(&item) {
            Some(READS)
        } else {
            None
        }
    }

    fn slept(&self, id: Id) -> bool {
        self.entity() == Item::Movement && self.slept.contains(&id)
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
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
        // The strip: the bottom fifth, leaving the config button its corner.
        let strip_h = (s.size.y * 0.2).max(s.em(7.5));
        let right = s.size.x - g - s.em(3.0);
        let top = s.size.y - g - strip_h;
        let menu_w = (right - g) * if portrait { 0.44 } else { 0.38 };
        let menu = Rect::new(Vec2::new(g, top), Vec2::new(menu_w, strip_h));
        let panel = Rect::new(Vec2::new(g * 2.0 + menu_w, top), Vec2::new(right - g * 2.0 - menu_w, strip_h));
        let size = (strip_h / 9.0).clamp(s.em(0.5), s.em(0.75));
        let view = Rect::new(Vec2::splat(g), Vec2::new(s.size.x - 2.0 * g, top - 2.0 * g));
        // Fit the nodes, padded by their fields' reach.
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for n in &self.sim.nodes {
            let reach = n.fields.iter().map(|f| f.reach).fold(0.3, f32::max) * 0.8;
            let p = Vec2::new(n.position.x, n.position.y);
            lo = lo.min(p - Vec2::splat(reach));
            hi = hi.max(p + Vec2::splat(reach));
        }
        let scale = (view.size.x / (hi.x - lo.x)).min(view.size.y / (hi.y - lo.y));
        let origin = view.center() - (lo + hi) * 0.5 * scale;
        Areas { view, menu, panel, size, scale, origin }
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas) {
        let hit = self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|h| h.1);
        if let Some(item) = hit {
            match item {
                Item::RunStep => {
                    self.run_step();
                    if !matches!(self.selected, Item::Step(_)) {
                        self.selected = Item::Movement;
                    }
                }
                Item::Reset => {
                    self.sim = scene();
                    self.next = Step::PublishIntention;
                    self.slept.clear();
                }
                _ => self.select(item),
            }
            return;
        }
        if a.view.contains(p)
            && let Some(instance) = self.instance_at(a, p)
        {
            self.instance = instance;
            // Tapping an instance of another entity selects that entity.
            let entity = match instance {
                Instance::Node(_) if !matches!(self.entity(), Item::Node | Item::Field | Item::Movement) => {
                    Some(Item::Node)
                }
                Instance::Particle(_) if !matches!(self.entity(), Item::Particle | Item::Movement) => {
                    Some(Item::Particle)
                }
                _ => None,
            };
            if let Some(e) = entity {
                self.selected = e;
            }
        }
    }

    pub fn pointer(&mut self, _p: Pointer, _a: &Areas) {}

    fn select(&mut self, item: Item) {
        self.selected = item;
        // Keep the panel's instance matched to the entity.
        match (entity_of(item), self.instance) {
            (Item::Particle, Instance::Node(_)) => self.instance = Instance::Particle(0),
            (Item::Node | Item::Field, Instance::Particle(_)) => self.instance = Instance::Node(1),
            _ => {}
        }
    }

    /// The particle or node under `p`: particles first, as they float over the nodes.
    fn instance_at(&self, a: &Areas, p: Vec2) -> Option<Instance> {
        let near = |at: Pos| to_screen(a, at).distance(p);
        let reach = (a.scale * 0.1).max(a.size * 1.6);
        let particle = (0..self.sim.particles.len())
            .filter(|&j| near(self.sim.particles[j].position) < reach)
            .min_by(|&x, &y| near(self.sim.particles[x].position).total_cmp(&near(self.sim.particles[y].position)));
        if let Some(j) = particle {
            return Some(Instance::Particle(j));
        }
        self.sim.nodes.iter().position(|n| near(n.position) < a.scale * 0.35).map(Instance::Node)
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_fields(shapes, a, s);
        self.draw_lines(shapes, a, s);
        self.draw_nodes(shapes, a, s);
        self.draw_particles(shapes, a, s);
        let size = self.strip_size(shapes, a);
        self.draw_menu(shapes, a, s, size);
        self.draw_panel(shapes, a, s, size);
    }

    fn draw_fields(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Field);
        for (i, n) in self.sim.nodes.iter().enumerate() {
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
        let sim = &self.sim;
        let thin = s.em(0.06);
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
        // selected node's, or every node's while Movement lights it.
        if self.on(Item::NodeFeedback) {
            let color = self.lit(Item::NodeFeedback).unwrap_or(INK);
            for (i, n) in sim.nodes.iter().enumerate() {
                if self.selected == Item::NodeFeedback && self.instance != Instance::Node(i) {
                    continue;
                }
                for f in &n.feedback {
                    if let Some(p) = sim.particle(f.particle) {
                        self.proposal(shapes, a, s, p.position, f.position, Some(n.position), color);
                    }
                }
            }
        }
        for p in &sim.particles {
            let at = to_screen(a, p.position);
            if self.on(Item::ParticleNodes) {
                let color = self.lit(Item::ParticleNodes).unwrap_or(p.color);
                for n in p.nodes.iter().filter_map(|id| sim.node_index(*id)) {
                    overlay::line(shapes, at, to_screen(a, sim.nodes[n].position), thin, rgba(color, 0.6));
                }
            }
            if self.on(Item::ParticleFeedback) {
                let color = self.lit(Item::ParticleFeedback).unwrap_or(INK);
                for f in &p.feedback {
                    let from = sim.node_index(f.node).map(|n| sim.nodes[n].position);
                    self.proposal(shapes, a, s, p.position, f.position, from, color);
                }
            }
            if self.full(Item::Particle) {
                let color = self.lit(Item::ParticleIntention).unwrap_or(p.color);
                overlay::arrow(shapes, at, to_screen(a, p.intention), s.em(0.1), rgba(color, 0.95));
            }
        }
    }

    /// A proposal: a subtle arrow from the particle to the proposed position, ringed, and a thin
    /// line on to the node it came from.
    #[allow(clippy::too_many_arguments)]
    fn proposal(&self, shapes: &mut Shapes, a: &Areas, s: Screen, at: Pos, to: Pos, node: Option<Pos>, color: u32) {
        let (p, q) = (to_screen(a, at), to_screen(a, to));
        overlay::arrow(shapes, p, q, s.em(0.06), rgba(color, 0.55));
        shapes.circle(q, s.em(0.28), rgba(color, 0.0)).outline(s.em(0.05), rgba(color, 0.7));
        if let Some(n) = node {
            overlay::line(shapes, q, to_screen(a, n), s.em(0.03), rgba(color, 0.35));
        }
    }

    fn draw_nodes(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let full = self.full(Item::Node);
        for (i, n) in self.sim.nodes.iter().enumerate() {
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
        for (j, p) in self.sim.particles.iter().enumerate() {
            let c = to_screen(a, p.position);
            if !full {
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

    /// The menu's chips at text size `size`: the entities first, then the selected entity's
    /// items, wrapping. None if they overflow the bucket.
    fn menu_layout(&self, shapes: &Shapes, m: Rect, size: f32) -> Option<Vec<(Rect, Item, String)>> {
        let pad = size * 0.8;
        let gap = size * 0.4;
        let h = size * 1.6;
        let (left, right) = (m.min.x + pad, m.max().x - pad);
        let mut chips = Vec::new();
        let (mut x, mut y) = (left, m.min.y + pad + h * 0.5);
        let entity = self.entity();
        let items = ENTITIES.iter().copied().chain(std::iter::once(Item::Reset)).chain(children(entity));
        for (k, item) in items.enumerate() {
            // A placeholder after the entities starts the items on a fresh row.
            if k == ENTITIES.len() {
                x = left;
                y += h + gap * 1.5;
                continue;
            }
            let label = match item {
                Item::Step(step) if step == self.next => format!("> {}", entry(item).short),
                _ => entry(item).short.to_string(),
            };
            let w = shapes.text_width(size, &label) + size * 1.1;
            if x > left && x + w > right {
                x = left;
                y += h + gap;
            }
            if w > right - left || y + h * 0.5 > m.max().y - pad * 0.4 {
                return None;
            }
            chips.push((Rect::new(Vec2::new(x, y - h * 0.5), Vec2::new(w, h)), item, label));
            x += w + gap;
        }
        Some(chips)
    }

    /// The strip's one text size: the largest that fits the menu in its bucket.
    fn strip_size(&self, shapes: &Shapes, a: &Areas) -> f32 {
        let mut size = a.size;
        while size > a.size * 0.45 && self.menu_layout(shapes, a.menu, size).is_none() {
            size *= 0.93;
        }
        size
    }

    /// The menu: the entities on the first row, the selected entity's items below, as chips.
    fn draw_menu(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let m = a.menu;
        shapes.rounded_rect(m.center(), m.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let mut hits = self.hits.borrow_mut();
        hits.clear();
        let entity = self.entity();
        let chips = self.menu_layout(shapes, m, size).unwrap_or_default();
        for (r, item, label) in chips {
            let is_entity = ENTITIES.contains(&item);
            let action = matches!(item, Item::RunStep | Item::Reset);
            let on = is_entity && item == entity;
            let fill = if on || action { SURFACE } else { PANEL };
            let chip = shapes.rounded_rect(r.center(), r.size, size * 0.4, rgba(fill, 1.0));
            match () {
                _ if item == self.selected => chip.outline(size * 0.12, rgba(overlay::pulse(self.time), 1.0)),
                _ if on || action => chip.outline(size * 0.08, rgba(NOTE_INK, 0.85)),
                _ => chip.outline(size * 0.05, rgba(MUTED, 0.55)),
            };
            let ink = match () {
                _ if action => NOTE_INK,
                _ if is_entity && !on => MUTED,
                _ => INK,
            };
            shapes.text(r.center(), size, &label, rgba(ink, 1.0));
            hits.push((r, item));
        }
    }

    /// The panel: what's selected, the zoo's note on it, and the instance's visual tags, the
    /// selected property's first.
    fn draw_panel(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let p = a.panel;
        shapes.rounded_rect(p.center(), p.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let pad = size * 0.8;
        let left = p.min.x + pad;
        let right = p.max().x - pad;
        let mut y = p.min.y + pad + size * 0.5;
        let sel = entry(self.selected);
        let sim = &self.sim;
        let (subject, at) = match self.instance {
            Instance::Node(i) => (format!("node {}", sim.nodes[i].id.name()), sim.nodes[i].position),
            Instance::Particle(j) => (format!("particle {}", sim.particles[j].id.name()), sim.particles[j].position),
        };
        let title = if self.entity() == Item::Movement {
            format!("Movement  {}   ({subject})", if sel.depth > 0 { sel.name } else { "" })
        } else if sel.depth == 0 {
            format!("{}  ({subject})", sel.name)
        } else {
            format!("{subject}  >  {}", sel.name)
        };
        let title = fit_text(shapes, &title, size, right - left);
        shapes.text(Vec2::new(left + shapes.text_width(size, &title) * 0.5, y), size, &title, rgba(INK, 1.0));
        y += size * 1.45;
        for line in wrap(shapes, sel.note, size * 0.85, right - left).iter().take(3) {
            let w = shapes.text_width(size * 0.85, line);
            shapes.text(Vec2::new(left + w * 0.5, y), size * 0.85, line, rgba(NOTE_INK, 1.0));
            y += size * 1.2;
        }
        y += size * 0.5;
        let mut rows = self.rows();
        if let Some(k) = rows.iter().position(|r| r.0 == self.selected) {
            let row = rows.remove(k);
            rows.insert(0, row);
        }
        let tag = size;
        for (item, label, items) in &rows {
            if y + tag > p.max().y - pad * 0.3 {
                break;
            }
            let lit = match *label {
                "reads" if *item == Item::Movement => Some(READS),
                "writes" if *item == Item::Movement => Some(WRITES),
                _ if *item == self.selected => Some(overlay::pulse(self.time)),
                _ => self.lit(*item),
            };
            let used = overlay::tag(shapes, Vec2::new(left - tag * 0.3, y), right, label, items, tag, lit);
            y += tag * 1.7 * used as f32;
        }
        // One line from the panel to its instance.
        let subject = to_screen(a, at);
        let edge = p.min.y - s.em(0.25);
        let color = rgba(overlay::pulse(self.time), 0.5);
        overlay::pointer(shapes, subject, Vec2::new(p.min.x, edge), Vec2::new(p.max().x, edge), s.em(0.05), color);
    }

    /// The instance's visual tags: (item, label, values).
    fn rows(&self) -> Vec<(Item, &'static str, Vec<String>)> {
        let sim = &self.sim;
        let pt = |p: Pos| format!("{:.2}, {:.2}", p.x, p.y);
        let mut rows = Vec::new();
        if let Some(step) = self.lens() {
            let (reads, writes) = reads_writes(step);
            let names = |items: &[Item]| items.iter().map(|i| full_name(*i)).collect();
            rows.push((Item::Movement, "reads", names(reads)));
            rows.push((Item::Movement, "writes", names(writes)));
        }
        match self.instance {
            Instance::Node(i) => {
                let n = &sim.nodes[i];
                if self.entity() == Item::Field {
                    let list = n.fields.iter().map(|f| format!("{} reach {:.2}", f.id.name(), f.reach));
                    rows.push((Item::Field, "fields", list.collect()));
                    let list = n.fields.iter().map(|f| format!("{} push {}", f.id.name(), pt(f.effect.push)));
                    rows.push((Item::FieldEffect, "effects", list.collect()));
                    return rows;
                }
                rows.push((Item::NodePosition, "position", vec![pt(n.position)]));
                rows.push((Item::NodeColor, "color", vec![format!("#{:06x}", n.color)]));
                rows.push((Item::NodePhase, "phase", vec![n.phase.to_string()]));
                rows.push((Item::NodeFields, "fields", n.fields.iter().map(|f| f.id.name()).collect()));
                rows.push((Item::NodeParticles, "particles", n.particles.iter().map(|p| p.name()).collect()));
                let list = n.intentions.iter().map(|i| format!("{}@{}: {}", i.particle.name(), i.phase, pt(i.target)));
                rows.push((Item::NodeIntentions, "intentions", list.collect()));
                let list = n.feedback.iter().map(|f| format!("{}@{}: {}", f.particle.name(), f.phase, pt(f.position)));
                rows.push((Item::NodeFeedback, "feedback", list.collect()));
            }
            Instance::Particle(j) => {
                let p = &sim.particles[j];
                let uuid = p.id.uuid();
                rows.push((Item::ParticleId, "ID", vec![p.id.name(), format!("{}..", &uuid[..8])]));
                rows.push((Item::ParticlePosition, "position", vec![pt(p.position)]));
                rows.push((Item::ParticleColor, "color", vec![format!("#{:06x}", p.color)]));
                rows.push((Item::ParticlePhase, "phase", vec![p.phase.to_string()]));
                rows.push((Item::ParticleNodes, "vicinity", p.nodes.iter().map(|n| n.name()).collect()));
                let list = p.feedback.iter().map(|f| format!("{}@{}: {}", f.node.name(), f.phase, pt(f.position)));
                rows.push((Item::ParticleFeedback, "feedback", list.collect()));
                rows.push((Item::ParticleIntention, "intention", vec![pt(p.intention)]));
                rows.push((Item::ParticleAge, "age", vec![p.age.to_string()]));
            }
        }
        rows
    }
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

/// `text`, cut short with ".." if it would run past `width`.
fn fit_text(shapes: &Shapes, text: &str, size: f32, width: f32) -> String {
    if shapes.text_width(size, text) <= width {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && shapes.text_width(size, &format!("{s}..")) > width {
        s.pop();
    }
    format!("{}..", s.trim_end())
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
