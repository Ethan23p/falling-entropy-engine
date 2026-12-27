//! The implementation zoo (`?demo`): it steps through every concept of the v4 board and shows each
//! one, drawn from `v4`'s own data and functions, so what is agreed on here is what runs.
//!
//! Two pieces, and nothing outside them: a viewport with the subject, and one floating panel (on
//! the right; along the bottom in portrait) holding the menu of concepts, the details, and the
//! slider through the phases. Nothing in the viewport is interactive.

mod exhibits;

use std::cell::{Cell, RefCell};

use engine::glam::Vec2;
use engine::{Input, Screen, Shapes, rgba};
use v4::{Feedback, Field, Kind, Lattice, Mode, Packet, Physics, Pos, STEPS, Universe};

use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE};
use crate::view::Rect;
use exhibits::{Item, MENU, RATE, SECONDS, Stage, build, entry, is_subject};

const DENSITY: u32 = 0x4fbf7a;
const CELL: u32 = 0xf0a848;
const PULL: u32 = 0x58a6ff;
const VELOCITY: u32 = 0xd58cff;
const BLOCKED: u32 = 0xff5a4f;
/// How wide a packet is drawn, in cell separations. No rule reads it.
const WIDE: f32 = 0.3;
/// How much longer than a phase's move a velocity is drawn.
const LONGER: f32 = 2.0;

/// What an exhibit draws of its universe, besides its own overlay.
#[derive(Clone, Copy, PartialEq)]
struct Layers {
    /// Every cell's local density, as a wash.
    density: bool,
    velocity: bool,
    /// Every packet's intention.
    intention: bool,
    /// The exhibit's cell, lit.
    cell: bool,
    badges: bool,
}

const PLAIN: Layers = Layers { density: false, velocity: false, intention: false, cell: false, badges: false };

fn layers(item: Item) -> Layers {
    use Item::*;
    match item {
        One | ManyColors | TwoColors | Hypothetical => Layers { density: true, ..PLAIN },
        Loss => Layers { intention: true, ..PLAIN },
        Gravity | Velocity => Layers { velocity: true, ..PLAIN },
        CellCached => Layers { cell: true, velocity: true, ..PLAIN },
        Cell | CellPosition | CellFields | BoundaryField | PositionField | GravityField => {
            Layers { cell: true, ..PLAIN }
        }
        CellPhase | CheckPhases => Layers { cell: true, badges: true, ..PLAIN },
        CellFeedback | Field | DensityField => Layers { cell: true, ..PLAIN },
        Update => Layers { cell: true, badges: true, velocity: true, ..PLAIN },
        LocalDensity => Layers { density: true, ..PLAIN },
        Feedback | Intention => Layers { density: true, intention: true, ..PLAIN },
        _ => PLAIN,
    }
}

pub struct Zoo {
    selected: Item,
    stage: Stage,
    notch: usize,
    time: f32,
    /// The part of a phase a play field has run past its frame.
    played: f32,
    menu_hits: RefCell<Vec<(Rect, Item)>>,
    menu: Scroll,
    details: Scroll,
    drag: Option<Drag>,
    /// Should the menu scroll to the selection?
    reveal: bool,
}

#[derive(Default)]
struct Scroll {
    at: f32,
    /// How tall the content was when last drawn.
    content: Cell<f32>,
}

impl Scroll {
    fn by(&mut self, d: f32, room: f32) {
        self.at = (self.at - d).clamp(0.0, (self.content.get() - room).max(0.0));
    }
}

#[derive(Clone, Copy)]
enum Drag {
    Slider,
    Menu(f32),
    Details(f32),
}

#[derive(Clone, Copy)]
pub struct Areas {
    panel: Rect,
    menu: Rect,
    details: Rect,
    slider: Rect,
    /// The panel's text size.
    size: f32,
    scale: f32,
    origin: Vec2,
}

impl Areas {
    fn px(&self, p: Pos) -> Vec2 {
        self.origin + Vec2::new(p.x, p.y) * self.scale
    }
}

/// The universe on show, where it is drawn, and its subject.
struct Shown<'a> {
    u: &'a Universe,
    offset: Pos,
    subject: Option<Packet>,
}

impl Default for Zoo {
    fn default() -> Self {
        let selected = Item::One;
        let stage = build(selected);
        Zoo {
            selected,
            notch: stage.opens,
            stage,
            time: 0.0,
            played: 0.0,
            menu_hits: RefCell::default(),
            menu: Scroll::default(),
            details: Scroll::default(),
            drag: None,
            reveal: false,
        }
    }
}

impl Zoo {
    /// Opens the zoo on the concept called `name`, and on a notch of its slider.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(&mut self, name: &str, notch: Option<usize>) {
        if let Some(e) = MENU.iter().find(|e| format!("{:?}", e.item).trim_end_matches('_').eq_ignore_ascii_case(name))
        {
            self.select(e.item);
            self.reveal = true;
        }
        if let Some(n) = notch {
            self.notch = n.min(self.stage.notches.len() - 1);
        }
    }

    fn select(&mut self, item: Item) {
        self.selected = item;
        self.stage = build(item);
        self.notch = self.stage.opens;
        self.details.at = 0.0;
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        // A play field runs by itself, except while its slider is held.
        if self.stage.live && !matches!(self.drag, Some(Drag::Slider)) {
            self.played += dt * RATE;
            let n = self.stage.notches.len();
            let phases = self.played as usize;
            self.played -= phases as f32;
            self.notch = (self.notch + phases) % n;
        }
    }

    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.5);
        let full = Rect::new(Vec2::splat(g), s.size - Vec2::splat(2.0 * g));
        let portrait = s.size.y > s.size.x;
        let (panel, view) = if portrait {
            let h = full.size.y * 0.36;
            let top = full.max().y - h;
            (
                Rect::new(Vec2::new(g, top), Vec2::new(full.size.x, h)),
                Rect::new(full.min, Vec2::new(full.size.x, full.size.y - h - g)),
            )
        } else {
            let w = (full.size.x * 0.3).clamp(s.em(15.0).min(full.size.x * 0.5), s.em(26.0));
            let left = full.max().x - w;
            (
                Rect::new(Vec2::new(left, g), Vec2::new(w, full.size.y)),
                Rect::new(full.min, Vec2::new(full.size.x - w - g, full.size.y)),
            )
        };
        let size = s.em(0.95).min(panel.size.x / 17.0);
        let slider_h = size * 3.4;
        let body = Vec2::new(panel.size.x, panel.size.y - slider_h);
        let (menu, details, slider) = if portrait {
            let w = body.x * 0.4;
            (
                Rect::new(panel.min, Vec2::new(w, body.y)),
                Rect::new(panel.min + Vec2::new(w, 0.0), Vec2::new(body.x - w, body.y)),
                Rect::new(panel.min + Vec2::new(0.0, body.y), Vec2::new(body.x, slider_h)),
            )
        } else {
            let h = body.y * 0.46;
            (
                Rect::new(panel.min, Vec2::new(body.x, h)),
                Rect::new(panel.min + Vec2::new(0.0, h), Vec2::new(body.x, body.y - h)),
                Rect::new(panel.min + Vec2::new(0.0, body.y), Vec2::new(body.x, slider_h)),
            )
        };
        let room = 0.35;
        let (lo, hi) = (self.stage.least, self.stage.most);
        let span = Vec2::new(hi.x - lo.x + 2.0 * room, hi.y - lo.y + 2.0 * room);
        let scale = (view.size.x / span.x).min(view.size.y / span.y);
        let mid = Vec2::new(lo.x + hi.x, lo.y + hi.y) * 0.5;
        Areas { panel, menu, details, slider, size, scale, origin: view.center() - mid * scale }
    }

    /// Brings the selection into the menu's view after `open`.
    pub fn arrange(&mut self, a: &Areas) {
        if std::mem::take(&mut self.reveal) {
            let row = MENU.iter().position(|e| e.item == self.selected).unwrap_or(0) as f32 * a.size * 1.75;
            let room = (MENU.len() as f32 * a.size * 1.75 + a.size * 0.8 - a.menu.size.y).max(0.0);
            self.menu.at = (row - a.menu.size.y * 0.4).clamp(0.0, room);
        }
    }

    pub fn input(&mut self, input: Input, a: &Areas) {
        match input {
            Input::Tap(p) if a.slider.contains(p) => self.slide(p.x, a),
            Input::Tap(p) if a.menu.contains(p) => {
                let hit = self.menu_hits.borrow().iter().find(|h| h.0.contains(p)).map(|h| h.1);
                if let Some(item) = hit {
                    self.select(item);
                }
            }
            Input::DragStart(p) if a.slider.contains(p) => {
                self.drag = Some(Drag::Slider);
                self.slide(p.x, a);
            }
            Input::DragStart(p) if a.menu.contains(p) => self.drag = Some(Drag::Menu(p.y)),
            Input::DragStart(p) if a.details.contains(p) => self.drag = Some(Drag::Details(p.y)),
            Input::Drag(p) => match self.drag {
                Some(Drag::Slider) => self.slide(p.x, a),
                Some(Drag::Menu(y)) => {
                    self.menu.by(p.y - y, a.menu.size.y);
                    self.drag = Some(Drag::Menu(p.y));
                }
                Some(Drag::Details(y)) => {
                    self.details.by(p.y - y, a.details.size.y);
                    self.drag = Some(Drag::Details(p.y));
                }
                None => {}
            },
            Input::DragEnd(_) => self.drag = None,
            _ => {}
        }
    }

    /// The slider's width: the panel's, short of the engine's config button in the corner.
    fn slider_width(&self, a: &Areas) -> f32 {
        a.slider.size.x - a.size * 3.2
    }

    /// Where the slider's notches lie, left to right.
    fn notch_x(&self, k: usize, a: &Areas) -> f32 {
        let n = self.stage.notches.len();
        a.slider.min.x + self.slider_width(a) * (k as f32 + 0.5) / n as f32
    }

    fn slide(&mut self, x: f32, a: &Areas) {
        let near = |k: &usize| (self.notch_x(*k, a) - x).abs();
        self.notch = (0..self.stage.notches.len()).min_by(|i, j| near(i).total_cmp(&near(j))).unwrap_or(0);
    }

    fn shown(&self) -> impl Iterator<Item = Shown<'_>> {
        self.stage.panes.iter().map(|p| {
            let u = &p.frames[self.notch.min(p.frames.len() - 1)];
            Shown { u, offset: p.offset, subject: u.packets().find(|p| is_subject(p)).copied() }
        })
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        match self.selected {
            Item::Lattice_ => self.draw_lattices(shapes, a),
            Item::Modes => self.draw_modes(shapes, a),
            _ => {
                for (shown, pane) in self.shown().zip(&self.stage.panes) {
                    self.draw_universe(shapes, a, &shown);
                    self.draw_exhibit(shapes, a, &shown);
                    if !pane.caption.is_empty() {
                        let (least, most) = shown.u.physics.space.bounds();
                        let at = a.px(Pos::new((least.x + most.x) * 0.5, least.y) + pane.offset);
                        let size = a.scale * 0.2;
                        shapes.text(at - Vec2::new(0.0, size * 1.1), size, pane.caption, rgba(INK, 0.9));
                    }
                }
            }
        }
        // The panel floats over whatever reaches under it.
        self.draw_panel(shapes, a, s);
    }

    // The viewport.

    fn draw_universe(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let l = layers(self.selected);
        let k = a.scale;
        let u = w.u;
        let (least, most) = u.physics.space.bounds();
        let at = |p: Pos| a.px(p + w.offset);
        let lit = self.selected == Item::Shape;
        let field = shapes.rect((at(least) + at(most)) * 0.5, at(most) - at(least), rgba(SURFACE, 0.75));
        field
            .outline(k * if lit { 0.05 } else { 0.02 }, rgba(if lit { overlay::pulse(self.time) } else { MUTED }, 0.9));

        if l.density {
            self.draw_density(shapes, a, w);
        }
        for (i, c) in u.cells.iter().enumerate() {
            let subject = l.cell && i == self.stage.cell;
            if subject {
                cell_fill(shapes, u, at(c.position), k * 0.98, overlay::mix(SURFACE, CELL, 0.22));
            }
        }
        for c in &u.cells {
            cell_outline(shapes, u, at(c.position), k, k * 0.012, rgba(MUTED, 0.35));
            shapes.circle(at(c.position), k * 0.025, rgba(MUTED, 0.7));
        }
        if l.cell {
            hex_outline(shapes, at(u.cells[self.stage.cell].position), k, k * 0.035, rgba(CELL, 1.0));
        }
        if self.stage.live {
            // Where they just were, fading out.
            let pane = self.stage.panes.iter().find(|p| p.offset == w.offset);
            for back in 1..=5 {
                let then = self.notch.checked_sub(back * 3);
                for p in pane.zip(then).iter().flat_map(|(pane, then)| pane.frames[*then].packets()) {
                    self.draw_packet(shapes, a, w.offset, p, 0.2 - back as f32 * 0.03);
                }
            }
        }
        // The subject on top.
        for p in u.packets().filter(|p| !is_subject(p)).chain(&w.subject) {
            self.draw_packet(shapes, a, w.offset, p, 1.0);
        }
        if l.intention {
            for p in u.packets() {
                let to = at(u.resolve(p).intention);
                dashed(shapes, at(p.position), to, k * 0.015, rgba(p.colour, 0.9));
                ring(shapes, to, k * WIDE * 0.5, rgba(p.colour, 0.9), k * 0.015);
            }
        }
        if l.velocity {
            for p in u.packets().filter(|p| p.velocity.length() > 1e-4) {
                overlay::arrow(
                    shapes,
                    at(p.position),
                    at(p.position + p.velocity * LONGER),
                    k * 0.03,
                    rgba(VELOCITY, 1.0),
                );
            }
        }
        if l.badges {
            for c in &u.cells {
                let text = if self.selected == Item::CellPhase {
                    c.phase.to_string()
                } else {
                    format!("{}.{}", c.phase, c.step)
                };
                overlay::badge(shapes, at(c.position) - Vec2::new(0.0, k * 0.3), &text, k * 0.17, None);
            }
        }
    }

    fn draw_packet(&self, shapes: &mut Shapes, a: &Areas, offset: Pos, p: &Packet, alpha: f32) {
        let k = a.scale;
        let subject = is_subject(p);
        let disc = shapes.circle(a.px(p.position + offset), k * WIDE * 0.5, rgba(p.colour, 0.8 * alpha));
        disc.outline(k * if subject { 0.035 } else { 0.015 }, rgba(if subject { INK } else { BACKDROP }, alpha));
    }

    /// The local density as a wash of dots.
    fn draw_density(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        self.draw_wash(shapes, a, w, DENSITY, |p| w.u.local_density(p) / exhibits::PINK * 0.6);
    }

    /// Shades the play field by `strength`, 0 to 1.
    fn draw_wash(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, color: u32, strength: impl Fn(Pos) -> f32) {
        let (least, most) = w.u.physics.space.bounds();
        let (nx, ny) = (((most.x - least.x) / 0.1).round().max(1.0), ((most.y - least.y) / 0.1).round().max(1.0));
        let step = Pos::new((most.x - least.x) / nx, (most.y - least.y) / ny);
        for iy in 0..ny as i32 {
            for ix in 0..nx as i32 {
                let p = least + Pos::new((ix as f32 + 0.5) * step.x, (iy as f32 + 0.5) * step.y);
                let alpha = strength(p).clamp(0.0, 1.0) * 0.75;
                if alpha > 0.01 {
                    shapes.rect(a.px(p + w.offset), Vec2::new(step.x, step.y) * a.scale, rgba(color, alpha));
                }
            }
        }
    }

    /// The loss the packet's cells tell it of, over the places it weighs up: brightest at the least.
    fn draw_loss(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, p: &Packet) {
        let feedback: Vec<&Feedback> = w.u.feedback_for(p).into_iter().map(|(_, f)| f).collect();
        let least = p.loss(w.u.resolve(p).intention, &feedback);
        self.draw_wash(shapes, a, w, PULL, |q| {
            if q.distance(p.position) > 1.0 { 0.0 } else { 1.0 - (p.loss(q, &feedback) - least) / 1.2 }
        });
        for q in w.u.packets().filter(|q| !is_subject(q)).chain([p]) {
            self.draw_packet(shapes, a, w.offset, q, 1.0);
        }
    }

    /// The exhibit's own overlay.
    fn draw_exhibit(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        use Item::*;
        let k = a.scale;
        let u = w.u;
        let at = |p: Pos| a.px(p + w.offset);
        let i = self.stage.cell;
        let cell = &u.cells[i];
        let here = cell.position;
        let lit = overlay::pulse(self.time);
        match self.selected {
            One | ManyColors | TwoColors | Hypothetical | Mass => {
                for p in u.packets() {
                    // Packets on one spot hide each other, so the label counts them all.
                    let here = u.packets().filter(|q| q.position.distance(p.position) < 0.02);
                    let text = here.map(|q| num(q.mass)).collect::<Vec<_>>().join("+");
                    let size = fit(shapes, &text, k * 0.16, k * WIDE * 0.85);
                    shapes.text(at(p.position), size, &text, rgba(BACKDROP, 1.0));
                }
            }
            Loss => {
                if let Some(p) = &w.subject {
                    self.draw_loss(shapes, a, w, p);
                }
            }
            Vacuum => {
                for c in u.cells.iter().filter(|c| c.cached.is_empty()) {
                    for d in [-0.24f32, 0.0, 0.24] {
                        let (x, y) = (Pos::new(d - 0.17, 0.24), Pos::new(d + 0.17, -0.24));
                        overlay::line(shapes, at(c.position + x), at(c.position + y), k * 0.015, rgba(PULL, 0.45));
                    }
                    tag(shapes, at(c.position), "0", k * 0.17, DENSITY);
                }
            }
            Cell => {
                for n in u.physics.space.neighbours(i) {
                    overlay::line(shapes, at(here), at(u.cells[n].position), k * 0.015, rgba(CELL, 0.6));
                }
            }
            CellPosition => {
                let (r, c) = u.physics.space.place(i);
                dashed(shapes, at(Pos::new(here.x, u.physics.space.bounds().0.y)), at(here), k * 0.02, rgba(CELL, 0.8));
                dashed(shapes, at(Pos::new(0.0, here.y)), at(here), k * 0.02, rgba(CELL, 0.8));
                tag(shapes, at(here), &format!("row {r}, column {c}"), k * 0.17, CELL);
            }
            CellFields => {
                self.draw_fall(shapes, a, w, cell.density());
                for f in &cell.fields {
                    match f.kind {
                        Kind::Boundary => self.draw_linear(shapes, a, w, f, BLOCKED),
                        Kind::Gravity => self.draw_linear(shapes, a, w, f, PULL),
                        _ => {}
                    }
                }
            }
            CellCached => {
                for p in &cell.cached {
                    ring(shapes, at(p.position), k * 0.32, rgba(CELL, 1.0), k * 0.03);
                }
            }
            CellFeedback => {
                for f in &cell.feedback {
                    overlay::arrow(shapes, at(here), at(f.packet.position), k * 0.025, rgba(CELL, 0.9));
                }
            }
            CheckPhases => {
                let mine = (cell.phase, cell.step);
                for n in u.physics.space.neighbours(i) {
                    let behind = (u.cells[n].phase, u.cells[n].step) < mine;
                    let color = if behind { BLOCKED } else { DENSITY };
                    hex_outline(shapes, at(u.cells[n].position), k * 0.92, k * 0.03, rgba(color, 0.9));
                }
                let (text, ink) = if u.may_update(i) { ("update", DENSITY) } else { ("sleep", BLOCKED) };
                tag(shapes, at(here) + Vec2::new(0.0, k * 0.12), text, k * 0.24, ink);
            }
            Update => match self.notch {
                2 => {
                    for p in &cell.cached {
                        ring(shapes, at(p.position), k * 0.32, rgba(CELL, 1.0), k * 0.03);
                    }
                }
                3 => {
                    for f in &cell.feedback {
                        overlay::arrow(shapes, at(here), at(f.packet.position), k * 0.025, rgba(CELL, 0.9));
                    }
                }
                4 => self.draw_fall(shapes, a, w, cell.density()),
                1 => {
                    // Updated, but still in the cell that held them: where each one went.
                    for (p, m) in cell.cached.iter().zip(&cell.moved) {
                        self.draw_packet(shapes, a, w.offset, m, 0.6);
                        dashed(shapes, at(p.position), at(m.position), k * 0.025, rgba(INK, 0.9));
                    }
                }
                _ => {}
            },
            Field | DensityField => {
                let f = cell.density();
                self.draw_fall(shapes, a, w, f);
                for p in &cell.cached {
                    overlay::line(shapes, at(p.position), at(f.origin), k * 0.02, rgba(INK, 0.7));
                    if self.selected == DensityField {
                        tag(shapes, at(p.position), &num(p.mass), k * 0.16, INK);
                    }
                }
                cross(shapes, at(f.origin), k * 0.1, k * 0.035, rgba(INK, 1.0));
                // Read off the field, straight away from its origin.
                for n in 0..4 {
                    let p = f.origin + Pos::new(0.5 * n as f32, 0.0);
                    tag(shapes, at(p) - Vec2::new(0.0, k * 0.42), &num(f.at(p)), k * 0.16, DENSITY);
                }
            }
            BoundaryField | GravityField => {
                let (kind, color) =
                    if self.selected == BoundaryField { (Kind::Boundary, BLOCKED) } else { (Kind::Gravity, PULL) };
                let cells = if kind == Kind::Gravity { 0..u.cells.len() } else { i..i + 1 };
                for f in cells.flat_map(|i| &u.cells[i].fields).filter(|f| f.kind == kind) {
                    self.draw_linear(shapes, a, w, f, color);
                }
            }
            PositionField => {
                if let (Some(f), Some(p)) = (cell.fields.iter().find(|f| f.kind == Kind::Position), &w.subject) {
                    self.draw_square(shapes, at(f.origin), k, CELL);
                    let v = f.pair(p.position);
                    dashed(shapes, at(f.origin), at(f.origin + Pos::new(v.x, 0.0)), k * 0.03, rgba(lit, 1.0));
                    dashed(shapes, at(f.origin + Pos::new(v.x, 0.0)), at(p.position), k * 0.03, rgba(lit, 1.0));
                    tag(shapes, at(p.position) + Vec2::new(0.0, k * 0.38), &pair(v), k * 0.17, CELL);
                }
            }
            LocalDensity => {
                if let Some(p) = &w.subject {
                    for c in u.physics.space.locale(p.position) {
                        let f = u.cells[c].density();
                        if f.value > 0.0 {
                            cross(shapes, at(f.origin), k * 0.07, k * 0.025, rgba(INK, 1.0));
                        }
                        let mid = (at(f.origin) + at(p.position)) * 0.5;
                        overlay::line(shapes, at(f.origin), at(p.position), k * 0.025, rgba(DENSITY, 1.0));
                        tag(shapes, mid, &num(f.at(p.position)), k * 0.15, DENSITY);
                    }
                    ring(shapes, at(p.position), k * 0.3, rgba(lit, 1.0), k * 0.03);
                }
            }
            Feedback => {
                if let Some(p) = &w.subject {
                    for (c, _) in u.feedback_for(p) {
                        let from = u.cells[c].position;
                        hex_outline(shapes, at(from), k * 0.96, k * 0.025, rgba(CELL, 0.9));
                        dashed(shapes, at(from), at(p.position), k * 0.02, rgba(CELL, 0.8));
                    }
                }
            }
            Packet_ => {
                if let Some(p) = &w.subject {
                    ring(shapes, at(p.position), k * 0.36, rgba(lit, 1.0), k * 0.03);
                }
            }
            PacketPosition | PacketPhase => {
                if let Some(p) = &w.subject {
                    let locale = u.physics.space.locale(p.position);
                    for (n, &c) in locale.iter().enumerate() {
                        let next = locale[(n + 1) % 3];
                        overlay::line(
                            shapes,
                            at(u.cells[c].position),
                            at(u.cells[next].position),
                            k * 0.02,
                            rgba(CELL, 0.8),
                        );
                        if self.selected == PacketPhase {
                            overlay::badge(
                                shapes,
                                at(u.cells[c].position),
                                &u.cells[c].phase.to_string(),
                                k * 0.2,
                                None,
                            );
                        }
                    }
                    let text = if self.selected == PacketPhase { p.phase.to_string() } else { point(p.position) };
                    tag(shapes, at(p.position) + Vec2::new(0.0, k * 0.38), &text, k * 0.17, INK);
                }
            }
            _ => {}
        }
    }

    /// A radial field: strongest at its origin and falling away from it. It has no edge; the shade
    /// only shows where its value is above 0.
    fn draw_fall(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, f: &Field) {
        if f.value <= 0.0 {
            return;
        }
        let at = a.px(f.origin + w.offset);
        let zero = a.scale * f.value / f.slope;
        // Rings read off the field itself, so the shade is its value.
        for n in (1..=16).rev() {
            let r = n as f32 / 16.0;
            shapes.circle(at, zero * r, rgba(DENSITY, 0.055));
        }
        // Packets over the shade, so it doesn't change their colours.
        for p in w.u.packets().filter(|p| !is_subject(p)).chain(&w.subject) {
            self.draw_packet(shapes, a, w.offset, p, 1.0);
        }
    }

    /// A linear field: bars across the way it rises, stronger where it is higher.
    fn draw_linear(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, f: &Field, color: u32) {
        let k = a.scale;
        let at = |p: Pos| a.px(p + w.offset);
        let across = Pos::new(-f.rises.y, f.rises.x);
        // From half a cell down it to its hard edge, or half a cell up.
        let up = if f.kind == Kind::Boundary { 1.0 - f.value } else { 0.4 };
        for n in 0..=5 {
            let t = up - n as f32 * 0.14;
            let p = f.origin + f.rises * t;
            let wide = 0.3;
            let line = if n == 0 { 0.05 } else { 0.022 };
            overlay::line(
                shapes,
                at(p - across * wide),
                at(p + across * wide),
                k * line,
                rgba(color, 1.0 - n as f32 * 0.16),
            );
        }
        overlay::arrow(
            shapes,
            at(f.origin + f.rises * (up - 0.6)),
            at(f.origin + f.rises * (up - 0.05)),
            k * 0.03,
            rgba(color, 0.9),
        );
    }

    fn draw_square(&self, shapes: &mut Shapes, at: Vec2, k: f32, color: u32) {
        shapes.rect(at, Vec2::splat(2.0 * k), rgba(color, 0.05)).outline(k * 0.015, rgba(color, 0.7));
        dashed(shapes, at - Vec2::new(k, 0.0), at + Vec2::new(k, 0.0), k * 0.012, rgba(color, 0.8));
        dashed(shapes, at - Vec2::new(0.0, k), at + Vec2::new(0.0, k), k * 0.012, rgba(color, 0.8));
    }

    fn draw_lattices(&self, shapes: &mut Shapes, a: &Areas) {
        let k = a.scale;
        let right = Pos::new(self.stage.most.x - 3.2, 0.0);
        for (lattice, offset, name) in
            [(Lattice::Aligned, Pos::default(), "aligned"), (Lattice::Offset, right, "offset")]
        {
            let spot = |r, c| lattice.spot(r, c) + offset;
            let hub = spot(1, 1);
            for r in 0..3 {
                for c in 0..3 {
                    let at = a.px(spot(r, c));
                    let mine = (r, c) == (1, 1);
                    let fill = overlay::mix(SURFACE, CELL, if mine { 0.35 } else { 0.05 });
                    if lattice == Lattice::Aligned {
                        shapes.rect(at, Vec2::splat(k * 0.97), rgba(fill, 1.0)).outline(k * 0.015, rgba(MUTED, 0.6));
                    } else {
                        hex_fill(shapes, at, k * 0.97, fill);
                        hex_outline(shapes, at, k, k * 0.015, rgba(MUTED, 0.6));
                    }
                }
            }
            for r in 0..3 {
                for c in 0..3 {
                    let far = spot(r, c).distance(hub);
                    shapes.circle(a.px(spot(r, c)), k * 0.05, rgba(INK, 0.9));
                    if far > 0.1 && far < 1.01 {
                        overlay::line(shapes, a.px(hub), a.px(spot(r, c)), k * 0.03, rgba(CELL, 1.0));
                    }
                }
            }
            shapes.text(a.px(Pos::new(hub.x, -0.72)), k * 0.24, name, rgba(INK, 1.0));
        }
    }

    /// The four modes, each a real field read at a few points.
    fn draw_modes(&self, shapes: &mut Shapes, a: &Areas) {
        let k = a.scale;
        let base = Field {
            kind: Kind::Density,
            mode: Mode::Uniform,
            value: 1.0,
            slope: 1.0,
            rises: Pos::default(),
            origin: Pos::default(),
        };
        let fields = [
            ("uniform", Field { slope: 0.0, ..base }),
            ("radial", Field { mode: Mode::Radial, ..base }),
            ("linear", Field { mode: Mode::Linear, value: 0.5, slope: 0.5, rises: Pos::new(0.0, -1.0), ..base }),
            ("2d", Field { mode: Mode::TwoD, value: 0.0, ..base }),
        ];
        for (n, (name, f)) in fields.into_iter().enumerate() {
            let hub = Pos::new((n % 2) as f32 * 2.8, (n / 2) as f32 * 3.1);
            let at = |p: Pos| a.px(hub + p);
            shapes.text(at(Pos::new(0.0, -1.35)), k * 0.24, name, rgba(INK, 1.0));
            // The field itself, read across its disc.
            let step = 0.1;
            for ix in -10..=10 {
                for iy in -10..=10 {
                    let p = Pos::new(ix as f32, iy as f32) * step;
                    if p.length() <= 1.0 {
                        let v = if f.mode == Mode::TwoD { (f.pair(p).x + 1.0) * 0.5 } else { f.at(p) };
                        shapes.rect(at(p), Vec2::splat(k * step), rgba(DENSITY, 0.05 + 0.5 * v.clamp(0.0, 1.0)));
                    }
                }
            }
            let spots: &[(f32, f32)] = match f.mode {
                Mode::Uniform => &[(0.0, 0.0), (0.6, 0.4), (-0.5, -0.5)],
                Mode::Radial => &[(0.0, 0.0), (0.5, 0.0), (0.0, 1.0), (-0.95, 1.1)],
                Mode::Linear => &[(0.0, -0.96), (0.0, 0.0), (0.0, 0.96)],
                Mode::TwoD => &[(0.0, 0.0), (0.6, -0.5), (-0.6, 0.5)],
            };
            for &(x, y) in spots {
                let p = Pos::new(x, y);
                let text = if f.mode == Mode::TwoD { pair(f.pair(p)) } else { num(f.at(p)) };
                shapes.circle(at(p), k * 0.04, rgba(INK, 1.0));
                tag(shapes, at(p) - Vec2::new(0.0, k * 0.17), &text, k * 0.15, DENSITY);
            }
        }
    }

    // The panel.

    fn draw_panel(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let p = a.panel;
        shapes.rounded_rect(p.center(), p.size, s.em(0.5), rgba(PANEL, 0.96)).outline(s.em(0.05), rgba(MUTED, 0.45));
        self.draw_menu(shapes, a);
        self.draw_details(shapes, a);
        self.draw_slider(shapes, a);
        let rule = rgba(MUTED, 0.3);
        let (d, l) = (a.details, a.slider);
        let pad = Vec2::new(a.size * 0.5, 0.0);
        overlay::line(shapes, l.min + pad, Vec2::new(l.max().x, l.min.y) - pad, 1.0, rule);
        if d.min.x > p.min.x {
            overlay::line(
                shapes,
                d.min + Vec2::new(0.0, a.size * 0.5),
                Vec2::new(d.min.x, d.max().y - a.size * 0.5),
                1.0,
                rule,
            );
        } else {
            overlay::line(shapes, d.min + pad, Vec2::new(d.max().x, d.min.y) - pad, 1.0, rule);
        }
    }

    fn draw_menu(&self, shapes: &mut Shapes, a: &Areas) {
        let size = a.size;
        let row = size * 1.75;
        let m = a.menu;
        let mut hits = self.menu_hits.borrow_mut();
        hits.clear();
        let mut y = m.min.y + size * 0.4 - self.menu.at;
        for e in MENU {
            let r = Rect::new(Vec2::new(m.min.x + size * 0.4, y), Vec2::new(m.size.x - size * 0.8, row));
            y += row;
            if r.min.y < m.min.y || r.max().y > m.max().y {
                continue;
            }
            let on = e.item == self.selected;
            if on {
                shapes
                    .rounded_rect(r.center(), r.size * Vec2::new(1.0, 0.92), size * 0.4, rgba(SURFACE, 1.0))
                    .outline(size * 0.08, rgba(CELL, 1.0));
            }
            let left = r.min.x + size * (0.5 + 0.9 * e.depth as f32);
            let ink = if on || e.depth == 0 { INK } else { overlay::mix(MUTED, INK, 0.4) };
            let text = fit(shapes, e.name, size, r.max().x - left - size * 0.3);
            label(shapes, Vec2::new(left, r.center().y), text, e.name, ink);
            hits.push((r, e.item));
        }
        self.menu.content.set(y + self.menu.at - m.min.y + size * 0.4);
        scroll_bar(shapes, m, &self.menu, size);
    }

    fn draw_details(&self, shapes: &mut Shapes, a: &Areas) {
        let d = a.details;
        let size = a.size;
        let (left, right) = (d.min.x + size * 0.8, d.max().x - size * 0.9);
        let mut y = d.min.y + size * 1.1 - self.details.at;
        let mut line = |shapes: &mut Shapes, x: f32, text: &str, size: f32, ink: u32| {
            if y - size * 0.6 >= d.min.y && y + size * 0.6 <= d.max().y {
                label(shapes, Vec2::new(x, y), size, text, ink);
            }
            y += size * 1.38;
        };
        let e = entry(self.selected);
        line(shapes, left, e.name, size * 1.15, INK);
        for text in wrap(shapes, e.note, size * 0.92, right - left) {
            line(shapes, left, &text, size * 0.92, NOTE_INK);
        }
        for (name, value) in self.rows() {
            line(shapes, left, &name, size * 0.8, MUTED);
            for text in wrap(shapes, &value, size * 0.95, right - left) {
                line(shapes, left, &text, size * 0.95, INK);
            }
        }
        self.details.content.set(y + self.details.at - d.min.y + size * 0.4);
        scroll_bar(shapes, d, &self.details, size);
    }

    fn draw_slider(&self, shapes: &mut Shapes, a: &Areas) {
        let n = self.stage.notches.len();
        if n < 2 {
            let text = "nothing here changes with the phase";
            let at = Vec2::new(a.slider.min.x + self.slider_width(a) * 0.5, a.slider.center().y);
            shapes.text(at, a.size * 0.85, text, rgba(MUTED, 1.0));
            return;
        }
        let y = a.slider.min.y + a.size * 1.15;
        if self.stage.live {
            let (from, to) = (Vec2::new(self.notch_x(0, a) + a.size, y), Vec2::new(self.notch_x(n - 1, a), y));
            let at = from.lerp(to, self.notch as f32 / (n - 1) as f32);
            overlay::line(shapes, from, to, a.size * 0.12, rgba(MUTED, 0.7));
            overlay::line(shapes, from, at, a.size * 0.2, rgba(CELL, 1.0));
            shapes.circle(at, a.size * 0.5, rgba(CELL, 1.0));
            let text = format!("{:.1} s, restarts at {SECONDS} s", self.notch as f32 / RATE);
            shapes.text(Vec2::new((from.x + to.x) * 0.5, y + a.size * 1.35), a.size * 0.85, &text, rgba(INK, 1.0));
            return;
        }
        overlay::line(
            shapes,
            Vec2::new(self.notch_x(0, a), y),
            Vec2::new(self.notch_x(n - 1, a), y),
            a.size * 0.12,
            rgba(MUTED, 0.7),
        );
        for (k, text) in self.stage.notches.iter().enumerate() {
            let on = k == self.notch;
            let at = Vec2::new(self.notch_x(k, a), y);
            let color = if on { CELL } else { MUTED };
            shapes
                .circle(at, a.size * if on { 0.55 } else { 0.32 }, rgba(if on { CELL } else { PANEL }, 1.0))
                .outline(a.size * 0.1, rgba(color, 1.0));
            let size = fit(shapes, text, a.size * 0.85, self.slider_width(a) / n as f32 - a.size * 0.3);
            shapes.text(at + Vec2::new(0.0, a.size * 1.35), size, text, rgba(if on { INK } else { MUTED }, 1.0));
        }
    }

    /// The details the viewport doesn't show: the numbers behind it, from the same data.
    fn rows(&self) -> Vec<(String, String)> {
        use Item::*;
        let mut out: Vec<(String, String)> = Vec::new();
        let mut row = |name: &str, value: String| out.push((name.to_string(), value));
        let shown: Vec<Shown> = self.shown().collect();
        let w = &shown[0];
        let u = w.u;
        let p = &u.physics;
        let cell = &u.cells[self.stage.cell];
        // Each pane's subject, by the pane's caption.
        let each = |row: &mut dyn FnMut(&str, String), f: &dyn Fn(&Shown, &Packet) -> String| {
            for (s, pane) in shown.iter().zip(&self.stage.panes) {
                if let Some(q) = &s.subject {
                    row(if pane.caption.is_empty() { "the outlined packet" } else { pane.caption }, f(s, q));
                }
            }
        };
        match self.selected {
            One => {
                for q in u.packets() {
                    let floor = p.space.bounds().1.y;
                    row("height above the floor", format!("{:.2} cells", floor - q.position.y));
                    row("speed", format!("{:.1} cells per second", q.velocity.length() * RATE));
                    row(
                        "not decided yet",
                        "whether a packet feels the density it makes itself; here it doesn't".into(),
                    );
                }
            }
            ManyColors | TwoColors | Hypothetical => {
                for (s, pane) in shown.iter().zip(&self.stage.panes) {
                    let mut all: Vec<&Packet> = s.u.packets().collect();
                    all.sort_by(|a, b| a.position.y.total_cmp(&b.position.y));
                    let order = all.iter().map(|p| color(p)).collect::<Vec<_>>().join(", ");
                    let title = if pane.caption.is_empty() { "now" } else { pane.caption };
                    row(&format!("{title}: top to bottom"), order);
                }
            }
            Loss => {
                row("loss", "local density + mass x gravity x height".into());
                each(&mut row, &|s, q| {
                    let feedback: Vec<&v4::Feedback> = s.u.feedback_for(q).into_iter().map(|(_, f)| f).collect();
                    let to = s.u.resolve(q).intention;
                    if to == q.position {
                        return "already at the least loss, so it stays".into();
                    }
                    let (here, there) = (q.loss_parts(q.position, &feedback), q.loss_parts(to, &feedback));
                    format!(
                        "density {} here, {} there; the drop gains {}",
                        num(here.0),
                        num(there.0),
                        num(here.1 - there.1)
                    )
                });
            }
            Physics_ => {
                row("gravity", num(p.gravity));
                row("pace", num(Physics::of(p.space).pace));
                row("drag, at a density of 1", num(p.drag));
                row("friction, deflecting off something", num(p.friction));
                row("contentment, the dead zone", num(p.contentment));
            }
            Lattice_ => {
                row("aligned", "4 cells one separation away, 4 more on the corners".into());
                row("offset", "6 cells, all one separation away".into());
            }
            Shape => row("this one", format!("{} columns by {} rows", p.space.columns, p.space.rows)),
            Gravity => {
                row("the one value", num(p.gravity));
                for q in u.packets() {
                    row(name(q), format!("moved {} down", num(q.velocity.y)));
                }
            }
            Vacuum => row(
                "cells of vacuum",
                format!("{} of {}", u.cells.iter().filter(|c| c.cached.is_empty()).count(), u.cells.len()),
            ),
            Cell => {
                row("phase", cell.phase.to_string());
                row("fields", cell.fields.len().to_string());
                row("cached packets", cell.cached.len().to_string());
                row("published feedback", format!("for {} packets", cell.feedback.len()));
            }
            CellPosition => row("position", point(cell.position)),
            CellPhase => row("phase", cell.phase.to_string()),
            CellFields => {
                for f in &cell.fields {
                    row(kind(f.kind), field_text(f));
                }
            }
            CellCached => {
                for q in &cell.cached {
                    row(name(q), format!("at {}", point(q.position)));
                }
            }
            CellFeedback => {
                for f in &cell.feedback {
                    let whose = if cell.cached.contains(&f.packet) { "cached here" } else { "cached by a neighbour" };
                    row(&format!("{}, {whose}", name(&f.packet)), feedback_text(f));
                }
            }
            CheckPhases => {
                row("this cell", format!("phase {}, step {}", cell.phase, cell.step));
                let mine = (cell.phase, cell.step);
                let behind =
                    p.space.neighbours(self.stage.cell).filter(|&n| (u.cells[n].phase, u.cells[n].step) < mine).count();
                row("neighbours behind it", behind.to_string());
            }
            Update => {
                let done = match self.notch {
                    0 => "nothing yet".to_string(),
                    k => format!("{:?}", STEPS[k - 1]).to_lowercase(),
                };
                row("just done", done);
                row("cached packets", cell.cached.len().to_string());
                row("feedback entries", cell.feedback.len().to_string());
                row("density", field_text(cell.density()));
            }
            Field | DensityField => {
                let f = cell.density();
                row("value", num(f.value));
                row("slope", format!("{} less per cell separation", num(f.slope)));
                row("origin", point(f.origin));
                row("mode", "radial".into());
                row("type", "density".into());
            }
            BoundaryField | GravityField | PositionField => {
                let want = match self.selected {
                    BoundaryField => Kind::Boundary,
                    GravityField => Kind::Gravity,
                    _ => Kind::Position,
                };
                for f in cell.fields.iter().filter(|f| f.kind == want) {
                    row(kind(f.kind), field_text(f));
                    if let (Kind::Position, Some(q)) = (want, &w.subject) {
                        row("at the outlined packet", pair(f.pair(q.position)));
                    }
                }
            }
            LocalDensity => {
                if let Some(q) = &w.subject {
                    let parts: Vec<String> =
                        p.space.locale(q.position).iter().map(|&c| num(u.cells[c].density().at(q.position))).collect();
                    row("at the ring", format!("({}) / 3 = {}", parts.join(" + "), num(u.local_density(q.position))));
                }
            }
            Feedback => {
                if let Some(q) = &w.subject {
                    for (n, (_, f)) in u.feedback_for(q).into_iter().enumerate() {
                        row(["nearest cell", "second", "third"][n], feedback_text(f));
                    }
                }
            }
            Packet_ => {
                if let Some(q) = &w.subject {
                    row("mass", num(q.mass));
                    row("position", point(q.position));
                    row("phase", q.phase.to_string());
                    row("velocity", pair(q.velocity));
                    row("intention", point(q.intention));
                }
            }
            PacketPosition => each(&mut row, &|_, q| point(q.position)),
            PacketPhase => each(&mut row, &|_, q| q.phase.to_string()),
            Velocity => each(&mut row, &|_, q| {
                let angle = (-q.velocity.y).atan2(q.velocity.x).to_degrees();
                format!("magnitude {}, directionality {angle:.0} degrees", num(q.velocity.length()))
            }),
            Mass => {
                for q in [exhibits::YELLOW, exhibits::CYAN, exhibits::PINK] {
                    let of = u.packets().filter(|p| p.mass == q).collect::<Vec<_>>();
                    row(of.first().map_or("", |p| name(p)), format!("{} of them", of.len()));
                }
            }
            Intention => each(&mut row, &|_, q| format!("from {} to {}", point(q.position), point(q.intention))),
            Colour => row("packets", format!("{}", u.packets().count())),
            Modes => {}
        }
        out
    }
}

fn name(p: &Packet) -> &'static str {
    match p.mass {
        exhibits::PINK => "pink (mass 4)",
        exhibits::CYAN => "cyan (mass 2)",
        exhibits::GREEN => "green (mass 3)",
        exhibits::VIOLET => "violet (mass 5)",
        _ => "yellow (mass 1)",
    }
}

fn color(p: &Packet) -> &'static str {
    name(p).split(' ').next().unwrap_or_default()
}

fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Density => "density",
        Kind::Gravity => "gravity",
        Kind::Boundary => "boundary",
        Kind::Position => "position",
    }
}

/// A number to at most three places, without trailing zeros.
fn num(v: f32) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn point(p: Pos) -> String {
    format!("({:.2}, {:.2})", p.x, p.y)
}

/// Two values, up being positive as it is on the board.
fn pair(p: Pos) -> String {
    format!("{}, {}", num((p.x * 100.0).round() / 100.0), num((-p.y * 100.0).round() / 100.0))
}

fn field_text(f: &Field) -> String {
    match f.mode {
        Mode::Uniform => format!("uniform, {}", num(f.value)),
        Mode::Radial => format!("radial, {} at {}", num(f.value), point(f.origin)),
        Mode::Linear => {
            let way = if f.rises.y < 0.0 {
                "up"
            } else if f.rises.y > 0.0 {
                "down"
            } else if f.rises.x < 0.0 {
                "left"
            } else {
                "right"
            };
            format!("linear, {} at the cell, rising {} per cell separation going {way}", num(f.value), num(f.slope))
        }
        Mode::TwoD => "2d, 0, 0 at the cell".into(),
    }
}

fn feedback_text(f: &Feedback) -> String {
    let density = f.fields.iter().find(|f| f.kind == Kind::Density).map_or(0.0, |d| d.at(f.packet.position).max(0.0));
    let walls = f.fields.iter().filter(|f| f.kind == Kind::Boundary).count();
    let walls = if walls > 0 { ", and a boundary" } else { "" };
    format!("density {} where it is, the one gravity{walls}", num(density))
}

// Drawing.

/// A hexagon's corner `k` around `c`; it is `scale` across its flat sides.
fn hex_corner(c: Vec2, scale: f32, k: usize) -> Vec2 {
    let angle = std::f32::consts::FRAC_PI_6 + k as f32 * std::f32::consts::FRAC_PI_3;
    c + Vec2::from_angle(angle) * (scale / 3f32.sqrt())
}

/// A filled hexagon: three opaque bands across it.
fn hex_fill(shapes: &mut Shapes, c: Vec2, scale: f32, color: u32) {
    let band = Vec2::new(scale, scale / 3f32.sqrt());
    for k in 0..3 {
        shapes.rect(c, band, rgba(color, 1.0)).rotate(k as f32 * std::f32::consts::FRAC_PI_3);
    }
}

fn cell_fill(shapes: &mut Shapes, u: &Universe, c: Vec2, scale: f32, color: u32) {
    match u.physics.space.lattice {
        Lattice::Aligned => {
            shapes.rect(c, Vec2::splat(scale), rgba(color, 1.0));
        }
        Lattice::Offset => hex_fill(shapes, c, scale, color),
    }
}

/// A cell's region: a square on the aligned lattice, a hexagon on the offset one.
fn cell_outline(shapes: &mut Shapes, u: &Universe, c: Vec2, scale: f32, width: f32, color: [f32; 4]) {
    match u.physics.space.lattice {
        Lattice::Aligned => {
            shapes.rect(c, Vec2::splat(scale), [color[0], color[1], color[2], 0.0]).outline(width, color);
        }
        Lattice::Offset => hex_outline(shapes, c, scale, width, color),
    }
}

fn hex_outline(shapes: &mut Shapes, c: Vec2, scale: f32, width: f32, color: [f32; 4]) {
    for k in 0..6 {
        overlay::line(shapes, hex_corner(c, scale, k), hex_corner(c, scale, k + 1), width, color);
    }
}

fn ring(shapes: &mut Shapes, at: Vec2, radius: f32, color: [f32; 4], width: f32) {
    let clear = [color[0], color[1], color[2], 0.0];
    shapes.circle(at, radius, clear).outline(width, color);
}

fn cross(shapes: &mut Shapes, at: Vec2, reach: f32, width: f32, color: [f32; 4]) {
    overlay::line(shapes, at - Vec2::splat(reach), at + Vec2::splat(reach), width, color);
    overlay::line(shapes, at + Vec2::new(-reach, reach), at + Vec2::new(reach, -reach), width, color);
}

fn dashed(shapes: &mut Shapes, a: Vec2, b: Vec2, width: f32, color: [f32; 4]) {
    let n = ((b - a).length() / (width * 4.0)).ceil().max(1.0);
    for k in 0..n as usize {
        let (t, w) = (k as f32 / n, 0.55 / n);
        overlay::line(shapes, a + (b - a) * t, a + (b - a) * (t + w), width, color);
    }
}

/// A chip of text centered on `at`.
fn tag(shapes: &mut Shapes, at: Vec2, text: &str, size: f32, color: u32) {
    let w = shapes.text_width(size, text) + size * 0.9;
    overlay::chip(shapes, at - Vec2::new(w * 0.5, 0.0), text, size, INK, Some(color));
}

/// Text starting at `left`.
fn label(shapes: &mut Shapes, left: Vec2, size: f32, text: &str, ink: u32) {
    let w = shapes.text_width(size, text);
    shapes.text(left + Vec2::new(w * 0.5, 0.0), size, text, rgba(ink, 1.0));
}

/// The size, up to `size`, at which `text` fits in `width`.
fn fit(shapes: &Shapes, text: &str, size: f32, width: f32) -> f32 {
    size * (width / shapes.text_width(size, text)).min(1.0)
}

fn wrap(shapes: &Shapes, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().expect("a line");
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if shapes.text_width(size, &longer) > width && !last.is_empty() {
            lines.push(word.to_string());
        } else {
            *last = longer;
        }
    }
    lines
}

fn scroll_bar(shapes: &mut Shapes, r: Rect, scroll: &Scroll, size: f32) {
    let content = scroll.content.get();
    if content > r.size.y {
        let track = r.size.y - size;
        let length = track * r.size.y / content;
        let y = r.min.y + size * 0.5 + (track - length) * scroll.at / (content - r.size.y);
        let x = r.max().x - size * 0.25;
        overlay::line(shapes, Vec2::new(x, y), Vec2::new(x, y + length), size * 0.18, rgba(MUTED, 0.7));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_exhibit_builds_and_reads_at_every_notch() {
        for e in MENU {
            let mut zoo = Zoo::default();
            zoo.select(e.item);
            for k in (0..zoo.stage.notches.len()).step_by(if zoo.stage.live { 60 } else { 1 }) {
                zoo.notch = k;
                assert!(zoo.shown().count() > 0);
                zoo.rows();
            }
        }
    }
}
