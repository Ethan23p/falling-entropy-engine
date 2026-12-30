//! The energy ledger: where energy is spawned, what it is sunk into, and the picture of it flowing from one to the
//! other. The play field's readout, the strips and the zoo all add it up here.

use engine::glam::Vec2;
use engine::{Shapes, rgba};
use v4::Outcome;

use crate::overlay::{BACKDROP, INK, mix};
use crate::zoo::{BLOCKED, CELL, PULL, VELOCITY};

const SUPERNATURAL: u32 = 0x56d364;
const BURN: u32 = 0x9aa0aa;

/// Energy added up over packets and phases. What has two directions is across, then down.
///
/// Each phase, all the momentum there is converts: into movement, into a change in velocity, or it burns. The first
/// two are there again in the next phase. Only burning takes it out for good, and climbing until it comes down again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// Spawned: by gravity, for every movement down; and from outside the model, by a scene or a touch.
    pub gravity: f64,
    pub supernatural: f64,
    /// The momentum packets came into each phase with, whatever was poured included.
    pub brought: f64,
    /// What it converted into. Resistance, drag and friction, is all in what burned.
    pub movement: [f64; 2],
    pub change: [f64; 2],
    pub burn: f64,
    /// The part of movement that went into climbing against gravity.
    pub climbed: f64,
    /// Cells moved, and velocity changed, in cells per phase.
    pub moved: [f64; 2],
    pub changed: [f64; 2],
}

impl Ledger {
    pub fn add(&mut self, o: &Outcome) {
        self.gravity += o.entered.max(0.0) as f64;
        self.climbed += (-o.entered).max(0.0) as f64;
        self.brought += o.brought as f64;
        self.burn += o.burned as f64;
        for (to, v) in [
            (&mut self.movement, o.movement),
            (&mut self.change, o.change),
            (&mut self.moved, o.covered),
            (&mut self.changed, o.changed),
        ] {
            to[0] += v.x.abs() as f64;
            to[1] += v.y.abs() as f64;
        }
    }

    /// What was added after `then`.
    pub fn since(&self, then: &Ledger) -> Ledger {
        let two = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
        Ledger {
            gravity: self.gravity - then.gravity,
            supernatural: self.supernatural - then.supernatural,
            brought: self.brought - then.brought,
            movement: two(self.movement, then.movement),
            change: two(self.change, then.change),
            burn: self.burn - then.burn,
            climbed: self.climbed - then.climbed,
            moved: two(self.moved, then.moved),
            changed: two(self.changed, then.changed),
        }
    }

    /// Everything that was converted.
    pub fn through(&self) -> f64 {
        self.movement.iter().chain(&self.change).sum::<f64>() + self.burn
    }

    /// Everything that flows, from left to right, as wide as its share.
    pub fn draw(&self, shapes: &mut Shapes, min: Vec2, size: Vec2) {
        let up = |v: f64| v.max(0.0);
        let supernatural = up(self.supernatural).min(self.brought);
        let sources = [
            ("gravity", self.gravity, PULL),
            ("carried on", up(self.brought - supernatural), VELOCITY),
            ("supernatural", supernatural, SUPERNATURAL),
        ];
        let all = self.through().max(1e-12);
        let sinks = [
            ("movement", self.movement.to_vec(), CELL),
            ("change in velocity", self.change.to_vec(), BLOCKED),
            ("burn", vec![self.burn], BURN),
        ];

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
        let mut at = trunk - gap * 1.5;
        let mut into = trunk;
        for (name, v, color) in sources {
            let h = high(v);
            ribbon(shapes, (x(0.0), at), (x(0.293), into), h, color);
            // Over the uppermost, in the middle one, and under the lowest.
            let (y, color) = match name {
                "gravity" => (at - text * 0.8, color),
                "supernatural" => (at + h.max(1.5) + text * 0.8, color),
                _ if h > text * 1.4 => (at + h * 0.5, INK),
                _ => (at + h + text * 0.8, color),
            };
            label(shapes, Vec2::new(x(0.0), y), &format!("{name} {}", percent(v)), color);
            at += h + gap * 1.5;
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
    }

    /// What it converted into at each moment, from the first to the last of `each`: the shares of movement, change in
    /// velocity and burn, stacked. A line marks `now`, and what comes after is dim.
    pub fn draw_over_time(each: &[Ledger], now: f32, shapes: &mut Shapes, min: Vec2, size: Vec2) {
        let wide = size.x / each.len().max(1) as f32;
        for (n, l) in each.iter().enumerate() {
            let left = min.x + wide * n as f32;
            let bright = if n as f32 <= now * each.len() as f32 { 0.72 } else { 0.25 };
            let mut foot = min.y + size.y;
            // Nothing to speak of went through: at rest, with nothing left to convert.
            if l.through() < 1e-9 {
                continue;
            }
            for (v, color) in
                [(l.burn, BURN), (l.change.iter().sum::<f64>(), BLOCKED), (l.movement.iter().sum::<f64>(), CELL)]
            {
                let high = (v / l.through()) as f32 * size.y;
                let center = Vec2::new(left + wide * 0.5, foot - high * 0.5);
                shapes.rect(center, Vec2::new(wide + 0.5, high), rgba(mix(BACKDROP, color, bright), 1.0));
                foot -= high;
            }
        }
        let at = min + Vec2::new(size.x * now, size.y * 0.5);
        shapes.rect(at, Vec2::new(1.5, size.y * 1.1), rgba(INK, 1.0));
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
