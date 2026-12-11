//! The v3 zoo (a mode of the doc's View, opened with `?demo`): the conceptual model's entities,
//! drawn straight from `v3`'s own data, so what the zoo shows is what the implementation holds.
//!
//! Primarily a viewport; secondarily a floating menu, the property tree: each entity with its
//! properties nested beneath it, one group open at a time. A row's dot toggles its overlay on every
//! instance; a parent's name opens its group. Hovering a row (or tapping it, on a phone) pulses its
//! overlays and shows its note. Tapping a node or particle selects it; its details stand in a panel
//! that points at it with one line. The Movement group steps the movement loop and lights what each
//! step reads and writes.

use engine::glam::Vec2;
use engine::{Phase as PointerPhase, Pointer, Screen, Shapes, rgba};
use v3::{Arrangement, Id, Physics, Pos, Sim, Step};

use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE};
use crate::view::Rect;

/// Every item of the property tree.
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

/// The tree, in order: each item, its depth, its name (the doc's words), and the zoo's note on it.
const TREE: [(Item, u8, &str, &str); 25] = [
    (
        Item::Node,
        0,
        "Node",
        "Four nodes in offset rows: one node within the context of four. Tap a node or a particle to select it; its details stand in the panel, which points at it.",
    ),
    (Item::NodePosition, 1, "position", "Static, global, constant: in node spacings, adjacent nodes one apart."),
    (Item::NodeColor, 1, "color", "Set per node, for demonstration: an overlay on the node."),
    (Item::NodePhase, 1, "phase", "A tiny badge on each node. It advances when the node resolves intentions."),
    (Item::NodeFields, 1, "fields", "The fields this node carries, by pronounceable ID."),
    (
        Item::NodeParticles,
        1,
        "ID of particles in vicinity",
        "Observed at the start of the node's update: the particles whose published locale holds this node. Each draws its own line to the node.",
    ),
    (
        Item::NodeIntentions,
        1,
        "incoming intention of local particles",
        "Indexed by ID and phase: each local particle's intended next position, as the node observed it.",
    ),
    (
        Item::NodeFeedback,
        1,
        "feedback for local particles",
        "Indexed by ID and phase: the position this node proposes to each local particle, drawn from the particle. Placeholder: physics is deferred, so a node proposes the intended position unchanged.",
    ),
    (
        Item::Field,
        0,
        "field",
        "A soft region from its node, full at the node, transparent at its reach. Placeholder: how far a field reaches is a number the zoo chose.",
    ),
    (
        Item::FieldEffect,
        1,
        "effect",
        "Placeholder: an effect here is a push, drawn as dots drifting through the field's region. Effects add across fields; nothing reads them until physics arrives.",
    ),
    (Item::Particle, 0, "Particle", "Immaterial points, free-floating relative to the nodes. Tap one to select it."),
    (Item::ParticleId, 1, "ID", "A UUID and its derived pronounceable ID, written beside the particle."),
    (Item::ParticlePosition, 1, "position", "Global here, for simplicity: where the particle reports itself."),
    (Item::ParticleColor, 1, "color", "Simple, for demonstration."),
    (
        Item::ParticlePhase,
        1,
        "phase",
        "A tiny badge on each particle. It advances when the particle finds its new intention.",
    ),
    (
        Item::ParticleNodes,
        1,
        "nodes within vicinity",
        "Its locale: the 3 nodes closest to its intent, published with its intention. Lines in the particle's colour, for the selected particle.",
    ),
    (
        Item::ParticleFeedback,
        1,
        "feedback from local nodes",
        "Gathered from its local nodes at its own phase, then resolved into its new position. Each proposal is a ring, joined to the node it came from. Placeholder: proposals combine as their mean.",
    ),
    (
        Item::ParticleIntention,
        1,
        "intention",
        "Its intended next position: an arrow from the particle. Placeholder: until physics arrives, a particle keeps intending the same step (its heading).",
    ),
    (Item::ParticleAge, 1, "age", "Evolve state: phases lived, the natural process these particles track."),
    (
        Item::Movement,
        0,
        "Movement",
        "The movement loop, one step at a time. While open, it lights what the next step reads (green) and writes (orange). Every entity reads the state published before the step and writes only itself; zz marks one that slept because a neighbor or local node was behind its phase.",
    ),
    (
        Item::Step(Step::PublishIntention),
        1,
        "1 publish intention",
        "Particle: find & publish new nodes within vicinity, with its intention.",
    ),
    (
        Item::Step(Step::ResolveIntentions),
        1,
        "2 resolve intentions",
        "Node: check local phases; then observe local particles, resolve their intentions into feedback, advance phase.",
    ),
    (
        Item::Step(Step::ResolveFeedback),
        1,
        "3 resolve feedback",
        "Particle: check local phases; then aggregate feedback from local nodes, resolve it, change position, evolve state (age).",
    ),
    (
        Item::Step(Step::FindIntention),
        1,
        "4 find intention",
        "Particle: find its new intention from where it is now, then advance phase. Repeat.",
    ),
    (Item::RunStep, 1, "run next step", "Runs the next step (marked >) for every entity it names."),
];

/// Rows after the tree proper: actions under Movement.
const RESET: (Item, u8, &str, &str) =
    (Item::Reset, 1, "reset", "Back to the start: every particle at phase 0, one node a phase behind its neighbors.");

const NODE_COLORS: [u32; 4] = [0xe06c75, 0x98c379, 0x61afef, 0xe5c07b];
const FIELD_COLORS: [u32; 4] = [0x4fc3b5, 0xa77bf3, 0xf2a65a, 0x6aa9ff];
const READS: u32 = 0x7ee0a0;
const WRITES: u32 = 0xff8a2a;
/// How long a tapped item keeps pulsing, in seconds.
const FOCUS_TIME: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selected {
    Node(usize),
    Particle(usize),
}

pub struct Zoo3 {
    pub sim: Sim,
    selected: Selected,
    shown: [bool; TREE.len()],
    /// The open group (a top-level row of the tree).
    open: Option<usize>,
    hover: Option<Item>,
    /// The last tapped item, and when.
    focus: Option<(Item, f32)>,
    time: f32,
    /// The menu folded to its title row (tap the title to fold or unfold).
    folded: bool,
    /// The step the loop runs next.
    next: Step,
    /// Entities that slept through the last step.
    slept: Vec<Id>,
}

/// Where everything sits this frame.
#[derive(Clone, Copy)]
pub struct Areas {
    pub menu: Rect,
    pub view: Rect,
    /// Where the selected entity's details stand: beside the nodes, or below them in portrait.
    tags: Rect,
    portrait: bool,
    row: f32,
    /// Sim units to pixels.
    scale: f32,
    origin: Vec2,
}

impl Default for Zoo3 {
    fn default() -> Self {
        Zoo3 {
            sim: scene(),
            selected: Selected::Node(1),
            shown: [true; TREE.len()],
            open: Some(index(Item::Particle)),
            hover: None,
            focus: None,
            time: 0.0,
            folded: false,
            next: Step::PublishIntention,
            slept: Vec::new(),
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

fn index(item: Item) -> usize {
    TREE.iter().position(|t| t.0 == item).expect("item in tree")
}

fn entry(item: Item) -> (Item, u8, &'static str, &'static str) {
    if item == Item::Reset { RESET } else { TREE[index(item)] }
}

/// What a step reads and writes, as items of the tree.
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
    fn shown(&self, item: Item) -> bool {
        TREE.iter().position(|t| t.0 == item).is_none_or(|i| self.shown[i])
    }

    /// The rows the menu shows: every top-level row, and the open group's children.
    fn visible(&self) -> Vec<Item> {
        let mut rows = Vec::new();
        let mut group = 0;
        for (k, t) in TREE.iter().enumerate() {
            if t.1 == 0 {
                group = k;
            }
            if t.1 == 0 || self.open == Some(group) {
                rows.push(t.0);
            }
        }
        if self.open == Some(index(Item::Movement)) {
            rows.push(Item::Reset);
        }
        rows
    }

    /// The step the lens shows: the hovered or focused step, else the next one, while Movement is open.
    fn lens(&self) -> Option<Step> {
        if self.open != Some(index(Item::Movement)) || !self.shown(Item::Movement) {
            return None;
        }
        let pick = |i: Item| if let Item::Step(s) = i { Some(s) } else { None };
        self.hover
            .and_then(pick)
            .or(self.focus.filter(|f| self.time - f.1 < FOCUS_TIME).and_then(|f| pick(f.0)))
            .or(Some(self.next))
    }

    /// The highlight for `item`'s overlays: a pulse if it's hovered or was just tapped; else the
    /// lens's colour, if the lensed step reads or writes it.
    fn lit(&self, item: Item) -> Option<u32> {
        let focused = self.focus.is_some_and(|(f, at)| f == item && self.time - at < FOCUS_TIME);
        if self.hover == Some(item) || focused {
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

    /// The item whose note the menu shows.
    fn noted(&self) -> Option<Item> {
        self.hover.or(self.focus.filter(|(_, at)| self.time - at < FOCUS_TIME * 2.0).map(|f| f.0))
    }

    fn slept(&self, id: Id) -> bool {
        self.shown(Item::Movement) && self.slept.contains(&id)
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
        let g = s.em(0.75);
        let portrait = s.size.y > s.size.x;
        let row = if portrait { s.em(1.65) } else { s.em(1.9) };
        let w = if portrait { s.size.x - 2.0 * g } else { s.em(19.0).min(s.vw(42.0)) };
        let h = if self.folded {
            row * 1.2
        } else {
            row * (self.visible().len() as f32 + 1.0) + s.em(if portrait { 3.6 } else { 6.0 })
        };
        let menu = Rect::new(Vec2::splat(g), Vec2::new(w, h));
        let view = if portrait {
            let top = menu.max().y + g;
            Rect::new(Vec2::new(g, top), Vec2::new(w, (s.size.y - top - s.em(4.5)).max(s.em(6.0))))
        } else {
            let left = menu.max().x + g;
            Rect::new(Vec2::new(left, g), Vec2::new(s.size.x - left - g, s.size.y - 2.0 * g))
        };
        // The nodes take one part of the view; the selected entity's details, the rest.
        let (nodes, tags) = if portrait {
            let h = view.size.y * 0.55;
            (
                Rect::new(view.min, Vec2::new(view.size.x, h)),
                Rect::new(view.min + Vec2::new(0.0, h), Vec2::new(view.size.x, view.size.y - h)),
            )
        } else {
            let w = view.size.x * 0.58;
            (
                Rect::new(view.min, Vec2::new(w, view.size.y)),
                Rect::new(view.min + Vec2::new(w, 0.0), Vec2::new(view.size.x - w, view.size.y)),
            )
        };
        // Fit the nodes, padded by their fields' reach.
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for n in &self.sim.nodes {
            let reach = n.fields.iter().map(|f| f.reach).fold(0.3, f32::max);
            let p = Vec2::new(n.position.x, n.position.y);
            lo = lo.min(p - Vec2::splat(reach));
            hi = hi.max(p + Vec2::splat(reach));
        }
        let scale = (nodes.size.x / (hi.x - lo.x)).min(nodes.size.y / (hi.y - lo.y));
        let origin = nodes.center() - (lo + hi) * 0.5 * scale;
        Areas { menu, view, tags, portrait, row, scale, origin }
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas) {
        let title = Rect::new(a.menu.min, Vec2::new(a.menu.size.x, a.row));
        if title.contains(p) {
            self.folded = !self.folded;
            self.hover = None;
            return;
        }
        if !self.folded
            && let Some((k, item)) = self.row_at(a, p)
        {
            self.focus = Some((item, self.time));
            match item {
                Item::RunStep => self.run_step(),
                Item::Reset => {
                    self.sim = scene();
                    self.next = Step::PublishIntention;
                    self.slept.clear();
                }
                Item::Step(_) => {}
                _ => {
                    let depth = entry(item).1;
                    let on_dot = p.x < row_rect(a, k).min.x + a.row * (0.9 + depth as f32 * 0.65);
                    if depth == 0 && !on_dot {
                        let i = index(item);
                        self.open = if self.open == Some(i) { None } else { Some(i) };
                    } else {
                        self.toggle(item);
                    }
                }
            }
            return;
        }
        if a.view.contains(p)
            && let Some(sel) = self.entity_at(a, p)
        {
            self.selected = sel;
        }
    }

    pub fn pointer(&mut self, p: Pointer, a: &Areas) {
        if p.phase == PointerPhase::Move {
            self.hover = self.row_at(a, p.pos).filter(|_| !self.folded).map(|r| r.1);
        }
    }

    fn toggle(&mut self, item: Item) {
        let i = index(item);
        let on = !self.shown[i];
        self.shown[i] = on;
        let depth = TREE[i].1;
        if depth == 0 {
            // A parent carries its children.
            let children = TREE[i + 1..].iter().take_while(|t| t.1 > 0).count();
            self.shown[i + 1..=i + children].fill(on);
        } else if on {
            // A child shown shows its parent.
            let parent = TREE[..i].iter().rposition(|t| t.1 == 0).expect("parent");
            self.shown[parent] = true;
        }
    }

    fn row_at(&self, a: &Areas, p: Vec2) -> Option<(usize, Item)> {
        self.visible().into_iter().enumerate().find(|(k, _)| row_rect(a, *k).contains(p))
    }

    /// The particle or node under `p`: particles first, as they float over the nodes.
    fn entity_at(&self, a: &Areas, p: Vec2) -> Option<Selected> {
        let reach = (a.scale * 0.12).max(a.row * 0.5);
        let near = |at: Pos| to_screen(a, at).distance(p);
        let particle = (0..self.sim.particles.len())
            .filter(|&j| near(self.sim.particles[j].position) < reach)
            .min_by(|&x, &y| near(self.sim.particles[x].position).total_cmp(&near(self.sim.particles[y].position)));
        if let Some(j) = particle.filter(|_| self.shown(Item::Particle)) {
            return Some(Selected::Particle(j));
        }
        let node = self.sim.nodes.iter().position(|n| near(n.position) < a.scale * 0.35);
        node.filter(|_| self.shown(Item::Node)).map(Selected::Node)
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_fields(shapes, a, s);
        self.draw_lines(shapes, a, s);
        self.draw_nodes(shapes, a, s);
        self.draw_particles(shapes, a, s);
        self.draw_details(shapes, a, s);
        self.draw_menu(shapes, a, s);
    }

    fn draw_fields(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.shown(Item::Field) {
            return;
        }
        let lit = self.lit(Item::Field);
        for n in &self.sim.nodes {
            let c = to_screen(a, n.position);
            for (k, f) in n.fields.iter().enumerate() {
                let color = FIELD_COLORS[k % FIELD_COLORS.len()];
                overlay::region(shapes, c, f.reach * a.scale, color, 0.3);
                if let Some(l) = lit {
                    shapes.circle(c, f.reach * a.scale, rgba(l, 0.0)).outline(s.em(0.08), rgba(l, 0.6));
                }
                if self.shown(Item::FieldEffect) {
                    let push = Vec2::new(f.effect.push.x, f.effect.push.y);
                    let color = self.lit(Item::FieldEffect).unwrap_or(color);
                    let time = self.time + k as f32 * 0.37;
                    overlay::drift(shapes, c, f.reach * a.scale, push, time, color, s.em(0.11));
                }
            }
        }
    }

    /// Lines and arrows between entities: who is local to whom, intentions and feedback.
    fn draw_lines(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let sim = &self.sim;
        let thin = s.em(0.06);
        if let Selected::Node(i) = self.selected {
            let node = &sim.nodes[i];
            let at = to_screen(a, node.position);
            if self.shown(Item::NodeParticles) {
                let lit = self.lit(Item::NodeParticles);
                for p in node.particles.iter().filter_map(|id| sim.particle(*id)) {
                    overlay::line(shapes, to_screen(a, p.position), at, thin, rgba(lit.unwrap_or(p.color), 0.7));
                }
            }
            if self.shown(Item::NodeFeedback) {
                // The node's feedback, drawn from each particle to the position proposed to it.
                let color = self.lit(Item::NodeFeedback).unwrap_or(INK);
                for f in &node.feedback {
                    if let Some(p) = sim.particle(f.particle) {
                        self.proposal(shapes, a, s, p.position, f.position, None, color);
                    }
                }
            }
        }
        // A particle's locale and feedback: the selected particle's, or every particle's while lit.
        for (j, p) in sim.particles.iter().enumerate() {
            let selected = self.selected == Selected::Particle(j);
            let at = to_screen(a, p.position);
            let lit = self.lit(Item::ParticleNodes);
            if self.shown(Item::ParticleNodes) && (selected || lit.is_some()) {
                let color = lit.unwrap_or(p.color);
                for n in p.nodes.iter().filter_map(|id| sim.node_index(*id)) {
                    overlay::line(shapes, at, to_screen(a, sim.nodes[n].position), thin, rgba(color, 0.75));
                }
            }
            let lit = self.lit(Item::ParticleFeedback);
            if self.shown(Item::ParticleFeedback) && (selected || lit.is_some()) {
                let color = lit.unwrap_or(INK);
                for f in &p.feedback {
                    let from = sim.node_index(f.node).map(|n| sim.nodes[n].position);
                    self.proposal(shapes, a, s, p.position, f.position, from, color);
                }
            }
        }
        if self.shown(Item::ParticleIntention) && self.shown(Item::Particle) {
            let lit = self.lit(Item::ParticleIntention);
            for p in &sim.particles {
                let (from, to) = (to_screen(a, p.position), to_screen(a, p.intention));
                overlay::arrow(shapes, from, to, s.em(0.1), rgba(lit.unwrap_or(p.color), 0.95));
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
        if !self.shown(Item::Node) {
            return;
        }
        for (i, n) in self.sim.nodes.iter().enumerate() {
            let c = to_screen(a, n.position);
            if self.shown(Item::NodeColor) {
                let overlay = shapes.circle(c, s.em(0.7), rgba(n.color, 0.45));
                if let Some(l) = self.lit(Item::NodeColor) {
                    overlay.outline(s.em(0.1), rgba(l, 1.0));
                }
            }
            if self.selected == Selected::Node(i) {
                let ring = self.lit(Item::Node).unwrap_or(overlay::pulse(self.time));
                shapes.circle(c, s.em(1.0), rgba(ring, 0.0)).outline(s.em(0.12), rgba(ring, 0.9));
            }
            // The node itself: an immaterial point.
            shapes.circle(c, s.em(0.22), rgba(INK, 1.0));
            if self.shown(Item::NodePhase) {
                let at = c + Vec2::new(s.em(0.75), -s.em(0.75));
                overlay::badge(shapes, at, &n.phase.to_string(), s.em(0.8), self.lit(Item::NodePhase));
            }
            if self.slept(n.id) {
                zz(shapes, c + Vec2::new(-s.em(0.85), -s.em(0.8)), s.em(0.7));
            }
        }
    }

    fn draw_particles(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.shown(Item::Particle) {
            return;
        }
        let lit = self.lit(Item::Particle);
        for (j, p) in self.sim.particles.iter().enumerate() {
            let c = to_screen(a, p.position);
            let color = if self.shown(Item::ParticleColor) { p.color } else { INK };
            let blob = shapes.circle(c, s.em(0.32), rgba(color, 0.95));
            match (lit, self.lit(Item::ParticleColor)) {
                (Some(l), _) | (None, Some(l)) => {
                    blob.outline(s.em(0.08), rgba(l, 1.0));
                }
                _ => {}
            }
            if self.selected == Selected::Particle(j) {
                let ring = overlay::pulse(self.time);
                shapes.circle(c, s.em(0.62), rgba(ring, 0.0)).outline(s.em(0.1), rgba(ring, 0.9));
            }
            if self.lit(Item::ParticlePosition).is_some() {
                shapes.circle(c, s.em(0.12), rgba(self.lit(Item::ParticlePosition).unwrap_or(INK), 1.0));
            }
            if self.shown(Item::ParticlePhase) {
                let at = c + Vec2::new(s.em(0.55), -s.em(0.55));
                overlay::badge(shapes, at, &p.phase.to_string(), s.em(0.65), self.lit(Item::ParticlePhase));
            }
            if self.shown(Item::ParticleId) {
                let name = p.id.name();
                let size = s.em(0.6);
                let ink = self.lit(Item::ParticleId).unwrap_or(MUTED);
                let at = c + Vec2::new(0.0, s.em(0.95));
                shapes.text(at, size, &name, rgba(ink, 1.0));
            }
            if self.slept(p.id) {
                zz(shapes, c + Vec2::new(-s.em(0.6), -s.em(0.55)), s.em(0.6));
            }
        }
    }

    /// The selected entity's details: a panel of visual tags, pointing at its subject with one line.
    fn draw_details(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let sim = &self.sim;
        let size = s.em(0.72);
        let pt = |p: Pos| format!("{:.2}, {:.2}", p.x, p.y);
        let mut rows: Vec<(Item, &str, Vec<String>)> = Vec::new();
        let (title, at) = match self.selected {
            Selected::Node(i) => {
                if !self.shown(Item::Node) {
                    return;
                }
                let n = &sim.nodes[i];
                if self.shown(Item::NodePosition) {
                    rows.push((Item::NodePosition, "position", vec![pt(n.position)]));
                }
                if self.shown(Item::NodePhase) {
                    rows.push((Item::NodePhase, "phase", vec![n.phase.to_string()]));
                }
                if self.shown(Item::NodeFields) {
                    rows.push((Item::NodeFields, "fields", n.fields.iter().map(|f| f.id.name()).collect()));
                }
                if self.shown(Item::NodeParticles) {
                    rows.push((
                        Item::NodeParticles,
                        "particles in vicinity",
                        n.particles.iter().map(|p| p.name()).collect(),
                    ));
                }
                if self.shown(Item::NodeIntentions) {
                    let list =
                        n.intentions.iter().map(|i| format!("{}@{}: {}", i.particle.name(), i.phase, pt(i.target)));
                    rows.push((Item::NodeIntentions, "intentions", list.collect()));
                }
                if self.shown(Item::NodeFeedback) {
                    let list =
                        n.feedback.iter().map(|f| format!("{}@{}: {}", f.particle.name(), f.phase, pt(f.position)));
                    rows.push((Item::NodeFeedback, "feedback", list.collect()));
                }
                if self.shown(Item::Field) && self.shown(Item::FieldEffect) {
                    let list = n.fields.iter().map(|f| format!("{} push {}", f.id.name(), pt(f.effect.push)));
                    rows.push((Item::FieldEffect, "effects", list.collect()));
                }
                (format!("node {}", n.id.name()), n.position)
            }
            Selected::Particle(j) => {
                if !self.shown(Item::Particle) {
                    return;
                }
                let p = &sim.particles[j];
                if self.shown(Item::ParticleId) {
                    let uuid = p.id.uuid();
                    rows.push((Item::ParticleId, "ID", vec![p.id.name(), format!("{}..", &uuid[..8])]));
                }
                if self.shown(Item::ParticlePosition) {
                    rows.push((Item::ParticlePosition, "position", vec![pt(p.position)]));
                }
                if self.shown(Item::ParticleColor) {
                    rows.push((Item::ParticleColor, "color", vec![format!("#{:06x}", p.color)]));
                }
                if self.shown(Item::ParticlePhase) {
                    rows.push((Item::ParticlePhase, "phase", vec![p.phase.to_string()]));
                }
                if self.shown(Item::ParticleNodes) {
                    rows.push((
                        Item::ParticleNodes,
                        "nodes within vicinity",
                        p.nodes.iter().map(|n| n.name()).collect(),
                    ));
                }
                if self.shown(Item::ParticleFeedback) {
                    let list = p.feedback.iter().map(|f| format!("{}@{}: {}", f.node.name(), f.phase, pt(f.position)));
                    rows.push((Item::ParticleFeedback, "feedback", list.collect()));
                }
                if self.shown(Item::ParticleIntention) {
                    rows.push((Item::ParticleIntention, "intention", vec![pt(p.intention)]));
                }
                if self.shown(Item::ParticleAge) {
                    rows.push((Item::ParticleAge, "age", vec![p.age.to_string()]));
                }
                (format!("particle {}", p.id.name()), p.position)
            }
        };
        let t = a.tags;
        let pad = s.em(0.9);
        let gap = size * 1.7;
        let left = t.min.x + pad;
        let right = t.max().x - s.em(0.4);
        let mut y = t.min.y + pad + size;
        shapes.text(Vec2::new(left + shapes.text_width(size, &title) * 0.5, y), size, &title, rgba(INK, 1.0));
        let top = y - size;
        y += gap;
        for (item, label, items) in &rows {
            if y > t.max().y - size {
                break;
            }
            let used = overlay::tag(shapes, Vec2::new(left, y), right, label, items, size, self.lit(*item));
            y += gap * used as f32 + size * 0.35;
        }
        let bottom = y - gap;
        let subject = to_screen(a, at);
        let color = rgba(overlay::pulse(self.time), 0.7);
        let width = s.em(0.06);
        if a.portrait {
            let edge = t.min.y + pad * 0.4;
            overlay::pointer(shapes, subject, Vec2::new(left, edge), Vec2::new(right, edge), width, color);
        } else {
            let edge = t.min.x + pad * 0.4;
            overlay::pointer(shapes, subject, Vec2::new(edge, top), Vec2::new(edge, bottom.max(top)), width, color);
        }
    }

    fn draw_menu(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let m = a.menu;
        shapes.rounded_rect(m.center(), m.size, s.em(0.6), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let size = s.em(0.8);
        let pad = s.em(0.8);
        let title = if self.folded { "ZOO  v3   +" } else { "ZOO  v3   -" };
        shapes.text(
            Vec2::new(m.min.x + pad + shapes.text_width(size, title) * 0.5, m.min.y + a.row * 0.6),
            size,
            title,
            rgba(MUTED, 1.0),
        );
        if self.folded {
            return;
        }
        let visible = self.visible();
        for (k, &item) in visible.iter().enumerate() {
            let (_, depth, name, _) = entry(item);
            let r = row_rect(a, k);
            if self.hover == Some(item) || self.lit(item).is_some() {
                shapes.rounded_rect(r.center(), r.size, s.em(0.35), rgba(SURFACE, 1.0));
            }
            // A child hangs from its parent by a short rule.
            let x = r.min.x + pad + depth as f32 * s.em(1.2);
            if depth > 0 {
                overlay::line(
                    shapes,
                    Vec2::new(x - s.em(0.8), r.center().y),
                    Vec2::new(x - s.em(0.3), r.center().y),
                    s.em(0.05),
                    rgba(MUTED, 0.7),
                );
            }
            let dot = Vec2::new(x + s.em(0.3), r.center().y);
            let ink = match item {
                Item::Step(step) => {
                    if step == self.next {
                        shapes.text(dot, size, ">", rgba(overlay::pulse(self.time), 1.0));
                    }
                    INK
                }
                Item::RunStep | Item::Reset => {
                    let button = Vec2::new(r.size.x - (x - r.min.x) - pad * 0.5, r.size.y * 0.8);
                    let c = Vec2::new(x + button.x * 0.5, r.center().y);
                    shapes
                        .rounded_rect(c, button, s.em(0.35), rgba(SURFACE, 1.0))
                        .outline(s.em(0.05), rgba(NOTE_INK, 0.6));
                    NOTE_INK
                }
                _ => {
                    let on = self.shown(item);
                    let parent_open = depth == 0 && self.open == Some(index(item));
                    let mark = shapes.circle(dot, s.em(0.3), rgba(if on { NOTE_INK } else { PANEL }, 1.0));
                    mark.outline(s.em(0.06), rgba(if on { NOTE_INK } else { MUTED }, 1.0));
                    if depth == 0 {
                        let fold = if parent_open { "-" } else { "+" };
                        let fx = r.max().x - pad * 0.8;
                        shapes.text(Vec2::new(fx, r.center().y), size, fold, rgba(MUTED, 1.0));
                    }
                    if on { INK } else { MUTED }
                }
            };
            let tx = x + s.em(1.0);
            let text_size = if depth == 0 { size } else { size * 0.9 };
            let fits = fit_text(shapes, name, text_size, r.max().x - tx - pad * 1.2);
            shapes.text(
                Vec2::new(tx + shapes.text_width(text_size, &fits) * 0.5, r.center().y),
                text_size,
                &fits,
                rgba(ink, 1.0),
            );
        }
        // The note on the hovered or tapped item: the zoo's own words.
        if let Some(item) = self.noted() {
            let note = entry(item).3;
            let top = row_rect(a, visible.len()).min.y + s.em(0.4);
            let width = m.size.x - 2.0 * pad;
            for (k, line) in wrap(shapes, note, size * 0.85, width).iter().enumerate() {
                let y = top + k as f32 * size * 1.35;
                if y > m.max().y - size * 0.6 {
                    break;
                }
                shapes.text(
                    Vec2::new(m.min.x + pad + shapes.text_width(size * 0.85, line) * 0.5, y),
                    size * 0.85,
                    line,
                    rgba(NOTE_INK, 1.0),
                );
            }
        }
    }
}

/// The mark of an entity that slept through the last step.
fn zz(shapes: &mut Shapes, at: Vec2, size: f32) {
    shapes.text(at, size, "zz", rgba(NOTE_INK, 0.9));
}

fn to_screen(a: &Areas, p: Pos) -> Vec2 {
    a.origin + Vec2::new(p.x, p.y) * a.scale
}

/// Row `k` of the menu, below the title row.
fn row_rect(a: &Areas, k: usize) -> Rect {
    let m = a.menu;
    Rect::new(
        Vec2::new(m.min.x + a.row * 0.15, m.min.y + a.row * (k as f32 + 1.0)),
        Vec2::new(m.size.x - a.row * 0.3, a.row),
    )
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
