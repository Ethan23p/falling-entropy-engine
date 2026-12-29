//! The player menu: what a player reaches for while playing (the brush, the scene, pause, play and
//! speed, saving and sharing a scene). The config panel stays the dev side. In a landscape window it
//! floats in the top right corner beside the field; in a portrait one (a phone) it's docked along
//! the bottom, under the field. Drawn with shapes, as chips that wrap into rows.

use engine::glam::Vec2;
use engine::{Phase, Pointer, Screen, Shapes, rgba};

use crate::look::{self, LATTICES, Look, SHAPES};
use crate::view::Rect;

const PANEL: u32 = 0x161922;
const CHIP: u32 = 0x2a2f3c;
const CHIP_ON: u32 = 0x4a5878;
const INK: u32 = 0xd8dce6;
const MUTED: u32 = 0x8a90a0;
const EDGE: u32 = 0x3a4050;

/// Something the player can do from the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Pause,
    /// One phase, while paused.
    Step,
    Speed,
    Restart,
    Loop,
    Brush(usize),
    Scenes,
    /// Load the `k`th scene in the list the game hands the menu.
    Load(usize),
    Save,
    Copy,
    Paste,
    Forget,
    /// Draw packets in their own colours, or by their motion.
    Colours,
    Motion,
    /// Draw the momentum that cells pass on.
    Flow,
    /// What regions the field is drawn in, and how fine: the next size, or the one before it.
    Shape(usize),
    Finer,
    Coarser,
    Offset,
    /// The next of each: what makes matter, how edges run, and the lattice.
    Source,
    Edges,
    Lattice,
}

/// What the menu shows: the game's state, as the menu needs it.
pub struct State<'a> {
    pub paused: bool,
    pub speed: &'a str,
    pub looping: bool,
    /// Each brush, and the colour of what it pours if it pours anything.
    pub brushes: &'a [(&'a str, Option<u32>)],
    pub brush: usize,
    pub motion: bool,
    pub flow: bool,
    pub look: &'a Look,
    /// The scene running, and every scene the player can load (the sandbox, the scenes,
    /// the saved ones), with which of them is running.
    pub scene: &'a str,
    pub scenes: &'a [String],
    pub current: Option<usize>,
    /// Whether the scene running is a saved one (it can be forgotten).
    pub saved: bool,
}

struct Chip {
    rect: Rect,
    label: String,
    swatch: Option<u32>,
    on: bool,
    action: Action,
}

struct Label {
    at: Vec2,
    text: &'static str,
}

#[derive(Default)]
pub struct Menu {
    /// Whether the scene list is open.
    pub scenes_open: bool,
    /// Where the panel and its chips were last drawn, for taps.
    panel: Rect,
    chips: Vec<(Rect, Action)>,
    /// The pointer pressing on the menu, and the chip it went down on.
    pressing: Option<(u64, Option<usize>)>,
    /// A short note after an action (saved, copied).
    pub note: Option<(String, f32)>,
}

impl Menu {
    /// Whether the window is portrait, so the menu docks along the bottom.
    pub fn docked(s: Screen) -> bool {
        s.size.y > s.size.x
    }

    /// The part of the screen left for the field, as the menu was last laid out.
    pub fn field_area(&self, s: Screen) -> Rect {
        if self.panel.size == Vec2::ZERO {
            return Rect::new(Vec2::ZERO, s.size);
        }
        if Self::docked(s) {
            Rect::new(Vec2::ZERO, Vec2::new(s.size.x, self.panel.min.y))
        } else {
            Rect::new(Vec2::ZERO, Vec2::new(self.panel.min.x, s.size.y))
        }
    }

    /// Feed pointer events here first: `Some` if the menu took it, with an action on a tap's release.
    pub fn pointer(&mut self, p: Pointer) -> Option<Option<Action>> {
        match p.phase {
            Phase::Down => {
                if !self.panel.contains(p.pos) {
                    return None;
                }
                let on = self.chips.iter().position(|(r, _)| r.contains(p.pos));
                self.pressing = Some((p.id, on));
                Some(None)
            }
            Phase::Move => self.pressing.filter(|(id, _)| *id == p.id).map(|_| None),
            Phase::Up | Phase::Cancel => {
                let (id, on) = self.pressing?;
                if id != p.id {
                    return None;
                }
                self.pressing = None;
                if p.phase == Phase::Cancel {
                    return Some(None);
                }
                let hit = self.chips.iter().position(|(r, _)| r.contains(p.pos));
                Some(on.filter(|&k| hit == Some(k)).map(|k| self.chips[k].1.clone()))
            }
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some((_, t)) = self.note.as_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.note = None;
            }
        }
    }

    /// Lays the menu out and draws it.
    pub fn draw(&mut self, shapes: &mut Shapes, s: Screen, state: &State) {
        let docked = Self::docked(s);
        let margin = s.em(0.7);
        let width = if docked { s.size.x } else { s.em(19.0).min(s.size.x * 0.4) };
        let pad = s.em(0.6);
        // Docked, the rows leave room on the right for the config panel's button.
        let inner = width - 2.0 * pad - if docked { s.em(3.6) } else { 0.0 };
        let text = s.em(0.8);
        let chip_h = s.em(2.2);
        let gap = s.em(0.35);

        // Lay out first (from the panel's top left), then place the panel.
        let mut chips: Vec<Chip> = Vec::new();
        let mut labels: Vec<Label> = Vec::new();
        let mut y = 0.0f32;
        let row = |chips: &mut Vec<Chip>, y: &mut f32, items: Vec<(String, bool, Action)>, swatches: &[Option<u32>]| {
            let mut x = 0.0f32;
            let mut started = false;
            for (k, (label, on, action)) in items.into_iter().enumerate() {
                let swatch = swatches.get(k).copied().flatten();
                let dot = if swatch.is_some() { s.em(1.0) } else { 0.0 };
                let w = (shapes.text_width(text, &label) + s.em(1.4) + dot).min(inner).max(s.em(3.0));
                if started && x + w > inner + 0.5 {
                    x = 0.0;
                    *y += chip_h + gap;
                }
                chips.push(Chip { rect: Rect::new(Vec2::new(x, *y), Vec2::new(w, chip_h)), label, swatch, on, action });
                x += w + gap;
                started = true;
            }
            *y += chip_h + gap * 2.0;
        };
        let section = |labels: &mut Vec<Label>, y: &mut f32, name: &'static str| {
            labels.push(Label { at: Vec2::new(0.0, *y + s.em(0.45)), text: name });
            *y += s.em(1.1);
        };
        let mut controls = vec![((if state.paused { "Play" } else { "Pause" }).into(), state.paused, Action::Pause)];
        if state.paused {
            controls.push(("Step".into(), false, Action::Step));
        }
        controls.push((format!("Speed {}", state.speed), false, Action::Speed));
        controls.push(("Restart".into(), false, Action::Restart));
        controls.push(("Loop".into(), state.looping, Action::Loop));
        row(&mut chips, &mut y, controls, &[]);
        section(&mut labels, &mut y, "View");
        row(
            &mut chips,
            &mut y,
            vec![
                ("Colours".into(), !state.motion, Action::Colours),
                ("Motion".into(), state.motion, Action::Motion),
                ("Flow".into(), state.flow, Action::Flow),
            ],
            &[],
        );
        section(&mut labels, &mut y, "Draw as");
        let l = state.look;
        // The shapes that regions can have, then every pixel by itself.
        let order = [look::SQUARES, look::HEXAGONS, look::TRIANGLES, look::NONE];
        let shape = |k: usize| {
            let name = if k == look::NONE { "Pixels" } else { SHAPES[k] };
            (name.into(), l.shape == k, Action::Shape(k))
        };
        let mut drawn: Vec<(String, bool, Action)> = order.into_iter().map(shape).collect();
        if l.shape != look::NONE {
            drawn.push(("-".into(), false, Action::Coarser));
            drawn.push((look::size_name(l.fine), false, Action::Finer));
            drawn.push(("+".into(), false, Action::Finer));
        }
        if l.shape == look::SQUARES {
            drawn.push(("Offset".into(), l.offset, Action::Offset));
        }
        row(&mut chips, &mut y, drawn, &[]);
        let source = ["Density fields", "Cell balls", "Packet balls"][l.source.min(2)];
        let mut drawn = vec![(source.into(), false, Action::Source)];
        if l.shape != look::NONE {
            drawn.push((["Rough edges", "Rounded edges", "Field edges"][l.edges.min(2)].into(), false, Action::Edges));
        }
        let lattice = LATTICES[l.lattice.min(LATTICES.len() - 1)];
        drawn.push((format!("Lattice: {}", lattice.to_lowercase()), false, Action::Lattice));
        row(&mut chips, &mut y, drawn, &[]);
        section(&mut labels, &mut y, "Brush");
        row(
            &mut chips,
            &mut y,
            state
                .brushes
                .iter()
                .enumerate()
                .map(|(k, (b, _))| (b.to_string(), k == state.brush, Action::Brush(k)))
                .collect(),
            &state.brushes.iter().map(|(_, colour)| *colour).collect::<Vec<_>>(),
        );
        section(&mut labels, &mut y, "Scene");
        let mut items = vec![(state.scene.to_string(), self.scenes_open, Action::Scenes)];
        items.push(("Save".into(), false, Action::Save));
        items.push(("Copy".into(), false, Action::Copy));
        items.push(("Paste".into(), false, Action::Paste));
        if state.saved {
            items.push(("Forget".into(), false, Action::Forget));
        }
        row(&mut chips, &mut y, items, &[]);
        if self.scenes_open {
            row(
                &mut chips,
                &mut y,
                state
                    .scenes
                    .iter()
                    .enumerate()
                    .map(|(k, n)| (n.clone(), state.current == Some(k), Action::Load(k)))
                    .collect(),
                &[],
            );
        }
        let height = y - gap * 2.0 + 2.0 * pad;
        let panel = if docked {
            Rect::new(Vec2::new(0.0, s.size.y - height), Vec2::new(width, height))
        } else {
            Rect::new(Vec2::new(s.size.x - width - margin, margin), Vec2::new(width, height))
        };
        let origin = panel.min + Vec2::splat(pad);

        // Draw.
        if docked {
            shapes.rect(panel.center(), panel.size, rgba(PANEL, 1.0));
            shapes.rect(Vec2::new(panel.center().x, panel.min.y), Vec2::new(panel.size.x, 1.0), rgba(EDGE, 1.0));
        } else {
            shapes
                .rounded_rect(panel.center(), panel.size, s.em(0.8), rgba(PANEL, 0.94))
                .outline(s.em(0.06), rgba(EDGE, 1.0));
        }
        for l in &labels {
            let at = origin + l.at;
            let w = shapes.text_width(s.em(0.6), l.text);
            shapes.text(at + Vec2::new(w * 0.5, 0.0), s.em(0.6), l.text, rgba(MUTED, 1.0));
        }
        self.chips.clear();
        for c in &chips {
            let r = Rect::new(origin + c.rect.min, c.rect.size);
            shapes.rounded_rect(r.center(), r.size, s.em(0.5), rgba(if c.on { CHIP_ON } else { CHIP }, 1.0));
            let aside = if c.swatch.is_some() { s.em(0.5) } else { 0.0 };
            if let Some(colour) = c.swatch {
                shapes.circle(Vec2::new(r.min.x + s.em(1.0), r.center().y), s.em(0.35), rgba(colour, 1.0));
            }
            shapes.text(r.center() + Vec2::new(aside, 0.0), text, &c.label, rgba(INK, 1.0));
            self.chips.push((r, c.action.clone()));
        }
        if let Some((note, _)) = &self.note {
            let at = if docked {
                Vec2::new(s.size.x * 0.5, panel.min.y - s.em(1.2))
            } else {
                Vec2::new(panel.center().x, panel.max().y + s.em(1.2))
            };
            let w = shapes.text_width(text, note) + s.em(1.6);
            shapes.rounded_rect(at, Vec2::new(w, s.em(1.8)), s.em(0.5), rgba(PANEL, 0.94));
            shapes.text(at, text, note, rgba(INK, 1.0));
        }
        self.panel = panel;
    }
}
