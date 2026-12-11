//! The v3 zoo (a mode of the doc's View, opened with `?demo`): the conceptual model's entities,
//! drawn straight from `v3`'s own data, so what the zoo shows is what the implementation holds.
//!
//! Primarily a viewport; secondarily a floating menu, the property tree: each entity with its
//! properties nested beneath it. An item toggles its overlay on every instance; a parent toggles
//! its children. Hovering an item (or tapping it, on a phone) pulses its overlays and shows its
//! note. Tapping a node selects it; the selected node's visual tags stand beside it.

use engine::glam::Vec2;
use engine::{Phase as PointerPhase, Pointer, Screen, Shapes, rgba};
use v3::{Arrangement, Physics, Pos, Sim};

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
}

/// The tree, in order: each item, its depth, its name (the doc's words), and the zoo's note on it.
const TREE: [(Item, u8, &str, &str); 11] = [
    (
        Item::Node,
        0,
        "Node",
        "Four nodes in offset rows: one node within the context of four. Tap a node to select it; its visual tags stand beside it.",
    ),
    (Item::NodePosition, 1, "position", "Static, global, constant: in node spacings, adjacent nodes one apart."),
    (Item::NodeColor, 1, "color", "Set per node, for demonstration: an overlay on the node."),
    (Item::NodePhase, 1, "phase", "A tiny badge on each node. Phases hold still until the update cycle arrives."),
    (Item::NodeFields, 1, "fields", "The fields this node carries, by pronounceable ID."),
    (
        Item::NodeParticles,
        1,
        "ID of particles in vicinity",
        "Observed at the start of the node's turn: the particles whose locale holds this node. Each draws its own line to the node.",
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
        "Indexed by ID and phase. Empty until the movement loop arrives: the node fills it when it resolves intentions.",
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
        "Placeholder: an effect here is a push (a vector), drawn as an arrow and tagged. Effects add across fields.",
    ),
    (Item::Particle, 0, "Particle", "Each particle as a blob in its colour. Its own properties are the next piece."),
];

const NODE_COLORS: [u32; 4] = [0xe06c75, 0x98c379, 0x61afef, 0xe5c07b];
const FIELD_COLORS: [u32; 4] = [0x4fc3b5, 0xa77bf3, 0xf2a65a, 0x6aa9ff];
/// How long a tapped item keeps pulsing, in seconds.
const FOCUS_TIME: f32 = 3.0;

pub struct Zoo3 {
    pub sim: Sim,
    pub selected: usize,
    shown: [bool; TREE.len()],
    hover: Option<Item>,
    /// The last tapped item, and when.
    focus: Option<(Item, f32)>,
    time: f32,
    /// The menu folded to its title row (tap the title to fold or unfold).
    folded: bool,
}

/// Where everything sits this frame.
#[derive(Clone, Copy)]
pub struct Areas {
    pub menu: Rect,
    pub view: Rect,
    /// Where the selected node's visual tags stand: beside the nodes, or below them in portrait.
    tags: Rect,
    row: f32,
    /// Sim units to pixels.
    scale: f32,
    origin: Vec2,
}

impl Default for Zoo3 {
    fn default() -> Self {
        Zoo3 {
            sim: scene(),
            selected: 0,
            shown: [true; TREE.len()],
            hover: None,
            focus: None,
            time: 0.0,
            folded: false,
        }
    }
}

/// Four nodes, several fields each, and a few particles, every node having observed its locals.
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
    for (i, &(x, y, dx, dy)) in [
        (0.2, 0.15, 0.05, 0.1),
        (0.85, 0.3, -0.1, 0.08),
        (1.2, 0.7, 0.02, 0.12),
        (0.55, 0.55, 0.12, 0.0),
        (1.45, 0.1, 0.0, 0.1),
    ]
    .iter()
    .enumerate()
    {
        let color = [0xdeb76e, 0x2a69c5, 0xdeb76e, 0x9aa6c8, 0x2a69c5][i];
        sim.add_particle(Pos::new(x, y), color, Pos::new(x + dx, y + dy));
    }
    for (i, phase) in [3, 2, 3, 3].into_iter().enumerate() {
        sim.nodes[i].phase = phase;
    }
    for p in &mut sim.particles {
        p.phase = 2;
    }
    for i in 0..sim.nodes.len() {
        sim.observe(i);
    }
    sim
}

fn index(item: Item) -> usize {
    TREE.iter().position(|t| t.0 == item).expect("item in tree")
}

impl Zoo3 {
    fn shown(&self, item: Item) -> bool {
        self.shown[index(item)]
    }

    /// The highlight for `item`'s overlays, if it's hovered or was just tapped.
    fn lit(&self, item: Item) -> Option<u32> {
        let focused = self.focus.is_some_and(|(f, at)| f == item && self.time - at < FOCUS_TIME);
        (self.hover == Some(item) || focused).then(|| overlay::pulse(self.time))
    }

    /// The item whose note the menu shows.
    fn noted(&self) -> Option<Item> {
        self.hover.or(self.focus.filter(|(_, at)| self.time - at < FOCUS_TIME * 2.0).map(|f| f.0))
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
    }

    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.75);
        let portrait = s.size.y > s.size.x;
        let row = if portrait { s.em(1.65) } else { s.em(1.9) };
        let w = if portrait { s.size.x - 2.0 * g } else { s.em(19.0).min(s.vw(42.0)) };
        let h = if self.folded {
            row * 1.2
        } else {
            row * (TREE.len() as f32 + 1.0) + s.em(if portrait { 3.2 } else { 5.0 })
        };
        let menu = Rect::new(Vec2::splat(g), Vec2::new(w, h));
        let view = if portrait {
            let top = menu.max().y + g;
            Rect::new(Vec2::new(g, top), Vec2::new(w, (s.size.y - top - s.em(4.5)).max(s.em(6.0))))
        } else {
            let left = menu.max().x + g;
            Rect::new(Vec2::new(left, g), Vec2::new(s.size.x - left - g, s.size.y - 2.0 * g))
        };
        // The nodes take one part of the view; the selected node's tags, the rest.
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
        Areas { menu, view, tags, row, scale, origin }
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas) {
        let title = Rect::new(a.menu.min, Vec2::new(a.menu.size.x, a.row));
        if title.contains(p) {
            self.folded = !self.folded;
            self.hover = None;
            return;
        }
        if let Some(item) = row_at(a, p).filter(|_| !self.folded) {
            self.toggle(item);
            self.focus = Some((item, self.time));
            return;
        }
        if a.view.contains(p)
            && let Some(i) = self.node_at(a, p)
        {
            self.selected = i;
        }
    }

    pub fn pointer(&mut self, p: Pointer, a: &Areas) {
        if p.phase == PointerPhase::Move {
            self.hover = row_at(a, p.pos).filter(|_| !self.folded);
        }
    }

    fn toggle(&mut self, item: Item) {
        let i = index(item);
        let on = !self.shown[i];
        self.shown[i] = on;
        let depth = TREE[i].1;
        if depth == 0 {
            // A parent carries its children.
            for t in TREE[i + 1..].iter().take_while(|t| t.1 > 0) {
                self.shown[index(t.0)] = on;
            }
        } else if on {
            // A child shown shows its parent.
            let parent = TREE[..i].iter().rposition(|t| t.1 == 0).expect("parent");
            self.shown[parent] = true;
        }
    }

    fn node_at(&self, a: &Areas, p: Vec2) -> Option<usize> {
        let reach = a.scale * 0.35;
        self.sim.nodes.iter().position(|n| to_screen(a, n.position).distance(p) < reach)
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_fields(shapes, a, s);
        self.draw_particles(shapes, a, s);
        self.draw_nodes(shapes, a, s);
        self.draw_tags(shapes, a, s);
        self.draw_menu(shapes, a, s);
    }

    fn draw_fields(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.shown(Item::Field) {
            return;
        }
        let lit = self.lit(Item::Field).or(self.lit(Item::FieldEffect));
        for n in &self.sim.nodes {
            let c = to_screen(a, n.position);
            for (k, f) in n.fields.iter().enumerate() {
                let color = FIELD_COLORS[k % FIELD_COLORS.len()];
                overlay::region(shapes, c, f.reach * a.scale, color, 0.32);
                if let Some(l) = lit {
                    shapes.circle(c, f.reach * a.scale, rgba(l, 0.0)).outline(s.em(0.08), rgba(l, 0.6));
                }
                if self.shown(Item::FieldEffect) {
                    // The effect's overlay: its push, as an arrow from the node, scaled up to be seen.
                    let push = Vec2::new(f.effect.push.x, f.effect.push.y) * 2.5 * a.scale;
                    let color = self.lit(Item::FieldEffect).unwrap_or(color);
                    overlay::arrow(shapes, c, c + push, s.em(0.12), rgba(color, 0.95));
                }
            }
        }
    }

    fn draw_particles(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let selected = &self.sim.nodes[self.selected];
        // Secondarily, a line from each particle in vicinity to the node, styled by the particle.
        if self.shown(Item::NodeParticles) {
            let lit = self.lit(Item::NodeParticles);
            for id in &selected.particles {
                if let Some(p) = self.sim.particle(*id) {
                    let color = lit.unwrap_or(p.color);
                    overlay::line(
                        shapes,
                        to_screen(a, p.position),
                        to_screen(a, selected.position),
                        s.em(0.07),
                        rgba(color, 0.7),
                    );
                }
            }
        }
        if !self.shown(Item::Particle) {
            return;
        }
        let lit = self.lit(Item::Particle);
        for p in &self.sim.particles {
            let blob = shapes.circle(to_screen(a, p.position), a.scale * 0.09, rgba(p.color, 0.95)).soft(s.em(0.15));
            if let Some(l) = lit {
                blob.outline(s.em(0.1), rgba(l, 1.0));
            }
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
            if i == self.selected {
                let ring = self.lit(Item::Node).unwrap_or(overlay::pulse(self.time));
                shapes.circle(c, s.em(1.0), rgba(ring, 0.0)).outline(s.em(0.12), rgba(ring, 0.9));
            }
            // The node itself: an immaterial point.
            shapes.circle(c, s.em(0.22), rgba(INK, 1.0));
            if self.shown(Item::NodePhase) {
                overlay::badge(
                    shapes,
                    c + Vec2::new(s.em(0.75), -s.em(0.75)),
                    &n.phase.to_string(),
                    s.em(0.8),
                    self.lit(Item::NodePhase),
                );
            }
        }
    }

    /// The selected node's visual tags, stacked beside it (on its left when the right is short of room).
    fn draw_tags(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.shown(Item::Node) {
            return;
        }
        let n = &self.sim.nodes[self.selected];
        let at = to_screen(a, n.position);
        let size = s.em(0.75);
        let name = |id: &v3::Id| id.name();
        let mut tags: Vec<(Item, &str, Vec<String>)> = Vec::new();
        if self.shown(Item::NodePosition) {
            tags.push((Item::NodePosition, "position", vec![format!("x {:.2}  y {:.2}", n.position.x, n.position.y)]));
        }
        if self.shown(Item::NodeFields) {
            tags.push((Item::NodeFields, "fields", n.fields.iter().map(|f| name(&f.id)).collect()));
        }
        if self.shown(Item::NodeParticles) {
            tags.push((Item::NodeParticles, "particles in vicinity", n.particles.iter().map(name).collect()));
        }
        if self.shown(Item::NodeIntentions) {
            let list = n
                .intentions
                .iter()
                .map(|i| format!("{}@{}: {:.2}, {:.2}", i.particle.name(), i.phase, i.target.x, i.target.y))
                .collect();
            tags.push((Item::NodeIntentions, "intentions", list));
        }
        if self.shown(Item::NodeFeedback) {
            let list = n.feedback.iter().map(|f| format!("{}@{}", f.particle.name(), f.phase)).collect();
            tags.push((Item::NodeFeedback, "feedback", list));
        }
        if self.shown(Item::Field) && self.shown(Item::FieldEffect) {
            for f in &n.fields {
                let label = format!("{} effect", f.id.name());
                tags.push((
                    Item::FieldEffect,
                    "",
                    vec![label, format!("push {:.2}, {:.2}", f.effect.push.x, f.effect.push.y)],
                ));
            }
        }
        let gap = size * 1.75;
        let t = a.tags;
        let rows: usize = tags.iter().map(|(_, _, items)| items.len().max(1)).sum::<usize>().min(24);
        let mut y = (t.center().y - gap * rows as f32 * 0.25).max(t.min.y + gap * 0.5);
        for (item, label, items) in &tags {
            let left = Vec2::new(t.min.x + s.em(0.5), y);
            let used = overlay::tag(shapes, at, left, t.max().x - s.em(0.5), label, items, size, self.lit(*item));
            y += gap * used as f32 + size * 0.5;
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
        for (k, &(item, depth, name, _)) in TREE.iter().enumerate() {
            let r = row_rect(a, k);
            let on = self.shown[k];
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
            let mark = shapes.circle(dot, s.em(0.3), rgba(if on { NOTE_INK } else { PANEL }, 1.0));
            mark.outline(s.em(0.06), rgba(if on { NOTE_INK } else { MUTED }, 1.0));
            let ink = if on { INK } else { MUTED };
            let tx = x + s.em(1.0);
            let text_size = if depth == 0 { size } else { size * 0.9 };
            let fits = fit_text(shapes, name, text_size, r.max().x - tx - pad * 0.5);
            shapes.text(
                Vec2::new(tx + shapes.text_width(text_size, &fits) * 0.5, r.center().y),
                text_size,
                &fits,
                rgba(ink, 1.0),
            );
        }
        // The note on the hovered or tapped item: the zoo's own words.
        if let Some(item) = self.noted() {
            let note = TREE[index(item)].3;
            let top = row_rect(a, TREE.len()).min.y + s.em(0.4);
            let width = m.size.x - 2.0 * pad;
            for (k, line) in wrap(shapes, note, size * 0.85, width).iter().enumerate() {
                let y = top + k as f32 * size * 1.35;
                if y > m.max().y - size {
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

fn to_screen(a: &Areas, p: Pos) -> Vec2 {
    a.origin + Vec2::new(p.x, p.y) * a.scale
}

/// Row `k` of the tree, below the title row.
fn row_rect(a: &Areas, k: usize) -> Rect {
    let m = a.menu;
    Rect::new(
        Vec2::new(m.min.x + a.row * 0.15, m.min.y + a.row * (k as f32 + 1.0)),
        Vec2::new(m.size.x - a.row * 0.3, a.row),
    )
}

fn row_at(a: &Areas, p: Vec2) -> Option<Item> {
    (0..TREE.len()).find(|&k| row_rect(a, k).contains(p)).map(|k| TREE[k].0)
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
