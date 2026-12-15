//! The v3 model at play-field scale: a square field of nodes at the chosen density, Basic or
//! Bolt, seeded with packets at one of six levels. Each packet lives in the perception of its
//! locale's nodes (`v3::packet`), run on the GPU (`v3packets`) or by the CPU reference. Touching
//! adds packets. With Debug on, a readout in the corner says what's running and what was lost.
//!
//! The sim isn't tied to frames: with passes per frame at 0, each frame runs as many passes as
//! keep frames smooth, and the display shows wherever the sim has got to.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Gpu, Phase, Pointer, Screen, Shapes, rgba, wgpu};
use v3::play::{COLORS, DENSITIES, LEVELS, PlayField};
use v3::{Pos, ROW};

use crate::v3packets::{self, Place};

/// The environment around the play field: less dark than the field's empty nodes.
pub const ENVIRONMENT: u32 = 0x2a303d;
const SEED: u64 = 20_261_213;
/// Packets a held touch adds each frame, and how far they spread, in node spacings.
const ADD_PER_FRAME: usize = 24;
const ADD_SPREAD: f32 = 3.0;
/// What the field is built from; a change rebuilds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub field: usize,
    pub level: usize,
    /// Nodes across the field each way.
    pub density: u32,
    pub cpu: bool,
    pub portrait: bool,
}

/// Frame times the automatic pass count aims between: below the first it runs more passes, above
/// the second fewer.
const SMOOTH: (f32, f32) = (1.0 / 55.0, 1.0 / 40.0);
const MOST_PASSES: f32 = 512.0;

/// The labels of the six levels, for the config.
pub fn level_names() -> Vec<String> {
    LEVELS
        .iter()
        .map(|&(num, den)| {
            let ratio = if den == 1 { format!("{num}×") } else { format!("1/{den}") };
            format!("{ratio} the nodes")
        })
        .collect()
}

/// The labels of the densities, for the config.
pub fn density_names() -> Vec<String> {
    DENSITIES.iter().map(|&n| format!("{n} × {n} nodes ({})", thousands((n * n) as usize))).collect()
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (k, ch) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[derive(Default)]
pub struct Game3 {
    setup: Option<Setup>,
    /// The GPU field, which also draws; and the CPU reference, when it runs the sim.
    packets: Option<v3packets::Field>,
    packet_world: Option<v3::packet::World>,
    /// Why the GPU field couldn't be built, if it couldn't.
    refused: Option<String>,
    physics: Option<v3::Physics>,
    place: Option<Place>,
    /// Held touches, and how many presses have started (each takes the next colour).
    held: HashMap<u64, (Vec2, u32)>,
    presses: u32,
    added: u64,
    /// Smoothed frame time, for the readout.
    frame_time: f32,
    /// The automatic pass count, and the passes run last frame.
    auto: f32,
    ran: u32,
}

impl Game3 {
    pub fn pointer(&mut self, p: Pointer) {
        match p.phase {
            Phase::Down => {
                self.held.insert(p.id, (p.pos, self.presses));
                self.presses += 1;
            }
            Phase::Move => {
                if let Some(h) = self.held.get_mut(&p.id) {
                    h.0 = p.pos;
                }
            }
            Phase::Up | Phase::Cancel => {
                self.held.remove(&p.id);
            }
        }
    }

    pub fn cancel(&mut self) {
        self.held.clear();
    }

    /// Where the field sits on a screen `size` (physical pixels), with a margin of environment.
    fn place(physics: &v3::Physics, size: Vec2, margin: f32) -> Place {
        let (columns, rows) = physics.arrangement.size();
        let lo = Vec2::splat(-0.5);
        let hi = Vec2::new(columns as f32, (rows - 1) as f32 * ROW + 0.5);
        let room = (size - Vec2::splat(2.0 * margin)).max(Vec2::ONE);
        let scale = (room.x / (hi.x - lo.x)).min(room.y / (hi.y - lo.y));
        let origin = size * 0.5 - (lo + hi) * 0.5 * scale;
        Place { origin: origin.into(), scale }
    }

    /// Builds the field if its setup changed, adds what touches add, runs `passes` passes and
    /// draws it.
    #[allow(clippy::too_many_arguments)]
    pub fn gpu_frame(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: Vec2,
        screen: Screen,
        setup: Setup,
        rules: v3::colour::Rules,
        passes: u32,
        dt: f32,
    ) {
        self.frame_time = if self.frame_time == 0.0 { dt } else { self.frame_time * 0.95 + dt * 0.05 };
        if self.setup != Some(setup) || (self.packets.is_none() && self.refused.is_none()) {
            self.build(gpu, setup);
        }
        let physics = self.physics.clone().expect("built");
        let place = Self::place(&physics, size, screen.em(0.75));
        self.place = Some(place);

        // Touches add packets around them, in open space.
        let mut more = Vec::new();
        for &(at, press) in self.held.values() {
            let center = (at - Vec2::from(place.origin)) / place.scale;
            for _ in 0..ADD_PER_FRAME {
                self.added += 1;
                let h = v3::render::hash(self.added as u32 ^ 0x5bd1_e995);
                let (a, r) = ((h & 0xffff) as f32 / 65536.0, (h >> 16) as f32 / 65536.0);
                let angle = a * std::f32::consts::TAU;
                let d = r.sqrt() * ADD_SPREAD;
                let p = Pos::new(center.x + angle.cos() * d, center.y + angle.sin() * d);
                if physics.open(p) {
                    more.push((p, COLORS[press as usize % COLORS.len()]));
                }
            }
        }
        let passes = if passes > 0 {
            passes
        } else {
            if self.frame_time < SMOOTH.0 {
                self.auto = (self.auto * 1.1 + 0.5).min(MOST_PASSES);
            } else if self.frame_time > SMOOTH.1 {
                self.auto = (self.auto * 0.8).max(1.0);
            }
            self.auto as u32
        };
        self.ran = passes;
        let Some(field) = self.packets.as_mut() else { return };
        let speed = physics.speed;
        let mut arrivals = more.iter().map(|&(position, color)| {
            self.added += 1;
            v3::packet::Packet::new(position, v3::heading(SEED, self.added as u32, speed), color)
        });
        field.rules = rules;
        if let Some(world) = self.packet_world.as_mut() {
            world.rules = rules;
            for p in arrivals.by_ref() {
                world.arrive(p);
            }
            for _ in 0..passes {
                world.pass();
            }
            let colors: Vec<u32> = world.nodes.iter().map(|n| n.color).collect();
            field.upload_colors(gpu.queue, &colors);
        } else {
            for p in arrivals {
                field.arrive(p);
            }
            field.simulate(gpu.queue, gpu.device, passes);
        }
        field.render(gpu.queue, encoder, target, place, ENVIRONMENT);
    }

    fn build(&mut self, gpu: &Gpu, setup: Setup) {
        let (columns, rows) = (setup.density, setup.density);
        let kind = PlayField::ALL[setup.field.min(PlayField::ALL.len() - 1)];
        let count = v3::play::count(setup.level, (columns * rows) as usize);
        // The play field's shape (its barriers say where touches may add packets); the packets'
        // own world has its bounds in its nodes.
        let physics = v3::play::physics(kind, columns, rows);
        let world = v3::play::packets(kind, columns, rows, count, SEED);
        self.packets = None;
        self.refused = None;
        self.auto = 1.0;
        match v3packets::Field::new(gpu.device, gpu.queue, gpu.format, &world) {
            Ok(field) => self.packets = Some(field),
            Err(why) => self.refused = Some(why),
        }
        self.physics = Some(physics);
        self.packet_world = setup.cpu.then_some(world);
        self.setup = Some(setup);
        self.held.clear();
    }

    /// Writes one line of readout in the corner, the `row`th from the top.
    fn line(shapes: &mut Shapes, s: Screen, row: usize, text: &str, color: u32) {
        let size = s.em(0.55);
        let w = shapes.text_width(size, text);
        let x = s.em(0.9);
        shapes.text(Vec2::new(x + w * 0.5, s.em(0.4 + 0.7 * row as f32)), size, text, rgba(color, 0.9));
    }

    /// Why the field couldn't be built, always; and with `debug`, the readout: what's running, how
    /// fast, what the bound on a node's perception destroyed, and the GPU's census of its last pass.
    pub fn draw(&self, shapes: &mut Shapes, s: Screen, debug: bool) {
        const TEXT: u32 = 0xb8bcc8;
        const LOUD: u32 = 0xe5484d;
        if let Some(why) = &self.refused {
            Self::line(shapes, s, 0, &format!("not built: {why}"), LOUD);
            return;
        }
        let (Some(setup), Some(physics)) = (self.setup, self.physics.as_ref()) else { return };
        if !debug {
            return;
        }
        let (columns, rows) = physics.arrangement.size();
        let (packets, destroyed) = match (&self.packet_world, &self.packets) {
            (Some(w), _) => (w.total(), w.destroyed()),
            (None, Some(f)) => (f.alive.map_or(f.placed, |(alive, _)| alive), f.destroyed()),
            _ => (0, 0),
        };
        let fps = 1.0 / self.frame_time.max(1e-3);
        let text = format!(
            "v3.06 · {} · {} · {}×{} nodes · {} packets · {:.0} fps · {:.0} passes/s",
            PlayField::ALL[setup.field.min(1)].name(),
            if setup.cpu { "CPU" } else { "GPU" },
            columns,
            rows,
            thousands(packets),
            fps,
            self.ran as f32 * fps,
        );
        let mut row = 0;
        Self::line(shapes, s, row, &text, TEXT);
        if destroyed > 0 {
            row += 1;
            Self::line(shapes, s, row, &format!("{} packets destroyed: a node overflowed", thousands(destroyed)), LOUD);
        }
        // What the GPU's last counted pass did with the copies.
        if let (Some(f), None) = (&self.packets, &self.packet_world) {
            let c = f.census;
            row += 1;
            let line = format!(
                "last pass, copies: held {} · stepped {} · waiting {} · lost {} · remembered {} · over a full node {}",
                c.held, c.stepped, c.waiting, c.lost, c.remembered, c.over
            );
            Self::line(shapes, s, row, &line, TEXT);
            if let Some((at, c)) = f.trouble {
                row += 1;
                let line = format!(
                    "first loss, after pass {at}: held {} · stepped {} · waiting {} · lost {} · remembered {} · over a full node {}",
                    c.held, c.stepped, c.waiting, c.lost, c.remembered, c.over
                );
                Self::line(shapes, s, row, &line, LOUD);
                row += 1;
                let w = c.words;
                let line = format!(
                    "why: no copy {} · other phase {} · word mismatch {} · words {:#x} want {:#x} · node {} packet+1 {}",
                    c.absent, c.other_phase, c.mismatched, w[0], w[1], w[2], w[3]
                );
                Self::line(shapes, s, row, &line, LOUD);
            }
        }
    }
}
