//! The process demo (a mode of the doc's View): one neighborhood of v02, large, to step through
//! phase by phase. A small lattice runs v02 on the CPU; the center cell's neighborhood is lit and
//! the rest dimmed; an arrow over each particle shows its velocity, turned along its heading and
//! colored by its momentum, yellow to red. Below it, a bar: back a phase, step a phase, play or pause, reset.
//! The brush paints into it as into the main lattice.

use engine::glam::Vec2;
use engine::{Screen, Shapes, View, rgb, rgba};
use sim::Material;
use sim::kinetic::World;

use crate::kinetic::Kinetic;
use crate::view::{Fit, Rect, SQRT3};

/// The demo lattice: wide and tall enough that the center's neighborhood has a ring around it.
pub const WIDTH: i32 = 5;
pub const HEIGHT: i32 = 5;
const CENTER: (i32, i32) = (2, 2);
/// Phases kept to step back through.
const HISTORY: usize = 512;

/// The starting arrangements, by name.
pub const SETUPS: [&str; 4] = ["Sand falls", "Sand onto water", "Water drop", "Sand through air"];

pub struct Demo {
    pub kinetic: Kinetic,
    pub setup: usize,
    pub phase: u32,
    pub playing: bool,
    /// Seconds owed toward the next phase while playing.
    owed: f32,
    history: Vec<(World, u32)>,
    /// What Reset returns to.
    start: World,
    /// The order cells update in each phase (`None`: row by row).
    pub order: Option<Vec<(i32, i32)>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Back,
    Step,
    Play,
    Reset,
    /// Shows the phase; not a button.
    Phase,
}

impl Demo {
    pub fn new(setup: usize) -> Demo {
        Demo { setup, ..Demo::of(build(setup)) }
    }

    /// A demo of any world, which Reset returns to.
    pub fn of(world: World) -> Demo {
        Demo {
            kinetic: Kinetic { world: world.clone() },
            setup: usize::MAX,
            phase: 0,
            playing: false,
            owed: 0.0,
            history: Vec::new(),
            start: world,
            order: None,
        }
    }

    fn remember(&mut self) {
        if self.history.len() == HISTORY {
            self.history.remove(0);
        }
        self.history.push((self.kinetic.world.clone(), self.phase));
    }

    /// Updates one cell alone, as its own phase allows: it advances only if no neighbor is behind.
    pub fn update_cell(&mut self, x: i32, y: i32) -> bool {
        self.remember();
        let advanced = self.kinetic.world.update(x, y);
        if !advanced {
            self.history.pop();
        }
        advanced
    }

    pub fn world(&self) -> &World {
        &self.kinetic.world
    }

    /// One phase forward, remembered so it can be stepped back.
    pub fn step(&mut self, physics: sim::kinetic::Physics) {
        self.remember();
        match &self.order {
            Some(order) => {
                self.kinetic.world.physics = physics;
                self.kinetic.world.step_in(order);
            }
            None => self.kinetic.simulate(physics, 1),
        }
        self.phase += 1;
    }

    pub fn back(&mut self) {
        if let Some((world, phase)) = self.history.pop() {
            self.kinetic.world = world;
            self.phase = phase;
        }
    }

    /// While playing, the phases `dt` seconds are worth at `rate` phases a second.
    pub fn advance(&mut self, dt: f32, rate: f32, physics: sim::kinetic::Physics) {
        if !self.playing {
            self.owed = 0.0;
            return;
        }
        self.owed += dt * rate.max(0.01);
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            self.step(physics);
        }
    }

    pub fn press(&mut self, c: Control, physics: sim::kinetic::Physics) {
        match c {
            Control::Back => {
                self.playing = false;
                self.back();
            }
            Control::Step => {
                self.playing = false;
                self.step(physics);
            }
            Control::Play => self.playing = !self.playing,
            Control::Reset => {
                let order = self.order.take();
                *self = Demo { setup: self.setup, order, ..Demo::of(self.start.clone()) };
            }
            Control::Phase => {}
        }
    }
}

/// The setup's world: vacuum, with its particles at rest.
pub fn build(setup: usize) -> World {
    let mut w = World::new(WIDTH, HEIGHT);
    let mut put = |x, y, m| w.paint(x, y, m);
    match setup {
        // Sand at the top of the center column, vacuum below.
        0 => put(2, 0, Material::Sand),
        // Sand above a pool two rows deep.
        1 => {
            for y in 3..HEIGHT {
                for x in 0..WIDTH {
                    put(x, y, Material::Water);
                }
            }
            put(2, 0, Material::Sand);
        }
        // A short column of water in vacuum.
        2 => {
            for y in 0..3 {
                put(2, y, Material::Water);
            }
        }
        // Air everywhere, a grain of sand near the top.
        _ => {
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    put(x, y, Material::Air);
                }
            }
            put(2, 0, Material::Sand);
        }
    }
    w
}

/// The demo's area within `main`: the lattice above, the bar below.
pub fn areas(main: Rect, s: Screen) -> (Rect, Rect) {
    let bar_h = s.em(2.75);
    let gap = s.em(0.5);
    let lattice = Rect::new(main.min, Vec2::new(main.size.x, main.size.y - bar_h - gap));
    let bar = Rect::new(Vec2::new(main.min.x, main.max().y - bar_h), Vec2::new(main.size.x, bar_h));
    (lattice, bar)
}

/// The bar's controls and where each sits.
pub fn controls(bar: Rect, s: Screen) -> Vec<(Control, Rect)> {
    let gap = s.em(0.5);
    let items = [
        (Control::Back, 1.0),
        (Control::Step, 1.0),
        (Control::Play, 1.0),
        (Control::Reset, 1.0),
        (Control::Phase, 1.2),
    ];
    // A bar taller than wide is a column: the controls stack down it.
    if bar.size.y > bar.size.x {
        let h = ((bar.size.y - gap * (items.len() - 1) as f32) / items.len() as f32).min(s.em(2.75));
        return items
            .iter()
            .enumerate()
            .map(|(i, &(c, _))| {
                (c, Rect::new(Vec2::new(bar.min.x, bar.min.y + i as f32 * (h + gap)), Vec2::new(bar.size.x, h)))
            })
            .collect();
    }
    let total: f32 = items.iter().map(|i| i.1).sum();
    let w = bar.size.x.min(s.em(40.0));
    let mut x = bar.center().x - w * 0.5;
    items
        .iter()
        .map(|&(c, share)| {
            let iw = (w - gap * (items.len() - 1) as f32) * share / total;
            let r = Rect::new(Vec2::new(x, bar.min.y), Vec2::new(iw, bar.size.y));
            x += iw + gap;
            (c, r)
        })
        .collect()
}

pub fn at(bar: Rect, s: Screen, p: Vec2) -> Option<Control> {
    controls(bar, s).into_iter().find(|(c, r)| *c != Control::Phase && r.contains(p)).map(|(c, _)| c)
}

/// A cell's center on screen.
pub fn center(fit: &Fit, x: i32, y: i32) -> Vec2 {
    let s = fit.size;
    fit.origin + fit.texel * s * Vec2::new(1.0 + 1.5 * x as f32, SQRT3 * (y as f32 + 0.5 + 0.5 * (x & 1) as f32))
}

/// The neighborhood the renderer lights: the center, in axial coordinates, and a radius of one.
pub fn focus() -> ((i32, i32), i32) {
    (sim::to_axial(CENTER.0, CENTER.1), 1)
}

/// Whether a cell is the center or one of its six neighbors.
fn in_neighborhood(x: i32, y: i32) -> bool {
    (x, y) == CENTER || sim::Dir::ALL.iter().any(|&d| sim::neighbor(CENTER.0, CENTER.1, d) == (x, y))
}

pub const INK: u32 = 0xeeeef2;

/// Draws each particle's velocity arrow (the renderer dims cells outside the neighborhood), and the bar.
pub fn draw(shapes: &mut Shapes, demo: &Demo, fit: &Fit, bar: Rect, s: Screen) {
    shapes.view = View::PIXELS;
    let hex = fit.scale();
    let w = demo.world();
    for y in 0..w.height() {
        for x in 0..w.width() {
            let c = center(fit, x, y);
            let cell = w.cell(x, y);
            if cell.material.moves() && cell.velocity.momentum > 0 {
                arrow(shapes, c, hex, cell.velocity.heading, cell.velocity.momentum, in_neighborhood(x, y));
            }
        }
    }
    // The center: a ring.
    shapes.circle(center(fit, CENTER.0, CENTER.1), hex * 0.9, rgba(0, 0.0)).outline(hex * 0.06, rgba(INK, 0.5));
    draw_bar(shapes, demo, bar, s);
}

/// The bar: back, step, play or pause, reset, and the phase.
pub fn draw_bar(shapes: &mut Shapes, demo: &Demo, bar: Rect, s: Screen) {
    shapes.view = View::PIXELS;
    let text = s.em(1.0).min(bar.size.y * 0.4);
    for (c, r) in controls(bar, s) {
        let corner = s.em(0.6).min(r.size.y * 0.5);
        if c != Control::Phase {
            shapes.rounded_rect(r.center(), r.size, corner, rgb(0x1b1f2a)).outline(s.em(0.08), rgba(INK, 0.18));
        }
        let label = match c {
            Control::Back => "BACK".to_string(),
            Control::Step => "STEP".to_string(),
            Control::Play if demo.playing => "PAUSE".to_string(),
            Control::Play => "PLAY".to_string(),
            Control::Reset => "RESET".to_string(),
            Control::Phase => format!("PHASE {}", demo.phase),
        };
        // Narrow buttons (a phone held upright) shrink their labels to fit.
        let size = text.min(r.size.x * 0.9 / shapes.text_width(1.0, &label).max(0.01));
        shapes.text(r.center(), size, &label, rgb(INK));
    }
}

/// An arrow from `c` out along `heading` (clockwise from up, 64 steps a sixth of a turn), colored by
/// `momentum` from yellow to red. The scale is logarithmic, `ln(1 + p) / ln(101)`, so the slow
/// motion a pool holds (p of 5 to 20) still spreads across the range, and the cap (100) is red.
pub fn arrow(shapes: &mut Shapes, c: Vec2, hex: f32, heading: u16, momentum: u8, lit: bool) {
    let a = heading as f32 / 384.0 * std::f32::consts::TAU;
    let dir = Vec2::new(a.sin(), -a.cos());
    let len = hex * 1.2;
    let thick = hex * 0.07;
    let head = hex * 0.28;
    let t = (1.0 + momentum as f32).ln() / 101f32.ln();
    let color = rgba(heat(t), if lit { 1.0 } else { 0.45 });
    let shaft = len - head * 0.4;
    let tail = c;
    shapes
        .rounded_rect(tail + dir * shaft * 0.5, Vec2::new(shaft, thick), thick * 0.5, color)
        .rotate(dir.y.atan2(dir.x));
    // The head: two strokes swept back from the tip.
    let tip = tail + dir * len;
    for side in [-1.0f32, 1.0] {
        let back = Vec2::from_angle(side * 2.6).rotate(dir);
        shapes
            .rounded_rect(tip + back * head * 0.5, Vec2::new(head, thick), thick * 0.5, color)
            .rotate(back.y.atan2(back.x));
    }
}

/// Yellow at 0, through orange, to red at 1, as 0xRRGGBB.
pub fn heat(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let g = (0xe8 as f32 * (1.0 - t) + 0x24 as f32 * t) as u32;
    let b = (0x40 as f32 * (1.0 - t) + 0x1c as f32 * t) as u32;
    0xff0000 | g << 8 | b
}
