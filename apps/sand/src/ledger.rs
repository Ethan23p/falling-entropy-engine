//! The energy ledger: where energy is spawned, what it is sunk into, and the picture of it flowing from one to the
//! other. The play field's readout, the strips and the zoo all add it up here.

use engine::glam::Vec2;
use engine::{Shapes, rgba};
use v4::Outcome;

use crate::overlay::{BACKDROP, MUTED, mix};
use crate::zoo::{BLOCKED, CELL, PULL, VELOCITY};

const SUPERNATURAL: u32 = 0x56d364;
const BURN: u32 = 0x9aa0aa;

/// Energy added up over every packet and phase. What has two directions is across, then down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// Spawned: by gravity, for every movement down; and from outside the model, by a scene or a touch.
    pub gravity: f64,
    pub supernatural: f64,
    /// Sunk: what it took to move, climbing against gravity included, and to change velocity, and what was burned for nothing.
    pub movement: [f64; 2],
    pub change: [f64; 2],
    pub burn: f64,
    /// What that manifested as: cells moved, and velocity changed, in cells per phase.
    pub moved: [f64; 2],
    pub changed: [f64; 2],
}

impl Ledger {
    pub fn add(&mut self, o: &Outcome) {
        self.gravity += o.entered.max(0.0) as f64;
        self.movement[1] += (-o.entered).max(0.0) as f64;
        self.burn += o.dropped as f64;
        for (to, v) in [
            (&mut self.movement, o.movement),
            (&mut self.change, o.turned),
            (&mut self.moved, o.covered),
            (&mut self.changed, o.changed),
        ] {
            to[0] += v.x.abs() as f64;
            to[1] += v.y.abs() as f64;
        }
    }

    pub fn spawned(&self) -> f64 {
        self.gravity + self.supernatural
    }

    pub fn sunk(&self) -> f64 {
        self.movement.iter().chain(&self.change).sum::<f64>() + self.burn
    }

    /// Everything that flows, from left to right, as wide as its share of what was spawned. `still` is the momentum
    /// that hasn't been converted yet.
    pub fn draw(&self, shapes: &mut Shapes, min: Vec2, size: Vec2, still: f64) {
        let up = |v: f64| v.max(0.0);
        let sources = [("gravity", self.gravity, PULL), ("supernatural", up(self.supernatural), SUPERNATURAL)];
        let all = sources.iter().map(|s| s.1).sum::<f64>().max(1e-9);
        let mut sinks = vec![
            ("movement", self.movement.to_vec(), CELL),
            ("change in velocity", self.change.to_vec(), BLOCKED),
            ("burn", vec![self.burn], BURN),
            ("still momentum", vec![up(still)], VELOCITY),
        ];
        // Where a touch took more away than it brought, that is one more way for it to go.
        if self.supernatural < 0.0 {
            sinks.push(("taken away", vec![-self.supernatural], SUPERNATURAL));
        }

        let text = (size.x * 0.036).min(size.y * 0.055);
        let gap = text * 1.5;
        let x = |t: f32| min.x + size.x * t;
        let ends = sinks.iter().map(|s| s.1.len()).sum::<usize>();
        // Every end has room for its own label, however thin it is.
        let full = size.y - gap * ends as f32 - text;
        let high = |v: f64| (v / all) as f32 * full;
        let percent = |v: f64| match v / all * 100.0 {
            p if p > 0.0 && p < 1.0 => "under 1%".to_string(),
            p => format!("{p:.0}%"),
        };
        let label = |shapes: &mut Shapes, left: Vec2, words: &str, color: u32| {
            let wide = shapes.text_width(text, words);
            shapes.text(left + Vec2::new(wide * 0.5, 0.0), text, words, rgba(color, 1.0));
        };

        let trunk = min.y + (size.y - full) * 0.5;
        let mut at = trunk - gap;
        let mut into = trunk;
        for (name, v, color) in sources {
            let h = high(v);
            ribbon(shapes, (x(0.0), at), (x(0.293), into), h, color);
            // Over the upper one, and under the lower one.
            let y = if name == "gravity" { at - text * 0.8 } else { at + h.max(1.5) + text * 0.8 };
            label(shapes, Vec2::new(x(0.0), y), &format!("{name} {}", percent(v)), color);
            at += h + gap * 2.0;
            into += h;
        }
        let bar = Vec2::new(x(0.315), trunk + full * 0.5);
        shapes.rect(bar, Vec2::new(size.x * 0.045, full), rgba(VELOCITY, 1.0));
        shapes.text(bar, text, "momentum", rgba(BACKDROP, 1.0)).rotate(-std::f32::consts::FRAC_PI_2);

        let mut from = trunk;
        let mut at = min.y + text;
        for (name, parts, color) in &sinks {
            let whole: f64 = parts.iter().sum();
            let h = high(whole);
            let room = h + gap * (parts.len() - 1) as f32;
            let start = at + (room - h) * 0.5;
            ribbon(shapes, (x(0.337), from), (x(0.5), start), h, *color);
            from += h;
            if parts.len() == 1 {
                ribbon(shapes, (x(0.5), start), (x(0.57), start), h, *color);
                label(shapes, Vec2::new(x(0.59), start + h * 0.5), &format!("{name} {}", percent(whole)), *color);
            } else {
                let mut out = start;
                for (v, way) in parts.iter().zip(["x", "y"]) {
                    let h = high(*v);
                    ribbon(shapes, (x(0.5), out), (x(0.57), at), h, *color);
                    label(shapes, Vec2::new(x(0.59), at + h * 0.5), &format!("{name} {way} {}", percent(*v)), *color);
                    out += h;
                    at += h + gap;
                }
                at -= gap;
            }
            at += gap + if parts.len() == 1 { h } else { 0.0 };
        }
        if self.spawned() == 0.0 && still == 0.0 {
            label(shapes, Vec2::new(x(0.0), min.y + size.y - text), "nothing spawned yet", MUTED);
        }
    }
}

/// One stream, `high` all along, from its top at one place to its top at another.
fn ribbon(shapes: &mut Shapes, from: (f32, f32), to: (f32, f32), high: f32, color: u32) {
    let steps = ((to.0 - from.0) / 1.5).ceil().max(1.0) as usize;
    let wide = (to.0 - from.0) / steps as f32;
    // However little it is, it can be seen.
    let high = high.max(1.5);
    for n in 0..steps {
        let t = (n as f32 + 0.5) / steps as f32;
        let y = from.1 + (to.1 - from.1) * t * t * (3.0 - 2.0 * t);
        let center = Vec2::new(from.0 + wide * (n as f32 + 0.5), y + high * 0.5);
        shapes.rect(center, Vec2::new(wide + 0.5, high), rgba(mix(BACKDROP, color, 0.72), 1.0));
    }
}
