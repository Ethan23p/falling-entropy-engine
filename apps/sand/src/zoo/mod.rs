//! The implementation zoo (`?demo`): a pool of packets running every rule, and one small exhibit for
//! each of the rules, drawn from `v4`'s own data and functions, so what is agreed on here is what runs.
//!
//! Two pieces, and nothing outside them: a viewport with the subject, and one floating panel (on
//! the right; along the bottom in portrait) holding the menu, the details with their switches, and the
//! slider through the phases. Nothing in the viewport is interactive.

mod exhibits;
mod model;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Input, Screen, Shapes, rgba};
use v4::{
    Constraint, Feedback, Field, Kind, Laid, Lattice, Map, Mode, Obstruction, Outcome, Overlap, Packet, Pos, STEPS,
    Universe, overlaps,
};

use crate::ledger::Ledger;
use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE, hex_fill, hex_outline};
use crate::view::Rect;
use model::MODEL;

use exhibits::{
    Exhibit, Item, LAYER_NAMES, MENU, Picks, RATE, Stage, build, exhibit, is_subject, opening, view, was_poured,
};

const DENSITY: u32 = 0x4fbf7a;
pub const CELL: u32 = 0xf0a848;
pub const PULL: u32 = 0x58a6ff;
pub const VELOCITY: u32 = 0xd58cff;
pub const BLOCKED: u32 = 0xff5a4f;
/// How wide a packet is drawn, in cell separations. No rule reads it.
const WIDE: f32 = 0.3;
/// How many phases a universe still being run gets ahead per frame drawn.
const AHEAD: usize = 3;
/// How much longer than a phase's move a velocity is drawn.
const LONGER: f32 = 2.0;

/// What an exhibit draws of its universe, besides its own overlay.
#[derive(Clone, Copy, PartialEq)]
struct Layers {
    /// Every cell's density field, and gravity where there is any.
    fields: bool,
    /// The cells holding packets, lit.
    held: bool,
    velocity: bool,
    /// The exhibit's cell, lit.
    cell: bool,
    badges: bool,
}

const PLAIN: Layers = Layers { fields: false, held: false, velocity: false, cell: false, badges: false };

fn layers(item: Item) -> Layers {
    use Item::*;
    match item {
        CheckPhases => Layers { cell: true, badges: true, ..PLAIN },
        Update => Layers { cell: true, badges: true, velocity: true, ..PLAIN },
        Modes => PLAIN,
        Everything | Easing | OneRegion | Natives => PLAIN,
        Regions | IntoPool | Momentum | Resting | LedgerOne | LedgerThree | LedgerPool | Floorless | Slant => {
            Layers { held: true, ..PLAIN }
        }
        Tossed | OntoTwo | Beside | ToRest | Mask | OneMask | OneCone | OneMove => PLAIN,
        _ => Layers { held: true, fields: true, ..PLAIN },
    }
}

pub struct Zoo {
    selected: Item,
    /// What the dials of each view are on, once they've been turned.
    picks: HashMap<Item, Picks>,
    stage: Stage,
    notch: usize,
    time: f32,
    /// The part of a phase a play field has run past its frame.
    played: f32,
    menu_hits: RefCell<Vec<(Rect, Item)>>,
    switch_hits: RefCell<Vec<(Rect, Switch)>>,
    shades: RefCell<Shades>,
    menu: Scroll,
    details: Scroll,
    drag: Option<Drag>,
    /// Should the menu scroll to the selection?
    reveal: bool,
}

/// What a switch in the details changes.
#[derive(Clone, Copy)]
enum Switch {
    View(Item),
    /// Which of the view's dials, and to which option.
    Dial(usize, usize),
}

/// A density worked out already: of which view and phase, drawn where and how large, and what to draw.
type Shades = (Option<(Item, usize, Vec2, f32)>, Vec<(Vec2, Vec2, [f32; 4])>);

/// An option of a switch: its text, whether it is on, and what tapping it does.
type Choice = (&'static str, bool, Switch);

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
    /// Where the close-up is, if there is one, and the part of the viewport it has to itself.
    close: Rect,
    beside: Rect,
}

impl Areas {
    fn px(&self, p: Pos) -> Vec2 {
        self.origin + Vec2::new(p.x, p.y) * self.scale
    }
}

/// Where a packet's momentum came from and went, up to a phase.
#[derive(Clone, Copy, Default)]
struct Book {
    held: f32,
    moved: f32,
    turning: f32,
    /// What is still stored in its height above the floor.
    height: f32,
    /// How far it has moved down and up, in cells.
    down: f32,
    up: f32,
    /// Its velocity, downward, and what it arrived with before the boundary turned it.
    speed: f32,
    arrived: f32,
    /// The phase's own.
    last: Outcome,
    /// Turns energy, and momentum, into the units of the books.
    one: f32,
}

/// The universe on show, where it is drawn, and its subject.
struct Shown {
    u: Map,
    offset: Pos,
    subject: Option<Packet>,
}

impl Default for Zoo {
    fn default() -> Self {
        let (selected, picks) = (Item::OneMask, HashMap::new());
        let stage = build(selected, &opening(selected));
        Zoo {
            selected,
            picks,
            notch: stage.opens,
            stage,
            time: 0.0,
            played: 0.0,
            menu_hits: RefCell::default(),
            switch_hits: RefCell::default(),
            shades: RefCell::default(),
            menu: Scroll::default(),
            details: Scroll::default(),
            drag: None,
            reveal: true,
        }
    }
}

impl Zoo {
    /// Opens the zoo on the view called `name`, and on a notch of its slider. What follows the name is
    /// what its dials are on, a digit each: `Pool101`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(&mut self, name: &str, notch: Option<usize>) {
        let (name, picks) = name.split_at(name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len()));
        let views = || MENU.iter().flat_map(|e| e.views);
        if let Some(v) = views().find(|v| format!("{:?}", v.item).eq_ignore_ascii_case(name)) {
            let mut on = opening(v.item);
            for ((pick, dial), digit) in on.iter_mut().zip(v.dials).zip(picks.chars()) {
                *pick = digit.to_digit(10).map_or(dial.opens, |n| (n as usize).min(dial.options.len() - 1));
            }
            self.picks.insert(v.item, on);
            self.select(v.item);
            self.reveal = true;
        }
        if let Some(n) = notch {
            self.notch = n.min(self.stage.notches.len() - 1);
            self.stage.run_to(self.notch);
        }
    }

    /// What the dials of a view are on.
    fn picks(&self, item: Item) -> Picks {
        self.picks.get(&item).cloned().unwrap_or_else(|| opening(item))
    }

    fn select(&mut self, item: Item) {
        self.selected = item;
        self.stage = build(item, &self.picks(item));
        self.notch = self.stage.opens;
        self.details.at = 0.0;
        *self.shades.borrow_mut() = Shades::default();
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        // A little ahead of what is on show, so that a large universe never makes it wait.
        let ready = self.stage.panes[0].frames.len();
        self.stage.run_to(ready.max(self.notch) + AHEAD);
        // A play field runs by itself, except while its slider is held.
        if self.stage.live && !matches!(self.drag, Some(Drag::Slider)) {
            self.played += dt * self.stage.rate;
            let n = self.stage.notches.len();
            let phases = self.played as usize;
            self.played -= phases as f32;
            for _ in 0..phases {
                if self.stage.halts && self.overlapping(self.notch) {
                    break;
                }
                self.notch = (self.notch + 1) % n;
                self.stage.run_to(self.notch);
            }
        }
    }

    /// Whether any packets overlap in a frame.
    fn overlapping(&self, notch: usize) -> bool {
        self.stage.panes.iter().any(|p| !overlaps(p.frames[notch].packets(), WIDE).is_empty())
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
            let h = body.y * 0.56;
            (
                Rect::new(panel.min, Vec2::new(body.x, h)),
                Rect::new(panel.min + Vec2::new(0.0, h), Vec2::new(body.x, body.y - h)),
                Rect::new(panel.min + Vec2::new(0.0, body.y), Vec2::new(body.x, slider_h)),
            )
        };
        let (room, mut close) = (0.35, Rect::new(view.min, Vec2::ZERO));
        let mut kept = close;
        let (lo, hi) = (self.stage.least, self.stage.most);
        let span = Vec2::new(hi.x - lo.x + 2.0 * room, hi.y - lo.y + 2.0 * room);
        let mut view = view;
        if self.stage.close_up {
            // A square beside the scene or above it, whichever leaves both the most room.
            let (beside, above) = (view.size.x * 0.5, view.size.y * 0.52);
            let wide = beside.min(view.size.y - 3.0 * size);
            let tall = (above - 1.6 * size).min(view.size.x);
            if wide > tall {
                let min = Vec2::new(view.max().x - beside + (beside - wide) * 0.5, view.center().y - wide * 0.5);
                close = Rect::new(min, Vec2::splat(wide));
                view.size.x -= beside;
                kept = Rect::new(Vec2::new(view.max().x, 0.0), Vec2::new(beside + g, s.size.y));
            } else {
                close = Rect::new(Vec2::new(view.center().x - tall * 0.5, view.min.y), Vec2::splat(tall));
                kept = Rect::new(Vec2::ZERO, Vec2::new(view.max().x + g, view.min.y + above));
                view = Rect::new(view.min + Vec2::new(0.0, above), view.size - Vec2::new(0.0, above));
            }
        }
        let scale = (view.size.x / span.x).min(view.size.y / span.y);
        let mid = Vec2::new(lo.x + hi.x, lo.y + hi.y) * 0.5;
        Areas { panel, menu, details, slider, size, scale, origin: view.center() - mid * scale, close, beside: kept }
    }

    /// Brings the selection into the menu's view after `open`.
    pub fn arrange(&mut self, a: &Areas) {
        if std::mem::take(&mut self.reveal) {
            let rows = menu_rows();
            let on = exhibit(self.selected).name;
            let row = rows.iter().position(|r| r.2.is_some_and(|item| exhibit(item).name == on)).unwrap_or(0);
            let room = (rows.len() as f32 * a.size * ROW + a.size * 0.8 - a.menu.size.y).max(0.0);
            self.menu.at = (row as f32 * a.size * ROW - a.menu.size.y * 0.4).clamp(0.0, room);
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
            Input::Tap(p) if a.details.contains(p) => {
                let hit = self.switch_hits.borrow().iter().find(|h| h.0.contains(p)).map(|h| h.1);
                let item = match hit {
                    Some(Switch::View(item)) => item,
                    Some(Switch::Dial(which, to)) => {
                        let mut picks = self.picks(self.selected);
                        picks[which] = to;
                        self.picks.insert(self.selected, picks);
                        self.selected
                    }
                    None => return,
                };
                // The switches stay where they are under the finger.
                let at = self.details.at;
                self.select(item);
                self.details.at = at;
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
        self.stage.run_to(self.notch);
    }

    fn shown(&self) -> impl Iterator<Item = Shown> {
        self.stage.panes.iter().map(|p| {
            let u = p.frames[self.notch.min(p.frames.len() - 1)].map();
            let subject = u.packets().find(|p| is_subject(p)).copied();
            Shown { u, offset: p.offset, subject }
        })
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        match self.selected {
            Item::Modes => self.draw_modes(shapes, a),
            _ => {
                for (shown, pane) in self.shown().zip(&self.stage.panes) {
                    // These draw all there is to see of it themselves.
                    if !matches!(self.selected, Item::OneMask | Item::OneCone | Item::OneMove) {
                        self.draw_universe(shapes, a, &shown);
                    }
                    self.draw_exhibit(shapes, a, &shown);
                    if !pane.caption.is_empty() {
                        let (least, most) = shown.u.physics.space.extent();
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
        let u = &w.u;
        let at = |p: Pos| a.px(p + w.offset);
        for c in &u.cells {
            cell_fill(shapes, u, at(c.position), k, overlay::mix(BACKDROP, SURFACE, 0.75));
        }
        for (i, c) in u.cells.iter().enumerate() {
            let subject = l.cell && i == self.stage.cell;
            if subject {
                cell_fill(shapes, u, at(c.position), k * 0.98, overlay::mix(SURFACE, CELL, 0.22));
            }
        }
        if l.held {
            for c in u.cells.iter().filter(|c| !c.cached.is_empty()) {
                cell_fill(shapes, u, at(c.position), k * 0.98, overlay::mix(SURFACE, CELL, 0.13));
            }
        }
        if self.stage.flow {
            self.draw_flow(shapes, a, w);
        }
        for c in &u.cells {
            cell_outline(shapes, u, at(c.position), k, k * 0.012, rgba(MUTED, 0.35));
            shapes.circle(at(c.position), k * 0.025, rgba(MUTED, 0.7));
        }
        // The play field's edge: every side where a neighbour is missing.
        let half = if u.physics.space.lattice == Lattice::Offset { 0.5 / 3f32.sqrt() } else { 0.5 };
        for (i, c) in u.cells.iter().enumerate() {
            for out in u.physics.space.open_sides(i) {
                let (middle, along) = (c.position + out * 0.5, Pos::new(-out.y, out.x) * half);
                overlay::line(shapes, at(middle - along), at(middle + along), k * 0.035, rgba(MUTED, 0.9));
            }
        }
        // Its slate: shaded where it is fully dense, and the packets that make it.
        self.draw_slate(shapes, u, &at, k);
        // Any solid laid over it.
        let (least, most) = u.physics.space.extent();
        for (from, to) in u.solids.iter().flat_map(|s| s.sides(least, most)) {
            overlay::line(shapes, at(from), at(to), k * 0.05, rgba(BLOCKED, 0.9));
        }
        if l.cell {
            hex_outline(shapes, at(u.cells[self.stage.cell].position), k, k * 0.035, rgba(CELL, 1.0));
        }
        if l.fields {
            for c in &u.cells {
                self.draw_fall(shapes, a, w, c.density());
                if u.physics.constants.gravity > 0.0 {
                    let foot = at(c.position) + Vec2::new(k * 0.38, 0.0);
                    let reach = Vec2::new(0.0, k * 0.08);
                    overlay::arrow(shapes, foot - reach, foot + reach, k * 0.015, rgba(PULL, 0.7));
                }
            }
        }
        let cones = self.stage.follows;
        if self.stage.live && !cones {
            // Where they just were, fading out.
            let pane = self.stage.panes.iter().find(|p| p.offset == w.offset);
            for back in 1..=5 {
                let then = self.notch.checked_sub(back * 3);
                for p in pane.zip(then).iter().flat_map(|(pane, then)| pane.frames[*then].packets()) {
                    self.draw_packet(shapes, a, w.offset, &p, 0.2 - back as f32 * 0.03);
                }
            }
        }
        // The subject on top.
        for p in u.packets().filter(|p| !is_subject(p)).chain(&w.subject).filter(|_| !cones) {
            self.draw_packet(shapes, a, w.offset, p, 1.0);
        }
        if l.velocity {
            for p in u.packets().filter(|p| p.velocity().length() > 1e-4) {
                overlay::arrow(
                    shapes,
                    at(p.position),
                    at(p.position + p.velocity() * LONGER),
                    k * 0.03,
                    rgba(VELOCITY, 1.0),
                );
            }
        }
        if l.badges {
            for c in &u.cells {
                let text = format!("{}.{}", c.phase, c.step);
                overlay::badge(shapes, at(c.position) - Vec2::new(0.0, k * 0.3), &text, k * 0.17, None);
            }
        }
    }

    fn draw_packet(&self, shapes: &mut Shapes, a: &Areas, offset: Pos, p: &Packet, alpha: f32) {
        let k = a.scale;
        let subject = is_subject(p);
        let disc = shapes.circle(a.px(p.position + offset), k * WIDE * 0.5, rgba(p.colour, 0.8 * alpha));
        let bright = subject || was_poured(p);
        disc.outline(k * if bright { 0.035 } else { 0.015 }, rgba(if bright { INK } else { BACKDROP }, alpha));
    }

    /// How much momentum each cell's packets were passed lately, and which way it pushed them all together.
    fn draw_flow(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        const LASTS: usize = 20;
        let u = &w.u;
        let frames = &self.stage.panes[0].frames;
        let mut flow = vec![(0.0f32, Pos::default()); u.cells.len()];
        for then in &frames[(self.notch + 1).saturating_sub(LASTS)..=self.notch] {
            for (c, all) in then.cells.iter().zip(&mut flow) {
                for p in c.cached.iter().filter(|p| p.outcome.passed != Pos::default()) {
                    all.0 += p.outcome.passed.length();
                    all.1 += p.outcome.passed;
                }
            }
        }
        for (c, (much, _)) in u.cells.iter().zip(&flow).filter(|(_, (much, _))| *much > 0.0) {
            let bright = 0.8 * much / (much + 3.0);
            cell_fill(shapes, u, a.px(c.position + w.offset), a.scale * 0.98, overlay::mix(SURFACE, DENSITY, bright));
        }
        for (c, (_, way)) in u.cells.iter().zip(&flow).filter(|(_, (_, way))| way.length() > 0.02) {
            let half = way.unit() * (0.38 * way.length() / (way.length() + 0.15));
            let at = |p: Pos| a.px(p + w.offset);
            overlay::arrow(shapes, at(c.position - half), at(c.position + half), a.scale * 0.04, rgba(DENSITY, 0.9));
        }
    }

    /// Hatches where it is too dense for the outlined packet to go farther in.
    fn draw_too_dense(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let (least, most) = w.u.physics.space.extent();
        let limit = w.u.physics.constants.dense;
        let step = 0.12;
        let count = |d: f32| (d / step) as i32;
        for iy in 0..count(most.y - least.y) {
            for ix in 0..count(most.x - least.x) {
                let q = least + Pos::new(ix as f32 + 0.5, iy as f32 + 0.5) * step;
                if w.u.local_density(q) > limit {
                    let size = Vec2::new(a.scale * step * 0.8, a.scale * 0.015);
                    shapes.rect(a.px(q + w.offset), size, rgba(BLOCKED, 0.8)).rotate(-0.8);
                }
            }
        }
    }

    /// The cells with more mass than they have room for, its strays, and the ways picked by sense.
    fn draw_easing(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let k = a.scale;
        let at = |p: Pos| a.px(p + w.offset);
        let over: Vec<&v4::Placed> = w.u.cells.iter().filter(|c| too_much(c, &w.u.physics.constants)).collect();
        for c in &over {
            cell_fill(shapes, &w.u, at(c.position), k * 0.98, overlay::mix(SURFACE, BLOCKED, 0.2));
        }
        for c in &over {
            hex_outline(shapes, at(c.position), k * 0.98, k * 0.03, rgba(BLOCKED, 0.9));
        }
        for p in w.u.packets() {
            self.draw_packet(shapes, a, w.offset, p, 1.0);
        }
        for f in w.u.cells.iter().flat_map(|c| &c.feedback).filter(|f| wants_out(f)) {
            // Next to none for one just tagged, up to all of it.
            let bright = 0.25 + 0.75 * f.packet.score as f32 / v4::MOST_STRAY as f32;
            ring(shapes, at(f.packet.position), k * WIDE * 0.62, rgba(CELL, bright), k * 0.03);
        }
        let Some(pane) = self.stage.panes.iter().find(|p| p.offset == w.offset) else { return };
        let u = &pane.frames[self.notch];
        for (i, c) in u.cells.iter().enumerate() {
            let spot = u.physics.space.spot(i);
            for (n, p) in c.cached.iter().enumerate() {
                let path = p.path(&u.feedback_for(i, n), &u.physics.constants);
                if path.eased {
                    let way = (path.to - p.position).unit() * 0.42;
                    overlay::arrow(
                        shapes,
                        at(spot + p.position),
                        at(spot + p.position + way),
                        k * 0.035,
                        rgba(INK, 1.0),
                    );
                }
            }
        }
    }

    /// How saturated every place is, by everything together: red from where no packet gets farther in.
    fn draw_saturation(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        const STEP: f32 = 0.06;
        let u = &self.stage.panes[0].frames[self.notch];
        let (least, most) = u.physics.space.extent();
        let count = |d: f32| (d / STEP) as i32;
        for (x, y) in (0..count(most.y - least.y)).flat_map(|y| (0..count(most.x - least.x)).map(move |x| (x, y))) {
            let q = least + Pos::new(x as f32 + 0.5, y as f32 + 0.5) * STEP;
            let full = u.saturation(q);
            if full > 0.0 {
                let ink = if full >= 1.0 { rgba(BLOCKED, 0.6) } else { rgba(DENSITY, 0.6 * full) };
                shapes.rect(a.px(q + w.offset), Vec2::splat(a.scale * STEP), ink);
            }
        }
    }

    /// Everywhere the subject has been.
    fn draw_path(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some(pane) = self.stage.panes.iter().find(|p| p.offset == w.offset) else { return };
        for u in pane.frames[..=self.notch].iter().step_by(4) {
            for p in u.packets().filter(is_subject) {
                shapes.circle(a.px(p.position + w.offset), a.scale * 0.03, rgba(p.colour, 0.55));
            }
        }
    }

    /// Slate, shaded where it is fully dense, and the static packets that make it.
    fn draw_slate(&self, shapes: &mut Shapes, u: &v4::Map, at: &impl Fn(Pos) -> Vec2, k: f32) {
        if u.slate.is_empty() {
            return;
        }
        const STEP: f32 = 0.08;
        let (least, most) = u.physics.space.extent();
        let blur = u.physics.constants.blur;
        let (wide, tall) = (((most.x - least.x) / STEP) as usize, ((most.y - least.y) / STEP) as usize);
        for y in 0..tall {
            for x in 0..wide {
                let p = least + Pos::new(x as f32 + 0.5, y as f32 + 0.5) * STEP;
                let dense: f32 = u.slate.iter().map(|q| (1.0 - q.distance(p) / blur).max(0.0)).sum();
                if dense > 0.0 {
                    let shade = if dense >= 1.0 { 0.7 } else { 0.3 * dense };
                    shapes.circle(at(p), k * STEP * 0.6, rgba(crate::field::SLATE, shade));
                }
            }
        }
        for p in &u.slate {
            shapes.circle(at(*p), k * 0.02, rgba(MUTED, 0.9));
        }
    }

    /// Where the packet was last stopped, for a while after, fading out.
    fn draw_stopped(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        const LASTS: usize = 24;
        let Some(pane) = self.stage.panes.iter().find(|p| p.offset == w.offset) else { return };
        for back in 0..LASTS.min(self.notch + 1) {
            let then = pane.frames[self.notch - back].map();
            let stopped: Vec<Constraint> = then
                .cells
                .iter()
                .flat_map(|c| c.cached.iter().zip(&c.stopped))
                .filter(|(p, _)| is_subject(p))
                .flat_map(|(_, s)| s.clone())
                .collect();
            if !stopped.is_empty() {
                self.draw_constraints(shapes, a, w, &stopped, 1.0 - back as f32 / LASTS as f32);
                return;
            }
        }
    }

    /// What each packet left with the field it bounced off, there, and what each packet was then
    /// passed, for a while after.
    fn draw_passing(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        // As long to the eye, whatever the speed.
        let lasts = if self.selected == Item::Cradle { 50 } else { 12 };
        let k = a.scale;
        let Some(pane) = self.stage.panes.iter().find(|p| p.offset == w.offset) else { return };
        let long = |v: Pos| (v * 14.0).at_most(0.9);
        for back in (0..lasts.min(self.notch + 1)).rev() {
            let fade = 1.0 - back as f32 / lasts as f32;
            let then = &pane.frames[self.notch - back];
            // As published: a cell that caches a packet has no more use for its bounces.
            for p in then.map().cells.iter().flat_map(|c| &c.moved) {
                for b in p.bounces.iter().filter(|b| b.left.energy > 0.0) {
                    let to = a.px(p.position + long(b.left.push) + w.offset);
                    overlay::arrow(shapes, a.px(p.position + w.offset), to, k * 0.035, rgba(BLOCKED, fade));
                }
            }
            for p in then.packets() {
                if p.outcome.passed != Pos::default() {
                    let from = p.position + Pos::new(0.0, 0.3);
                    let to = from + long(p.outcome.passed);
                    overlay::arrow(shapes, a.px(from + w.offset), a.px(to + w.offset), k * 0.035, rgba(DENSITY, fade));
                }
            }
        }
    }

    /// The outlined packet and its frame: which cell caches it, where that is, and its number there.
    fn sight(&self, w: &Shown) -> Option<(&Universe, usize, Pos, usize)> {
        let pane = self.stage.panes.iter().find(|pane| pane.offset == w.offset)?;
        let u = &pane.frames[self.notch];
        let (i, n) =
            u.cells.iter().enumerate().find_map(|(i, c)| c.cached.iter().position(is_subject).map(|n| (i, n)))?;
        Some((u, i, u.physics.space.spot(i), n))
    }

    /// Hands `draw` how dense a place is, as far as anything read to update the outlined packet says: its cell
    /// reads itself and every neighbour. In the three cells whose masks it is given it is just as those tell it.
    /// Farther off, nothing.
    fn with_known(&self, w: &Shown, draw: impl FnOnce(&dyn Fn(Pos) -> Option<f32>)) {
        let Some((u, i, spot, n)) = self.sight(w).filter(|_| self.stage.follows) else { return };
        let (p, space) = (u.cells[i].cached[n], &u.physics.space);
        let feedback = u.feedback_for(i, n);
        let laid = p.laid(&feedback, &u.physics.constants);
        let reads: Vec<usize> = laid.cells().iter().map(|way| space.region(spot + *way)).collect();
        let next: Vec<usize> = space.neighbours(i).collect();
        draw(&|q: Pos| {
            let c = space.region(q);
            if !space.holds(c, q) {
                None
            } else if reads.contains(&c) {
                Some(laid.saturation(q - spot))
            } else {
                next.contains(&c).then(|| u.saturation(q))
            }
        });
    }

    /// What the outlined packet and its cell know of the density around: worked out once for each phase.
    fn draw_density(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let mut kept = self.shades.borrow_mut();
        let key = (self.selected, self.notch, a.origin, a.scale);
        if kept.0 != Some(key) {
            let mut fresh = Vec::new();
            if let Some(p) = &w.subject {
                // No farther than the cells next to its own reach.
                let keep = |center, size, ink| fresh.push((center, size, ink));
                self.with_known(w, |known| {
                    let near = |q: Pos| known(p.position + q).map(shade);
                    shade_in(a.px(p.position), a.scale, Pos::new(2.1, 2.1), 220.0, near, keep);
                });
            }
            *kept = (Some(key), fresh);
        }
        for (center, size, ink) in &kept.1 {
            shapes.rect(*center, *size, *ink);
        }
    }

    /// Where the density of a cell with several packets is centered: at their center of mass.
    fn draw_centers(&self, shapes: &mut Shapes, w: &Shown, px: impl Fn(Pos) -> Vec2, size: f32) {
        if !self.stage.follows {
            return;
        }
        let u = &w.u;
        for (i, c) in u.cells.iter().enumerate().filter(|(_, c)| c.cached.len() > 1) {
            let at = px(c.density().origin + u.physics.space.spot(i));
            for way in [Vec2::new(size, 0.0), Vec2::new(0.0, size)] {
                overlay::line(shapes, at - way, at + way, size * 0.35, rgba(INK, 0.95));
            }
        }
    }

    /// The outlined packet's cone over what its cells tell it, and if `picks`, the way it picks and how far it gets.
    /// Drawn around `at`, `scale` pixels to a cell.
    fn draw_choice(&self, shapes: &mut Shapes, at: Vec2, scale: f32, w: &Shown, size: f32, picks: bool) {
        let Some((u, i, _, n)) = self.sight(w) else { return };
        let (p, constants) = (u.cells[i].cached[n], &u.physics.constants);
        let feedback = u.feedback_for(i, n);
        let laid = p.laid(&feedback, constants);
        draw_cone(shapes, (at, scale, size), &p, p.impulse, constants, Some(&laid));
        if !picks {
            return;
        }
        self.draw_way(shapes, at, scale, &p, &p.path(&feedback, constants), size);
    }

    /// Where a packet picked to go, what it runs into on the way, and where it gets to.
    fn draw_way(&self, shapes: &mut Shapes, at: Vec2, scale: f32, p: &Packet, path: &v4::Path, size: f32) {
        let px = |q: Pos| at + Vec2::new(q.x - p.position.x, q.y - p.position.y) * scale;
        let end = path.stopped.first().map(|c| c.point);
        let ink = rgba(INK, 0.95);
        if let Some(end) = end {
            dashed(shapes, px(end), px(path.picked), size * 0.12, rgba(INK, 0.6));
        }
        overlay::line(shapes, at, px(end.unwrap_or(path.to)), size * 0.16, ink);
        overlay::line(shapes, px(end.unwrap_or(path.to)), px(path.to), size * 0.16, ink);
        ring(shapes, px(path.picked), size * 0.5, ink, size * 0.14);
        if let Some(end) = end {
            shapes.circle(px(end), size * 0.4, rgba(BLOCKED, 1.0)).outline(size * 0.12, ink);
        }
    }

    /// The mask of the outlined packet, a layer at a time, in the order it is worked out: as far as its cell reads.
    fn draw_layers(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let (p, constants) = (u.cells[i].cached[n], &u.physics.constants);
        let (k, at) = (a.scale, a.px(p.position + spot + w.offset));
        let first = LAYER_NAMES[self.notch];
        // Every place in its cell and the ones next to that.
        const REACH: f32 = 1.7;
        self.with_known(w, |known| {
            let ink = |q: Pos| {
                let (color, much) = shade(known(p.position + spot + q)?);
                Some(match first {
                    "cone" => return None,
                    // Fuller the less it costs to go there.
                    "gravity" => (PULL, 0.28 + 0.22 * q.dot(p.impulse.unit()) / REACH),
                    // 1 or 0: whether it can be there at all.
                    "mask" | "pick" if color == BLOCKED => (BLOCKED, 0.55),
                    "mask" | "pick" => (INK, 0.25),
                    _ => (color, much),
                })
            };
            shade_in(at, k, Pos::new(REACH, REACH), 700.0, ink, |center, size, ink| {
                shapes.rect(center, size, ink);
            });
        });
        for c in std::iter::once(i).chain(u.physics.space.neighbours(i)) {
            hex_outline(shapes, a.px(u.physics.space.spot(c) + w.offset), k * 0.98, k * 0.01, rgba(MUTED, 0.9));
        }
        for q in u.packets().filter(|q| !is_subject(q)) {
            self.draw_other(shapes, a.px(q.position + w.offset), k * 0.05, &q);
        }
        self.draw_centers(shapes, w, |q| a.px(q + w.offset), k * 0.035);
        match first {
            "cone" => draw_cone(shapes, (at, k, k * 0.06), &p, Pos::default(), constants, None),
            "mask" | "pick" => self.draw_choice(shapes, at, k, w, k * 0.06, first == "pick"),
            "after" => {
                if let Some(then) = self.stage.panes[0].frames[0].packets().find(is_subject) {
                    dashed(shapes, a.px(then.position + w.offset), at, k * 0.012, rgba(INK, 0.8));
                }
                let to = p.position + spot + p.velocity();
                overlay::arrow(shapes, at, a.px(to + w.offset), k * 0.02, rgba(VELOCITY, 1.0));
            }
            _ => draw_cone(shapes, (at, k, k * 0.06), &p, p.impulse, constants, None),
        }
        self.draw_outlined(shapes, at, k * 0.04, &p);
    }

    fn draw_other(&self, shapes: &mut Shapes, at: Vec2, radius: f32, p: &Packet) {
        shapes.circle(at, radius, rgba(p.colour, 1.0)).outline(radius * 0.25, rgba(BACKDROP, 1.0));
    }

    fn draw_outlined(&self, shapes: &mut Shapes, at: Vec2, radius: f32, p: &Packet) {
        shapes.circle(at, radius, rgba(p.colour, 1.0)).outline(radius * 0.3, rgba(INK, 1.0));
    }

    /// The outlined packet close up, zoomed in until its cone fills a good part of the view.
    fn draw_close_up(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let p = u.cells[i].cached[n];
        let frames = &self.stage.panes[0].frames;
        // As far as its cone reaches these few phases, so that a turn doesn't make it jump.
        let near = &frames[self.notch.saturating_sub(1)..(self.notch + 2).min(frames.len())];
        let reaches = near.iter().filter_map(|u| u.packets().find(is_subject).map(|q| (q, u.physics.constants)));
        let reaches = reaches.map(|(q, constants)| {
            let (heading, reach) = q.cone_with(q.impulse, &constants);
            heading.distance(q.position) + reach
        });
        let far = reaches.fold(1e-4, f32::max);
        let (r, half) = (a.close, a.close.size.x * 0.5);
        let times = (0.75 * half / (far * a.scale)).log2().floor().exp2().max(1.0);
        let (at, scale, size) = (r.center(), a.scale * times, half * 0.09);
        let px = |q: Pos| at + Vec2::new(q.x - p.position.x - spot.x, q.y - p.position.y - spot.y) * scale;
        shapes.rect(a.beside.center(), a.beside.size, rgba(BACKDROP, 1.0));
        shapes.rect(at, r.size, rgba(overlay::mix(BACKDROP, SURFACE, 0.75), 1.0));
        shapes.clip = Some((r.min, r.max()));
        let reach = half / scale;
        self.with_known(w, |known| {
            sheet(shapes, at, scale, Pos::new(reach, reach), |q| known(p.position + spot + q).map(shade));
        });
        for c in 0..u.cells.len() {
            let c = u.physics.space.spot(c);
            if c.distance(p.position + spot) < 2.0 * reach + 1.0 {
                hex_outline(shapes, px(c), scale, half * 0.008, rgba(MUTED, 0.6));
            }
        }
        for q in u.packets().filter(|q| !is_subject(q)) {
            self.draw_other(shapes, px(q.position), size * 0.7, &q);
        }
        self.draw_centers(shapes, w, px, size * 0.7);
        self.draw_choice(shapes, at, scale, w, size, true);
        self.draw_outlined(shapes, at, size * 0.5, &p);
        shapes.clip = None;
        let clear = [0.0; 4];
        shapes.rect(at, r.size, clear).outline(half * 0.012, rgba(INK, 0.6));
        let under = Vec2::new(at.x, r.max().y + a.size * 0.8);
        let text = format!("{} times as close", num((times * 10.0).round() / 10.0));
        shapes.text(under, a.size * 0.85, &text, rgba(INK, 0.9));
    }

    /// The outlined packet's region up close: how far every way is open and what that is worth, the rays the
    /// packet casts, and the one it picks.
    fn draw_region(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        const WAYS: usize = 720;
        let Some((u, i, spot, n)) = self.sight(w) else { return };
        let (p, constants) = (u.cells[i].cached[n], &u.physics.constants);
        let (r, half) = (a.close, a.close.size.x * 0.5);
        let (at, size) = (r.center(), half * 0.09);
        self.draw_outlined(shapes, a.px(spot + p.position + w.offset), a.scale * WIDE * 0.5, &p);
        shapes.rect(a.beside.center(), a.beside.size, rgba(BACKDROP, 1.0));
        shapes.rect(at, r.size, rgba(overlay::mix(BACKDROP, SURFACE, 0.75), 1.0));
        shapes.clip = Some((r.min, r.max()));
        let feedback = u.feedback_for(i, n);
        let region = p.region(&feedback, constants);
        let text = match &region {
            Some(region) => {
                let scale = 0.8 * half / region.reach().max(1e-6);
                let px = |q: Pos| at + Vec2::new(q.x - p.position.x, q.y - p.position.y) * scale;
                let rays = region.rays();
                let of_ray = |way: Pos| {
                    let to = region.cast(way);
                    ((to - p.position).length(), region.worth(to))
                };
                // How far the way is open all around, and what it is worth, finer than the sheet shows.
                let around: Vec<(f32, f32)> = (0..WAYS)
                    .map(|k| (k as f32 * std::f32::consts::TAU / WAYS as f32).sin_cos())
                    .map(|(sin, cos)| of_ray(Pos::new(cos, sin)))
                    .collect();
                let most = around.iter().map(|r| r.1).fold(f32::NEG_INFINITY, f32::max);
                sheet(shapes, at, scale, Pos::new(half / scale, half / scale), |q| {
                    let turn = q.y.atan2(q.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                    let (open, worth) = around[(turn * WAYS as f32).round() as usize % WAYS];
                    (q.length() <= open).then(|| (VELOCITY, 0.08 + 0.6 * (worth - most).exp().min(1.0)))
                });
                let likeliest = rays.iter().map(|r| r.chance).fold(1e-6, f32::max);
                for r in &rays {
                    let much = (r.chance / likeliest).sqrt();
                    overlay::line(shapes, at, px(r.to), size * (0.04 + 0.1 * much), rgba(INK, 0.25 + 0.65 * much));
                    shapes.circle(px(r.to), size * (0.08 + 0.2 * much), rgba(INK, 0.9));
                }
                let picked = p.path(&feedback, constants).picked;
                ring(shapes, px(picked), size * 0.75, rgba(CELL, 1.0), size * 0.16);
                format!("{} times as close", (scale / a.scale).round())
            }
            None => "room here, or at rest: nothing to weigh".to_string(),
        };
        self.draw_outlined(shapes, at, size * 0.6, &p);
        shapes.clip = None;
        shapes.rect(at, r.size, [0.0; 4]).outline(half * 0.012, rgba(INK, 0.6));
        let under = Vec2::new(at.x, r.max().y + a.size * 0.8);
        shapes.text(under, a.size * 0.85, &text, rgba(INK, 0.9));
    }

    /// How gravity pushes the packet, and what the boundary pushes back with, at one scale.
    fn draw_exchange(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        const LASTS: usize = 18;
        let Some(p) = &w.subject else { return };
        let k = a.scale;
        let at = |q: Pos| a.px(q + w.offset);
        let grant = p.mass * w.u.physics.constants.gravity;
        // A hard landing is far off the scale: it is drawn as long as there is room for.
        let long = |v: Pos| (v * (0.3 / grant)).at_most(1.4);
        let down = p.position + Pos::new(0.3, 0.0);
        overlay::arrow(shapes, at(down), at(down + Pos::new(0.0, 0.3)), k * 0.035, rgba(PULL, 1.0));
        let frames = &self.stage.panes[0].frames;
        for back in 0..LASTS.min(self.notch + 1) {
            let Some(then) = frames[self.notch - back].packets().next() else { return };
            if then.outcome.pushed != Pos::default() {
                let from = then.position - Pos::new(0.3, 0.0);
                let ink = rgba(BLOCKED, 1.0 - back as f32 / LASTS as f32);
                overlay::arrow(shapes, at(from), at(from + long(then.outcome.pushed)), k * 0.035, ink);
                return;
            }
        }
    }

    /// A packet at rest, drawn many times as far as it moves, and its velocity over the phases: gravity
    /// turns it down, what holds it up turns it back.
    fn draw_resting(&self, shapes: &mut Shapes, a: &Areas) {
        const TIMES: f32 = 400.0;
        let k = a.scale;
        let seen: Vec<Packet> = self.stage.panes[0].frames.iter().filter_map(|u| u.packets().next()).collect();
        let Some(p) = seen.get(self.notch) else { return };
        let grant = p.mass * self.stage.panes[0].frames[0].physics.constants.gravity;
        let line = |shapes: &mut Shapes, from: Pos, to: Pos, wide: f32, color: u32| {
            overlay::line(shapes, a.px(from), a.px(to), k * wide, rgba(color, 1.0));
        };

        // The packet, above where the floor stops it.
        let (across, floor) = (2.8, -0.1);
        let lowest = seen.iter().map(|q| q.position.y).fold(f32::MIN, f32::max);
        let place = |y: f32| Pos::new(across, floor + (y - lowest) * TIMES);
        line(shapes, Pos::new(across - 0.9, floor), Pos::new(across + 0.9, floor), 0.03, BLOCKED);
        let (is, means) = (place(p.position.y), place(p.intention.y));
        ring(shapes, a.px(means), k * 0.2, rgba(VELOCITY, 0.8), k * 0.02);
        shapes.circle(a.px(is), k * 0.2, rgba(p.colour & 0xff_ffff, 1.0)).outline(k * 0.03, rgba(INK, 1.0));
        let long = |v: f32| Pos::new(0.0, v / grant * 0.35);
        let gravity = is + Pos::new(0.45, 0.0);
        overlay::arrow(shapes, a.px(gravity), a.px(gravity + long(grant)), k * 0.045, rgba(PULL, 1.0));
        let up = p.outcome.pushed.y;
        if up < 0.0 {
            let from = is - Pos::new(0.45, 0.0);
            overlay::arrow(shapes, a.px(from), a.px(from + long(up)), k * 0.045, rgba(BLOCKED, 1.0));
        }
        label(shapes, a.px(Pos::new(across + 0.6, floor - 0.12)), k * 0.15, "gravity", PULL);
        label(shapes, a.px(Pos::new(across - 1.6, floor)), k * 0.15, "the floor", BLOCKED);
        if means.y > floor + 0.3 {
            label(shapes, a.px(means + Pos::new(0.3, 0.12)), k * 0.15, "where it means to be", VELOCITY);
        }

        // Its velocity: each phase gravity takes it down, and a push takes it back up.
        let (left, right, zero) = (1.0, 4.6, 2.5);
        let wide = (right - left) / seen.len() as f32;
        let tall = 0.7 / grant;
        label(shapes, a.px(Pos::new(left, zero - 0.85)), k * 0.16, "velocity", VELOCITY);
        label(shapes, a.px(Pos::new(left + 0.85, zero - 0.85)), k * 0.16, "up above the line, down below", MUTED);
        line(shapes, Pos::new(left, zero), Pos::new(right, zero), 0.012, MUTED);
        let leg = |shapes: &mut Shapes, from: Pos, to: Pos, color: [f32; 4]| {
            overlay::line(shapes, a.px(from), a.px(to), k * 0.035, color);
        };
        for (n, two) in seen.windows(2).enumerate() {
            let ink = if n < self.notch { 1.0 } else { 0.25 };
            let (then, now) = (&two[0], &two[1]);
            let (x, y) = (left + (n + 1) as f32 * wide, |v: f32| zero + v * tall);
            let met = now.momentum.y - now.outcome.pushed.y;
            leg(shapes, Pos::new(x - wide, y(then.momentum.y)), Pos::new(x, y(met)), rgba(PULL, ink));
            leg(shapes, Pos::new(x, y(met)), Pos::new(x, y(now.momentum.y)), rgba(BLOCKED, ink));
        }
    }

    /// The packet's energy over the whole run, level with the packet itself: what is stored in its
    /// height ends exactly where the packet is. Under it, its velocity.
    fn draw_books(&self, shapes: &mut Shapes, a: &Areas) {
        const EVERY: usize = 2;
        let k = a.scale;
        let all = self.books();
        let mut books = all.clone();
        // Up to a while after it comes to rest: nothing changes from there on.
        let moving = books.iter().rposition(|b| b.speed.abs() > 1.0).unwrap_or(0);
        books.truncate((moving * 5 / 4).max(EVERY));
        let Some(packet) = self.stage.panes[0].frames[self.notch].packets().next() else { return };
        let (left, right) = (1.0, 4.6);
        let x = |n: usize| left + (right - left) * n.min(books.len()) as f32 / books.len() as f32;
        let wide = k * (right - left) * EVERY as f32 / books.len() as f32;
        let ink = |n: usize| if n <= self.notch { 1.0 } else { 0.25 };
        let bar = |shapes: &mut Shapes, n: usize, from: f32, to: f32, color: u32| {
            let (p, q) = (a.px(Pos::new(x(n), from)), a.px(Pos::new(x(n), to)));
            let size = Vec2::new(wide * 1.08, (q.y - p.y).abs());
            shapes.rect((p + q) * 0.5 + Vec2::new(wide * 0.5, 0.0), size, rgba(color, ink(n)));
        };
        let title = |shapes: &mut Shapes, x: f32, y: f32, text: &str, color: u32| {
            label(shapes, a.px(Pos::new(x, y)), k * 0.16, text, color);
        };
        let line = |shapes: &mut Shapes, from: Pos, to: Pos, color: u32| {
            overlay::line(shapes, a.px(from), a.px(to), k * 0.015, rgba(color, 0.9));
        };

        // One cell of height is as much energy as gravity gives over it, so both share a scale.
        let floor = self.stage.panes[0].frames[0].physics.space.extent().1.y;
        for n in (0..books.len()).step_by(EVERY) {
            let b = &books[n];
            let mut y = floor;
            for (amount, color) in [(b.moved, CELL), (b.turning, BLOCKED), (b.held, VELOCITY), (b.height, PULL)] {
                bar(shapes, n, y, y - amount, color);
                y -= amount;
            }
        }
        let names = [("height", PULL), ("momentum", VELOCITY), ("drag", CELL), ("friction", BLOCKED)];
        for ((text, color), x) in names.into_iter().zip([left, left + 0.65, left + 1.65, left + 2.15]) {
            title(shapes, x, -0.3, text, color);
        }
        line(shapes, Pos::new(packet.position.x, packet.position.y), Pos::new(x(self.notch), packet.position.y), INK);

        // Its velocity: heading down below the line, heading up above it.
        let most = |f: &dyn Fn(&Book) -> f32| books.iter().map(f).fold(1e-6, f32::max);
        let (down, up) = (most(&|b| b.speed), most(&|b| -b.speed));
        let (top, foot) = (floor + 0.65, floor + 1.75);
        let tall = (foot - top) / (down + up);
        let zero = top + up * tall;
        title(shapes, left, top - 0.25, "velocity", VELOCITY);
        title(shapes, left + 0.85, top - 0.25, "up above the line, down below", MUTED);
        for n in (0..books.len()).step_by(EVERY) {
            bar(shapes, n, zero, zero + books[n].speed * tall, VELOCITY);
        }
        line(shapes, Pos::new(left, zero), Pos::new(right, zero), MUTED);

        for (from, to) in [(0.0, floor), (top, foot)] {
            line(shapes, Pos::new(x(self.notch), from), Pos::new(x(self.notch), to), INK);
        }
    }

    /// The packet's books so far, phase by phase. Energy is counted in what gravity gives it over one
    /// cell of falling, and velocity in what gravity adds to it in one phase.
    fn books(&self) -> Vec<Book> {
        let mut so_far = Book::default();
        let frames = &self.stage.panes[0].frames;
        let enter = |u: &v4::Universe| {
            let p = u.packets().next()?;
            let one = 1.0 / (p.mass * u.physics.constants.gravity);
            let o = p.outcome;
            so_far.held = p.held() * one;
            so_far.moved += o.moving * one;
            // What gravity grants it while it is held up has no height given for it, so it is taken off what friction took.
            let granted = o.entered - u.physics.constants.gravity * p.mass * o.covered.y;
            so_far.turning += (o.turning + o.dropped - granted) * one;
            so_far.height = u.physics.space.extent().1.y - p.position.y;
            so_far.down += o.covered.y.max(0.0);
            so_far.up += (-o.covered.y).max(0.0);
            so_far.speed = p.momentum.y * one;
            so_far.arrived = o.arrived.y * one;
            so_far.last = o;
            so_far.one = one;
            Some(so_far)
        };
        frames.iter().filter_map(enter).collect()
    }

    /// The energy of all its packets, over the last phases up to the one on show, as many as the exhibit counts.
    fn ledger(&self) -> Ledger {
        self.ledger_over((self.notch + 1).saturating_sub(self.stage.counts), self.notch)
    }

    /// The same from one phase to another, both included.
    fn ledger_over(&self, from: usize, to: usize) -> Ledger {
        let frames = &self.stage.panes[0].frames;
        let last = frames.len() - 1;
        // The throw counts in the first phase it moves something.
        let thrown = frames[0].packets().map(|p| p.held() as f64).sum();
        let mut ledger = Ledger { supernatural: if from <= 1 { thrown } else { 0.0 }, ..Ledger::default() };
        let frames = &frames[from.clamp(1, last.max(1)).min(last)..=to.min(last)];
        frames.iter().flat_map(|u| &u.cells).flat_map(|c| &c.cached).for_each(|p| ledger.add(&p.outcome));
        ledger
    }

    /// Each constraint's surface, and the direction in from there.
    fn draw_constraints(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, all: &[Constraint], alpha: f32) {
        let k = a.scale;
        let at = |q: Pos| a.px(q + w.offset);
        for c in all {
            let along = Pos::new(-c.toward.y, c.toward.x) * 0.35;
            overlay::line(shapes, at(c.point - along), at(c.point + along), k * 0.045, rgba(BLOCKED, alpha));
            overlay::arrow(shapes, at(c.point), at(c.point + c.toward * 0.35), k * 0.03, rgba(BLOCKED, alpha));
        }
    }

    /// The exhibit's own overlay.
    fn draw_exhibit(&self, shapes: &mut Shapes, a: &Areas, w: &Shown) {
        use Item::*;
        let k = a.scale;
        let u = &w.u;
        let at = |p: Pos| a.px(p + w.offset);
        let i = self.stage.cell;
        let cell = &u.cells[i];
        let here = cell.position;
        let lit = overlay::pulse(self.time);
        match self.selected {
            Density => {
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                }
                for c in u.cells.iter().filter(|c| !c.cached.is_empty()) {
                    let f = c.density();
                    for p in &c.cached {
                        overlay::line(shapes, at(p.position), at(f.origin), k * 0.02, rgba(INK, 0.7));
                    }
                    cross(shapes, at(f.origin), k * 0.09, k * 0.03, rgba(INK, 1.0));
                    let sum = c.cached.iter().map(|p| num(p.mass)).collect::<Vec<_>>().join(" + ");
                    let text = if c.cached.len() > 1 { format!("{sum} = {}", num(f.value)) } else { sum };
                    tag(shapes, at(c.position) - Vec2::new(0.0, k * 0.36), &text, k * 0.15, self::DENSITY);
                }
            }
            Local => {
                if let Some(p) = &w.subject {
                    for c in u.physics.space.locale(p.position) {
                        let f = u.cells[c].density();
                        overlay::line(shapes, at(f.origin), at(p.position), k * 0.025, rgba(DENSITY, 1.0));
                        cross(shapes, at(f.origin), k * 0.06, k * 0.02, rgba(INK, 1.0));
                    }
                    for c in u.physics.space.locale(p.position) {
                        let f = u.cells[c].density();
                        // Named at the cell, so the three never sit on one another.
                        let text = num1(f.at(p.position).max(0.0));
                        tag(shapes, at(u.cells[c].position) - Vec2::new(0.0, k * 0.3), &text, k * 0.17, DENSITY);
                    }
                    ring(shapes, at(p.position), k * 0.24, rgba(lit, 1.0), k * 0.03);
                }
            }
            Intend => {
                if let Some(p) = &w.subject {
                    let to = at(p.position + (p.intention - p.position) * 10.0);
                    dashed(shapes, at(p.position), to, k * 0.025, rgba(VELOCITY, 0.9));
                    ring(shapes, to, k * WIDE * 0.5, rgba(VELOCITY, 0.9), k * 0.02);
                }
            }
            Momentum => {
                self.draw_exchange(shapes, a, w);
                self.draw_books(shapes, a);
            }
            Resting => self.draw_resting(shapes, a),
            LedgerOne | LedgerThree | LedgerPool => {
                let (least, most) = u.physics.space.extent();
                // Beside a column, and under anything wider.
                let corner = match self.selected {
                    LedgerThree => Pos::new(most.x + 0.5, self.stage.least.y),
                    _ => Pos::new(least.x, most.y + 0.4),
                };
                let (min, max) = (a.px(corner), a.px(self.stage.most));
                let size = max - min;
                self.ledger().draw(shapes, min, Vec2::new(size.x, size.y * 0.76));
                // The same from the start to the end, a few phases at a time.
                const EVERY: usize = 6;
                let all = self.stage.notches.len();
                let run = self.stage.panes[0].frames.len();
                let each: Vec<Ledger> =
                    (1..run).step_by(EVERY).map(|n| self.ledger_over(n, (n + EVERY - 1).min(run - 1))).collect();
                let wide = size.x * run as f32 / all as f32;
                let strip = Vec2::new(wide, size.y * 0.17);
                let now = self.notch as f32 / run as f32;
                Ledger::draw_over_time(&each, now, shapes, min + Vec2::new(0.0, size.y * 0.83), strip);
            }
            Floorless | Slant => {
                self.draw_path(shapes, a, w);
                self.draw_stopped(shapes, a, w);
                if let Some(p) = &w.subject {
                    let to = p.position + p.velocity() * 8.0;
                    overlay::arrow(shapes, at(p.position), at(to), k * 0.04, rgba(VELOCITY, 1.0));
                }
            }
            Walls | Straight | Slate => self.draw_stopped(shapes, a, w),
            Everything => {
                self.draw_saturation(shapes, a, w);
                for q in u.packets() {
                    self.draw_packet(shapes, a, w.offset, q, 1.0);
                }
            }
            Easing => self.draw_easing(shapes, a, w),
            Natives => {
                let c = &u.physics.constants;
                let room = 3.0 * c.full * c.dense;
                for p in u.packets() {
                    let half = 0.5 * c.spacing * (p.mass / room).sqrt();
                    ring(shapes, a.px(p.position + w.offset), a.scale * half, rgba(CELL, 0.9), a.scale * 0.015);
                    self.draw_packet(shapes, a, w.offset, p, 0.5);
                }
            }
            OneRegion => {
                self.draw_easing(shapes, a, w);
                self.draw_region(shapes, a, w);
            }
            Passing | PassingFew => self.draw_passing(shapes, a, w),
            Cradle => {
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                }
                self.draw_passing(shapes, a, w);
            }
            Dense => {
                if w.subject.is_some() {
                    self.draw_too_dense(shapes, a, w);
                    for q in u.packets() {
                        self.draw_packet(shapes, a, w.offset, q, 1.0);
                    }
                    self.draw_stopped(shapes, a, w);
                }
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                }
            }
            Mask => self.draw_layers(shapes, a, w),
            OneMask => self.draw_mask(shapes, a, w),
            OneCone => self.draw_cones(shapes, a, w),
            OneMove => self.draw_move(shapes, a, w),
            Tossed | OntoTwo | Beside | ToRest => {
                self.draw_density(shapes, a, w);
                // The cells it reads.
                if let Some(p) = &w.subject {
                    for c in u.physics.space.locale(p.position) {
                        hex_outline(shapes, at(u.cells[c].position), k * 0.97, k * 0.018, rgba(DENSITY, 0.8));
                    }
                }
                self.draw_path(shapes, a, w);
                for p in u.packets().filter(|p| !is_subject(p)) {
                    self.draw_other(shapes, at(p.position), k * 0.08, p);
                }
                self.draw_centers(shapes, w, at, k * 0.05);
                if let Some(p) = &w.subject {
                    self.draw_choice(shapes, at(p.position), k, w, k * 0.05, true);
                    self.draw_outlined(shapes, at(p.position), k * 0.05, p);
                }
                self.draw_close_up(shapes, a, w);
            }
            Pull => {
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                }
            }
            Rest => {
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                    // A quarter of a cell for the weight of one of them.
                    let from = p.position + Pos::new(0.32, 0.0);
                    let long = p.outcome.bears * (0.25 / (p.mass * w.u.physics.constants.gravity));
                    if long != Pos::default() {
                        overlay::arrow(shapes, at(from), at(from + long), k * 0.035, rgba(PULL, 1.0));
                    }
                }
            }
            Pool | Pour | IntoPool | OneColumn | TwoColors | FiveColors | ThreeCells => {
                for p in u.packets() {
                    self.draw_mass(shapes, a, w, p);
                }
                // Here what counts is where the momentum goes, and not how near they get.
                let over = if self.selected == IntoPool { Vec::new() } else { overlapping(u) };
                for p in over.iter().flat_map(|o| &o.packets) {
                    ring(shapes, at(p.position), k * WIDE * 0.62, rgba(BLOCKED, 0.9), k * 0.03);
                }
            }
            CheckPhases => {
                let mine = (cell.phase, cell.step);
                for n in u.physics.space.neighbours(i) {
                    let behind = (u.cells[n].phase, u.cells[n].step) < mine;
                    let color = if behind { BLOCKED } else { DENSITY };
                    hex_outline(shapes, at(u.cells[n].position), k * 0.92, k * 0.03, rgba(color, 0.9));
                }
                let (text, ink) = if cell.ready { ("update", DENSITY) } else { ("sleep", BLOCKED) };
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
            _ => {}
        }
    }

    /// A packet's mass on it. Packets on one spot hide each other, so the label counts them all.
    fn draw_mass(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, p: &Packet) {
        let k = a.scale;
        let here = w.u.packets().filter(|q| q.position.distance(p.position) < 0.02);
        let text = here.map(|q| num(q.mass)).collect::<Vec<_>>().join("+");
        let size = fit(shapes, &text, k * 0.16, k * WIDE * 0.85);
        shapes.text(a.px(p.position + w.offset), size, &text, rgba(BACKDROP, 1.0));
    }

    /// A radial field: strongest at its origin and falling away from it. It has no edge; the shade
    /// only shows where its value is above 0.
    fn draw_fall(&self, shapes: &mut Shapes, a: &Areas, w: &Shown, f: &Field) {
        if f.value <= 0.0 {
            return;
        }
        let at = a.px(f.origin + w.offset);
        let zero = a.scale * f.value / f.slope;
        // Rings read off the field itself: the denser, the stronger.
        let strength = 0.03 + 0.012 * f.value.min(8.0);
        for n in (1..=8).rev() {
            shapes.circle(at, zero * n as f32 / 8.0, rgba(DENSITY, strength * 0.5));
        }
        ring(shapes, at, zero, rgba(DENSITY, 0.25), a.scale * 0.01);
        if !self.stage.live {
            // Packets over the shade, so it doesn't change their colours.
            for p in w.u.packets().filter(|p| !is_subject(p)).chain(&w.subject) {
                self.draw_packet(shapes, a, w.offset, p, 1.0);
            }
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
        let row = size * ROW;
        let m = a.menu;
        let mut hits = self.menu_hits.borrow_mut();
        hits.clear();
        let mut y = m.min.y + size * 0.4 - self.menu.at;
        for (deep, name, item) in menu_rows() {
            let r = Rect::new(Vec2::new(m.min.x + size * 0.4, y), Vec2::new(m.size.x - size * 0.8, row));
            y += row;
            if r.min.y < m.min.y || r.max().y > m.max().y {
                continue;
            }
            if item.is_some_and(|item| exhibit(item).name == exhibit(self.selected).name) {
                shapes
                    .rounded_rect(r.center(), r.size * Vec2::new(1.0, 0.92), size * 0.4, rgba(SURFACE, 1.0))
                    .outline(size * 0.08, rgba(CELL, 1.0));
            }
            let left = r.min.x + size * (0.5 + INDENT * deep as f32);
            let text = fit(shapes, name, size, r.max().x - left - size * 0.3);
            // What opens a picture stands out from what is only on the list.
            let ink = if item.is_some() { INK } else { overlay::mix(MUTED, INK, 0.25) };
            label(shapes, Vec2::new(left, r.center().y), text, name, ink);
            hits.extend(item.map(|item| (r, item)));
        }
        self.menu.content.set(y + self.menu.at - m.min.y + size * 0.4);
        scroll_bar(shapes, m, &self.menu, size);
    }

    /// The switches of the exhibit on show, its views and then its dials: a name, and each option with
    /// whether it is on.
    fn switches(&self) -> Vec<(&'static str, Vec<Choice>)> {
        let mut all = Vec::new();
        let views = exhibit(self.selected).views;
        if views.len() > 1 {
            all.push(("", views.iter().map(|v| (v.label, v.item == self.selected, Switch::View(v.item))).collect()));
        }
        let picks = self.picks(self.selected);
        for (which, dial) in view(self.selected).dials.iter().enumerate() {
            let options = dial.options.iter().enumerate();
            all.push((dial.name, options.map(|(k, o)| (o.0, picks[which] == k, Switch::Dial(which, k))).collect()));
        }
        all
    }

    /// What an exhibit of many packets says about overlaps: how many there are, and the nearest one.
    fn overlap_lines(&self) -> Option<(String, String)> {
        use Item::*;
        if !matches!(self.selected, Pool | Pour | TwoColors | FiveColors | ThreeCells) {
            return None;
        }
        let all: Vec<Overlap> = self.shown().flat_map(|s| overlapping(&s.u)).collect();
        let Some(nearest) = all.iter().min_by(|a, b| a.distance.total_cmp(&b.distance)) else {
            return Some(("no packets overlap".into(), String::new()));
        };
        let count = if all.len() == 1 { "1 overlap".into() } else { format!("{} overlaps, the nearest:", all.len()) };
        Some((count, nearest.to_string()))
    }

    fn draw_details(&self, shapes: &mut Shapes, a: &Areas) {
        let d = a.details;
        let size = a.size;
        let (left, right) = (d.min.x + size * 0.8, d.max().x - size * 0.9);
        let mut y = d.min.y + size * 1.1 - self.details.at;
        let line = |shapes: &mut Shapes, y: &mut f32, text: &str, size: f32, ink: u32| {
            if *y - size * 0.6 >= d.min.y && *y + size * 0.6 <= d.max().y {
                label(shapes, Vec2::new(left, *y), size, text, ink);
            }
            *y += size * 1.38;
        };
        let name = exhibit(self.selected).name;
        let title = fit(shapes, name, size * 1.15, right - left);
        line(shapes, &mut y, name, title, INK);
        for text in wrap(shapes, view(self.selected).note, size * 0.92, right - left) {
            line(shapes, &mut y, &text, size * 0.92, NOTE_INK);
        }
        if let Some((count, nearest)) = self.overlap_lines() {
            // Always two lines, so that the dials below stay where they are.
            y += size * 0.3;
            line(shapes, &mut y, &count, size * 0.92, if nearest.is_empty() { MUTED } else { BLOCKED });
            let small = fit(shapes, &nearest, size * 0.92, right - left);
            line(shapes, &mut y, &nearest, small, INK);
        }
        let mut hits = self.switch_hits.borrow_mut();
        hits.clear();
        for (name, options) in self.switches() {
            y += size * 0.3;
            if !name.is_empty() {
                line(shapes, &mut y, name, size * 0.8, MUTED);
                y += size * 0.2;
            }
            let (small, tall) = (size * 0.88, size * 1.7);
            let mut x = left;
            for (text, on, switch) in options {
                let wide = shapes.text_width(small, text) + small * 1.3;
                if x > left && x + wide > right {
                    (x, y) = (left, y + tall * 1.12);
                }
                let r = Rect::new(Vec2::new(x, y - size * 0.6), Vec2::new(wide.min(right - left), tall));
                x += wide + size * 0.35;
                if r.min.y < d.min.y || r.max().y > d.max().y {
                    continue;
                }
                let (fill, edge, ink) =
                    if on { (SURFACE, CELL, INK) } else { (PANEL, MUTED, overlay::mix(MUTED, INK, 0.5)) };
                shapes
                    .rounded_rect(r.center(), r.size, size * 0.45, rgba(fill, 1.0))
                    .outline(size * 0.08, rgba(edge, if on { 1.0 } else { 0.5 }));
                shapes.text(r.center(), fit(shapes, text, small, r.size.x - small * 0.6), text, rgba(ink, 1.0));
                hits.push((r, switch));
            }
            y += tall * 1.15;
        }
        y += size * 0.3;
        for (name, value) in self.rows() {
            if !name.is_empty() {
                line(shapes, &mut y, &name, size * 0.8, MUTED);
            }
            for text in wrap(shapes, &value, size * 0.95, right - left) {
                line(shapes, &mut y, &text, size * 0.95, INK);
            }
        }
        self.details.content.set(y + self.details.at - d.min.y + size * 0.4);
        scroll_bar(shapes, d, &self.details, size);
    }

    fn draw_slider(&self, shapes: &mut Shapes, a: &Areas) {
        let n = self.stage.notches.len();
        if n < 2 {
            let text = "a still picture";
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
            let seconds = |n: usize| n as f32 / self.stage.rate;
            let text = format!("{:.1} s, restarts at {:.0} s", seconds(self.notch), seconds(self.stage.notches.len()));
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
        let u = &w.u;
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
            Momentum => {
                let b = self.books()[self.notch];
                let small = |v: f32| match v.abs() {
                    v if v < 0.00005 => "0".into(),
                    v if v < 0.01 => format!("{v:.4}"),
                    v => format!("{v:.2}"),
                };
                let way = |v: f32| match small(v) {
                    zero if zero == "0" => zero,
                    text => format!("{text} {}", if v > 0.0 { "down" } else { "up" }),
                };
                let swing = b.last.pushed != Pos::default();
                let velocity = if swing { format!("{}, then {}", way(b.arrived), way(b.speed)) } else { way(b.speed) };
                row("velocity", velocity);
                let traveled = match b.last.covered.y {
                    y if small(y) == "0" => "nowhere".into(),
                    y => format!("{}, so gravity {} as much", way(y), if y > 0.0 { "gives" } else { "takes back" }),
                };
                row("this phase it traveled", traveled);
                row("", format!("drag took {}", small(b.last.moving * b.one)));
                row("", format!("friction took {}", small(b.last.turning * b.one)));
                row("so far", format!("{:.2} down - {:.2} up = {:.2} lower", b.down, b.up, b.down - b.up));
                row("", format!("= {:.2} momentum + {:.2} to drag + {:.2} to friction", b.held, b.moved, b.turning));
                row("still in its height", format!("{:.2}", b.height));
                row("momentum is counted in", "what gravity gives over one cell of falling".into());
                row("velocity is counted in", "what gravity adds in one phase".into());
                row("my placeholders", format!("drag {}, friction {}", p.constants.drag, num(p.constants.friction)));
            }
            LedgerOne | LedgerThree | LedgerPool => {
                let l = self.ledger();
                row("gravity spawned", format!("{:.4}", l.gravity));
                row("burned for good", format!("{:.4}", l.burn));
                row("went into climbing", format!("{:.4}", l.climbed));
                row("moved, all together", format!("{:.1} cells across, {:.1} up and down", l.moved[0], l.moved[1]));
                let [x, y] = l.changed.map(|v| v as f32 * RATE);
                row(
                    "velocity changed, all together",
                    format!("{x:.1} across, {y:.1} up and down, in cells per second"),
                );
            }
            Resting => each(&mut row, &|_, q| {
                let one = 1.0 / (q.mass * p.constants.gravity);
                let way = |v: f32| format!("{:.2} {}", v.abs() * one, if v < 0.0 { "up" } else { "down" });
                let o = q.outcome;
                let pushed = if o.pushed.y < 0.0 { format!(", pushed {}", way(o.pushed.y)) } else { String::new() };
                format!(
                    "arrives with {}{pushed}, leaves with {}. 1 is gravity's push in a phase",
                    way(o.arrived.y),
                    way(q.momentum.y)
                )
            }),
            Floorless | Slant => {
                let one = 1.0 / p.constants.gravity;
                each(&mut row, &|_, q| {
                    let v = q.velocity() * one;
                    let (across, down) =
                        (if v.x < 0.0 { "left" } else { "right" }, if v.y < 0.0 { "up" } else { "down" });
                    format!("velocity {:.1} {down}, {:.1} {across}", v.y.abs(), v.x.abs())
                });
                each(&mut row, &|_, q| {
                    let way = q.intention - q.position;
                    format!("means to go {:.4} {}", way.y.abs(), if way.y > 0.0 { "down" } else { "up" })
                });
                row("velocity is counted in", "what gravity adds in one phase".into());
            }
            Passing | PassingFew => {
                for (s, pane) in shown.iter().zip(&self.stage.panes) {
                    // What a cell passes on is on its way until the packet takes it up.
                    let now = &pane.frames[self.notch];
                    let owed = now.cells.iter().flat_map(|c| &c.feedback).map(|f| f.passed.energy);
                    let momentum = now.packets().map(|q| q.held()).chain(owed).sum::<f32>() * RATE * RATE;
                    let mut all: Vec<Packet> = s.u.packets().copied().collect();
                    all.sort_by_key(|q| !is_subject(q));
                    let each = all.iter().map(|q| format!("{:.2}", q.velocity().x * RATE)).collect::<Vec<_>>();
                    let title = if pane.caption.is_empty() { "now" } else { pane.caption };
                    row(title, format!("moving {} cells per second to the right", each.join(", ")));
                    row("", format!("momentum, all together: {momentum:.2}"));
                }
                row("momentum", "what a packet leaves is what the field takes in, however many bounce".into());
                row("red", "what a packet left with the field it bounced off".into());
                row("green", "what a cell passed on to a packet of its field".into());
            }
            Pool | Pour | OneColumn | TwoColors | FiveColors | ThreeCells => {
                // Within a hundredth of a cell of where it was a quarter of a second ago.
                let (mut all, mut still) = (0, 0);
                for (s, pane) in shown.iter().zip(&self.stage.panes) {
                    let before = &pane.frames[self.notch.saturating_sub(15)];
                    let near = |q: &&Packet| {
                        before.packets().any(|b| b.colour == q.colour && b.position.distance(q.position) < 0.01)
                    };
                    all += s.u.packets().count();
                    still += if self.notch < 15 { 0 } else { s.u.packets().filter(near).count() };
                }
                row("holding still", format!("{still} of {all}"));
            }
            Rest => {
                let mut all: Vec<&Packet> = u.packets().collect();
                all.sort_by(|a, b| a.position.y.total_cmp(&b.position.y));
                let list = |f: &dyn Fn(&Packet) -> f32| {
                    all.iter().map(|q| format!("{:.2}", f(q))).collect::<Vec<_>>().join(", ")
                };
                let one = |q: &Packet| q.mass * p.constants.gravity;
                row("top to bottom, weight left below", list(&|q| q.outcome.bears.y / one(q)));
                row("moving down, cells per second", list(&|q| q.velocity().y * RATE));
                row("momentum, all together", format!("{:.4}", all.iter().map(|q| q.held()).sum::<f32>()));
            }
            IntoPool => {
                let floor = p.space.extent().1.y;
                let height = |poured: bool| {
                    let all: Vec<f32> =
                        u.packets().filter(|q| was_poured(q) == poured).map(|q| floor - q.position.y).collect();
                    if all.is_empty() { "none yet".into() } else { num1(all.iter().sum::<f32>() / all.len() as f32) }
                };
                row("height, on average, in cells", format!("poured {}, pool {}", height(true), height(false)));
                let [pool, poured] = self.stage.books[self.notch];
                row("momentum gravity gave the poured", format!("{:.2}", poured.given));
                row("what they passed to the pool", format!("{:.2}", pool.got));
                row("burned by the poured", format!("{:.2} to drag, {:.2} to friction", poured.moving, poured.turning));
                row("burned by the pool", format!("{:.2} to drag, {:.2} to friction", pool.moving, pool.turning));
                row("and on going up", format!("{:.2}", (-pool.given).max(0.0)));
            }
            Cradle => {
                let from = &self.stage.panes[0].frames[0];
                // Each has a colour of its own, too close to its neighbors' to see.
                let now = |q: Packet| Some((q, *u.packets().find(|p| p.colour == q.colour)?));
                let mut all: Vec<(Packet, Packet)> = from.packets().filter_map(now).collect();
                all.sort_by(|a, b| a.0.position.x.total_cmp(&b.0.position.x));
                let list = |f: &dyn Fn(&(Packet, Packet)) -> f32| {
                    all.iter().map(|q| format!("{:.2}", f(q))).collect::<Vec<_>>().join(", ")
                };
                row("left to right, moving, cells per second", list(&|q| q.1.velocity().x * RATE));
                row("how far each has come, in cells", list(&|q| q.1.position.x - q.0.position.x));
            }
            Local => {
                if let Some(q) = &w.subject {
                    let locale = p.space.locale(q.position);
                    let parts: Vec<String> =
                        locale.iter().map(|&c| num1(u.cells[c].density().at(q.position).max(0.0))).collect();
                    let average = num1(u.local_density(q.position));
                    row("at the outlined packet", format!("({}) / 3 = {average}", parts.join(" + ")));
                }
            }
            Dense => {
                each(&mut row, &|s, q| {
                    let (here, limit) = (s.u.local_density(q.position), s.u.physics.constants.dense);
                    format!("local density {}, too dense above {}", num1(here), num1(limit))
                });
            }
            Natives => {
                for (s, pane) in shown.iter().zip(&self.stage.panes) {
                    let all: Vec<&Packet> = s.u.packets().collect();
                    let gap = |a: &Packet| {
                        let others = all.iter().filter(|b| !std::ptr::eq(**b, a));
                        others.map(|b| a.position.distance(b.position)).fold(f32::MAX, f32::min)
                    };
                    let mean = all.iter().map(|p| gap(p)).sum::<f32>() / all.len() as f32;
                    row(pane.caption, format!("{} of a cell to the nearest, on average", num(mean)));
                }
            }
            Easing | OneRegion => {
                let said = || u.cells.iter().flat_map(|c| &c.feedback).filter(|f| wants_out(f));
                let over = u.cells.iter().filter(|c| too_much(c, &p.constants)).count();
                row("cells with too much", over.to_string());
                let most = u.cells.iter().map(|c| c.density().value).fold(0.0, f32::max);
                let room = 3.0 * p.constants.full * p.constants.dense;
                row("most in one cell", format!("{}, room for {}", num(most), num(room)));
                row("strays", said().count().to_string());
                let most = said().map(|f| f.packet.score).max().unwrap_or(0);
                row("highest score", format!("{most} of {}", v4::MOST_STRAY));
            }
            Walls | Straight | Slate => each(&mut row, &|_, q| format!("moving {}", pair(q.velocity() * RATE))),
            Pull => {
                row(
                    "my placeholder",
                    format!("every second, {} cells per second faster", num1(p.constants.gravity * RATE * RATE)),
                );
            }
            Intend => each(&mut row, &|_, q| format!("moving {} cells per second", pair(q.velocity() * RATE))),
            Drag | Friction => {
                each(&mut row, &|_, q| format!("{:.1} cells per second", q.velocity().length() * RATE));
                let now = shown.last().map_or(p, |s| &s.u.physics);
                let text = if self.selected == Drag {
                    format!("{} of its velocity a phase", now.constants.drag)
                } else {
                    format!("{} of the energy of each exchange", num(now.constants.friction))
                };
                row("my placeholder", text);
            }
            OneMask | OneCone | OneMove => {}
            Tossed | OntoTwo | Beside | ToRest | Mask => {
                let Some((u, i, _, n)) = self.sight(w) else { return out };
                let (q, constants) = (u.cells[i].cached[n], &u.physics.constants);
                let (heading, reach) = q.cone_with(q.impulse, constants);
                let feedback = u.feedback_for(i, n);
                let laid = q.laid(&feedback, constants);
                row("its cone", cone_text(&q, heading, reach));
                let path = q.path(&feedback, constants);
                let does = match path.stopped.first() {
                    None => format!("goes there, {} cells", fine(path.to.distance(q.position))),
                    Some(c) => {
                        let (meets, all) = (c.point.distance(q.position), path.picked.distance(q.position));
                        let what = match c.obstruction {
                            Obstruction::Density(_) => "too dense",
                            Obstruction::Boundary => "an edge",
                        };
                        format!("stopped after {} of {} cells: {what}", fine(meets), fine(all))
                    }
                };
                row("the way it picks", does);
                // How dense, of what is too dense.
                let share = |v: f32| format!("{:.0}%", v * 100.0);
                let mut parts: Vec<String> =
                    (0..laid.cells().len()).map(|n| share(laid.cell(n, path.picked))).collect();
                if laid.still(path.picked) > 0.0 {
                    parts.push(format!("{} from an edge", share(laid.still(path.picked))));
                }
                let all = laid.saturation(path.picked);
                row("how full its cells say that place is", format!("{} = {}", parts.join(" + "), share(all)));
                row("", "at 100% it is too dense".into());
            }
            Regions | Density | Modes | Everything => {}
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
                for f in &cell.feedback {
                    let whose = if f.from == cell.position { "cached here" } else { "cached by a neighbor" };
                    row(&format!("feedback for {}, {whose}", name(&f.packet)), feedback_text(f, &p.constants));
                }
                row("density", field_text(&cell.density().shifted(cell.position * -1.0)));
            }
        }
        out
    }
}

/// A line of the menu: how far in it is, its name, and what it opens, if anything.
type Row = (usize, &'static str, Option<Item>);

/// How tall a line of the menu is, in text sizes, and how far in each step of the list is.
const ROW: f32 = 1.75;
const INDENT: f32 = 0.9;

/// The menu: the conceptual model, and under it the toy cases.
fn menu_rows() -> Vec<Row> {
    let mut rows = MODEL.to_vec();
    rows.push((0, "toy cases", None));
    let toys: Vec<&Exhibit> = MENU.iter().filter(|e| e.heading != exhibits::CONCEPTS).collect();
    for (n, e) in toys.iter().enumerate() {
        if n == 0 || toys[n - 1].heading != e.heading {
            rows.push((1, e.heading, None));
        }
        rows.push((2, e.name, Some(e.views[0].item)));
    }
    rows
}

/// The packets that overlap, as drawn.
fn overlapping(u: &Map) -> Vec<Overlap> {
    overlaps(u.packets().copied(), WIDE)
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

/// How saturated a place is, as it is shown: greener up to where it is too dense, and red from there.
fn shade(full: f32) -> (u32, f32) {
    if full < 1.0 { (DENSITY, 0.6 * full) } else { (BLOCKED, 0.5) }
}

/// Fills `half` a width and height each way around `at` with what `ink` says of every place in it, from its
/// center: a colour and how strong. It is read off finely enough that no steps show.
fn sheet(shapes: &mut Shapes, at: Vec2, scale: f32, half: Pos, ink: impl Fn(Pos) -> Option<(u32, f32)>) {
    shade_in(at, scale, half, 260.0, ink, |center, size, ink| {
        shapes.rect(center, size, ink);
    });
}

/// What `sheet` draws, as rectangles, about `fine` places across.
fn shade_in(
    at: Vec2,
    scale: f32,
    half: Pos,
    fine: f32,
    ink: impl Fn(Pos) -> Option<(u32, f32)>,
    mut draw: impl FnMut(Vec2, Vec2, [f32; 4]),
) {
    /// How many shades are told apart, so that places alike next to each other are one shape.
    const SHADES: f32 = 64.0;
    let half = Vec2::new(half.x, half.y) * scale;
    // On whole pixels, so that no seams show.
    let step = (half.max_element() * 2.0 / fine).ceil().max(1.0);
    let (first, count) = ((at - half).round(), (half * 2.0 / step).ceil().as_ivec2());
    let of = |x: i32, y: i32| {
        let q = (first + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * step - at) / scale;
        let found = ink(Pos::new(q.x, q.y));
        found.map(|(color, much)| (color, (much * SHADES).round() as i32)).filter(|(_, much)| *much > 0)
    };
    for y in 0..count.y {
        let (mut from, mut last) = (0, None);
        for x in 0..=count.x {
            let now = if x < count.x { of(x, y) } else { None };
            if now != last {
                if let Some((color, much)) = last {
                    let size = Vec2::new((x - from) as f32, 1.0) * step;
                    let corner = first + Vec2::new(from as f32, y as f32) * step;
                    draw(corner + size * 0.5, size, rgba(color, much as f32 / SHADES));
                }
                (from, last) = (x, now);
            }
        }
    }
}

/// A packet's cone, `scale` pixels to a cell, its lines by `size`: every way it could go, brighter the likelier one leads there or
/// farther. With what its cells laid over it, that is cut short where the mask ends: the rim is where it would
/// stop, and what lies past it, faint, is out of reach. With an impulse, the thin outline is the cone without it.
fn draw_cone(
    shapes: &mut Shapes,
    (at, scale, size): (Vec2, f32, f32),
    p: &Packet,
    impulse: Pos,
    constants: &v4::Constants,
    laid: Option<&Laid>,
) {
    const WAYS: usize = 120;
    const FAR: usize = 48;
    let (heading, reach) = p.cone_with(impulse, constants);
    let way = heading - p.position;
    let (long, colour) = (way.length(), p.colour & 0xff_ffff);
    if reach <= 0.0 || long <= 0.0 {
        return;
    }
    let far = long + reach;
    let wide = (reach / long).min(1.0).asin();
    let ahead = way.y.atan2(way.x);
    let turned = |n: usize| ahead + wide * (2.0 * n as f32 / WAYS as f32 - 1.0);
    // For each way out, how much of its chance leads that far or farther, and where the mask ends.
    let mut ways = Vec::with_capacity(WAYS + 1);
    let mut most = 1e-9f32;
    for n in 0..=WAYS {
        let (sin, cos) = turned(n).sin_cos();
        let to = |r: f32| p.position + Pos::new(cos, sin) * r;
        let mut beyond = [0.0f32; FAR + 1];
        for k in (0..FAR).rev() {
            let r = far * (k as f32 + 0.5) / FAR as f32;
            let odds = laid.map_or(1.0, |laid| laid.odds(to(r)));
            beyond[k] = beyond[k + 1] + p.chance_of(to(r), impulse, constants) * odds * r / far;
        }
        most = most.max(beyond[0]);
        let end = laid.and_then(|laid| laid.end(to(far))).map_or(f32::MAX, |e| e.distance(p.position));
        ways.push((beyond, end));
    }
    let leads = |n: usize, r: f32| {
        let k = (r / far * FAR as f32).min(FAR as f32);
        let (low, part) = (k as usize, k.fract());
        let all = &ways[n].0;
        (all[low] * (1.0 - part) + all[(low + 1).min(FAR)] * part) / most
    };
    sheet(shapes, at, scale, Pos::new(far, far), |q| {
        let r = q.length();
        let off = (q.y.atan2(q.x) - ahead + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
        let n = ((off - std::f32::consts::PI) / wide + 1.0) * 0.5 * WAYS as f32;
        if r > far || n < 0.0 || n > WAYS as f32 {
            return None;
        }
        let (low, part) = (n as usize, n.fract());
        let next = (low + 1).min(WAYS);
        let much = leads(low, r) * (1.0 - part) + leads(next, r) * part;
        let end = ways[if part < 0.5 { low } else { next }].1;
        (much > 0.0).then_some((colour, if r <= end { 0.12 + 0.75 * much } else { 0.35 * much }))
    });
    // Where it would stop.
    let px = |n: usize| {
        let (sin, cos) = turned(n).sin_cos();
        at + Vec2::new(cos, sin) * ways[n].1 * scale
    };
    for n in 0..WAYS {
        if ways[n].1.max(ways[n + 1].1) < far && (px(n) - px(n + 1)).length() < 0.2 * far * scale {
            let much = leads(n, ways[n].1);
            if much > 0.0 {
                overlay::line(shapes, px(n), px(n + 1), size * 0.3, rgba(colour, 0.4 + 0.6 * much));
            }
        }
    }
    if impulse != Pos::default() {
        let (heading, reach) = p.cone(constants);
        let way = heading - p.position;
        outline_cone(shapes, at, Vec2::new(way.x, way.y) * scale, reach * scale, size * 0.07, rgba(INK, 0.55));
    }
}

/// The outline of a cone with its likeliest place `way` from `at`.
fn outline_cone(shapes: &mut Shapes, at: Vec2, way: Vec2, reach: f32, width: f32, color: [f32; 4]) {
    const PARTS: usize = 32;
    let long = way.length();
    if long < 1.0 {
        return;
    }
    // Around the far side, from where one side touches it to where the other does.
    let half = std::f32::consts::FRAC_PI_2 + (reach / long).min(1.0).asin();
    let ahead = way.y.atan2(way.x);
    let on = |n: usize| {
        let angle = ahead + half * (2.0 * n as f32 / PARTS as f32 - 1.0);
        at + way + Vec2::from_angle(angle) * reach
    };
    for n in 0..PARTS {
        overlay::line(shapes, on(n), on(n + 1), width, color);
    }
    if long > reach * 1.01 {
        overlay::line(shapes, at, on(0), width, color);
        overlay::line(shapes, at, on(PARTS), width, color);
    }
}

/// How far a packet's cone reaches, and how wide.
fn cone_text(p: &Packet, heading: Pos, reach: f32) -> String {
    let long = heading.distance(p.position);
    let wide = (reach / long.max(1e-9)).min(1.0).asin().to_degrees();
    format!("{} cells ahead, {wide:.0} degrees to each side", fine(long))
}

/// A length, to two places, or to four where that would be nothing.
fn fine(v: f32) -> String {
    if v < 0.01 { format!("{v:.4}") } else { format!("{v:.2}") }
}

/// A number to at most three places, without trailing zeros.
fn num(v: f32) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// Two values, up being positive as it is on the board.
fn pair(p: Pos) -> String {
    format!("{}, {}", num((p.x * 100.0).round() / 100.0), num((-p.y * 100.0).round() / 100.0))
}

fn field_text(f: &Field) -> String {
    match f.mode {
        Mode::Uniform => format!("uniform, {}", num(f.value)),
        Mode::Radial => format!("radial, {} at ({})", num(f.value), pair(f.origin)),
        Mode::Linear => {
            let up_down = if f.rises.y < 0.0 { "up" } else { "down" };
            let side = if f.rises.x < 0.0 { "left" } else { "right" };
            let way = match (f.rises.x.abs() > 0.1, f.rises.y.abs() > 0.1) {
                (true, true) => format!("{up_down} and {side}"),
                (true, false) => side.into(),
                _ => up_down.to_string(),
            };
            format!("linear, {} at the cell, rising {} per cell separation going {way}", num(f.value), num(f.slope))
        }
        Mode::TwoD => "2d, 0, 0 at the cell".into(),
    }
}

fn feedback_text(f: &Feedback, constants: &v4::Constants) -> String {
    let what = |c: &Constraint| match c.obstruction {
        Obstruction::Boundary => "the boundary in the way",
        Obstruction::Density(_) => "too dense ahead",
    };
    let what_stops = f.packet.stopped_by(std::slice::from_ref(f), constants);
    what_stops.first().map_or("nothing in the way", what).into()
}

/// A number to one place.
fn num1(v: f32) -> String {
    format!("{v:.1}")
}

// Drawing.

/// Whether the cell that gave this feedback told the packet to move.
fn wants_out(f: &Feedback) -> bool {
    f.mask.as_ref().is_some_and(|m| m.senses.as_ref().is_some_and(|s| s.stray))
}

/// Whether a cell has more mass than it aims for.
fn too_much(c: &v4::Placed, constants: &v4::Constants) -> bool {
    c.density().value > 3.0 * constants.full * constants.dense
}

fn cell_fill(shapes: &mut Shapes, u: &Map, c: Vec2, scale: f32, color: u32) {
    match u.physics.space.lattice {
        Lattice::Aligned => {
            shapes.rect(c, Vec2::splat(scale), rgba(color, 1.0));
        }
        Lattice::Offset => hex_fill(shapes, c, scale, color),
    }
}

/// A cell's region: a square on the aligned lattice, a hexagon on the offset one.
fn cell_outline(shapes: &mut Shapes, u: &Map, c: Vec2, scale: f32, width: f32, color: [f32; 4]) {
    match u.physics.space.lattice {
        Lattice::Aligned => {
            shapes.rect(c, Vec2::splat(scale), [color[0], color[1], color[2], 0.0]).outline(width, color);
        }
        Lattice::Offset => hex_outline(shapes, c, scale, width, color),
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

/// The size, up to `size`, at which `text` fits in `width`. No text has no width to go by.
fn fit(shapes: &Shapes, text: &str, size: f32, width: f32) -> f32 {
    size * (width / shapes.text_width(size, text).max(1e-3)).min(1.0)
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
    fn every_view_builds_and_reads_at_every_notch() {
        for v in MENU.iter().flat_map(|e| e.views) {
            let mut zoo = Zoo::default();
            zoo.select(v.item);
            for k in (0..zoo.stage.notches.len()).step_by(if zoo.stage.live { 60 } else { 1 }) {
                zoo.notch = k;
                zoo.stage.run_to(k);
                assert!(zoo.shown().count() > 0);
                zoo.rows();
            }
        }
    }

    #[test]
    fn every_dial_changes_its_exhibit() {
        // Everything up to there, and how fast it plays.
        let seen = |item: Item, picks: &[usize]| {
            let mut stage = build(item, picks);
            stage.run_to(240);
            let packets = |pane: &exhibits::Pane| {
                let frames = pane.frames.iter().step_by(7).chain(pane.frames.last());
                frames.flat_map(|u| u.packets().map(|p| (p.mass, p.position))).collect::<Vec<_>>()
            };
            (stage.rate, stage.halts, stage.flow, stage.counts, stage.panes.iter().map(packets).collect::<Vec<_>>())
        };
        std::thread::scope(|scope| {
            for v in MENU.iter().flat_map(|e| e.views).filter(|v| !v.dials.is_empty()) {
                scope.spawn(move || {
                    let plain = seen(v.item, &opening(v.item));
                    for (n, dial) in v.dials.iter().enumerate() {
                        let differs = |k: usize| {
                            let mut picks = opening(v.item);
                            picks[n] = k;
                            seen(v.item, &picks) != plain
                        };
                        let any = (0..dial.options.len()).filter(|k| *k != dial.opens).any(differs);
                        assert!(any, "{:?}: {}", v.item, dial.name);
                    }
                });
            }
        });
    }

    #[test]
    fn it_stops_where_packets_overlap() {
        let mut zoo = Zoo::default();
        let dial = |name: &str| view(Item::Pool).dials.iter().position(|d| d.name == name).unwrap();
        let (stop, dense) = (dial("when packets overlap"), dial("too dense above"));
        let mut picks = opening(Item::Pool);
        // Dense enough to pass for some to overlap.
        (picks[stop], picks[dense]) = (1, view(Item::Pool).dials[dense].options.len() - 1);
        zoo.picks.insert(Item::Pool, picks);
        zoo.select(Item::Pool);
        for _ in 0..200 {
            zoo.advance(0.1);
        }
        assert!(zoo.overlapping(zoo.notch) && (0..zoo.notch).all(|k| !zoo.overlapping(k)), "{}", zoo.notch);
    }

    #[test]
    fn a_dial_stays_as_it_was_set() {
        let mut zoo = Zoo::default();
        zoo.open("Cradle01", None);
        assert_eq!(zoo.picks(Item::Cradle)[..3], [0, 1, 1]);
        zoo.select(Item::Pool);
        assert_eq!(zoo.picks(Item::Pool), opening(Item::Pool));
        zoo.select(Item::Cradle);
        assert_eq!(zoo.picks(Item::Cradle)[..3], [0, 1, 1]);
    }
}
