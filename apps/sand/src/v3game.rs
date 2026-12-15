//! The v3 model at play-field scale. A 720 by 480 node field (turned with the screen), Basic or
//! Bolt, seeded with particles at one of six levels. v3.05 keeps each packet in the perception of
//! its locale's nodes (`v3::packet`), run on the GPU (`v3packets`) or by the CPU reference;
//! v03.02 hosts every particle in its nearest node (`v3::hosted`, `v3hosted`); v03.01 keeps
//! particles apart from the nodes (`v3::Sim`, `v3gpu`). Touching adds particles.
//!
//! The sim isn't tied to frames: with passes per frame at 0, each frame runs as many passes as
//! keep frames smooth, and the display shows wherever the sim has got to.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Gpu, Phase, Pointer, Screen, Shapes, rgba, wgpu};
use v3::play::{COLORS, DENSITIES, LEVELS, PlayField};
use v3::{Pos, ROW, Sim};

use crate::v3gpu::{Field, Place};
use crate::v3hosted;
use crate::v3packets;
use v3::hosted::{self, World};

/// The environment around the play field: less dark than the field's empty nodes.
pub const ENVIRONMENT: u32 = 0x2a303d;
const SEED: u64 = 20_261_213;
/// Particles a held touch adds each frame, and how far they spread, in node spacings.
const ADD_PER_FRAME: usize = 24;
const ADD_SPREAD: f32 = 3.0;
/// Room on the GPU for added particles.
const ROOM: u32 = 1 << 18;

/// What the field is built from; a change rebuilds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub field: usize,
    pub level: usize,
    /// Nodes across the field each way.
    pub density: u32,
    pub cpu: bool,
    /// v03.02: particles hosted by the nodes.
    pub hosted: bool,
    /// v3.05: packets held by their locales (wins over `hosted`).
    pub packets: bool,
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
    /// The display (and, on the GPU, the sim itself).
    field: Option<Field>,
    /// The CPU reference and its nodes' colours, when it runs the sim.
    cpu: Option<(Sim, Vec<u32>)>,
    /// v03.02: the GPU field, which also draws; and the CPU reference, when it runs the sim.
    hosted: Option<v3hosted::Field>,
    world: Option<World>,
    /// v3.05: the GPU field, which also draws; and the CPU reference, when it runs the sim.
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
        rules: hosted::Rules,
        passes: u32,
        dt: f32,
    ) {
        self.frame_time = if self.frame_time == 0.0 { dt } else { self.frame_time * 0.95 + dt * 0.05 };
        if self.setup != Some(setup)
            || (self.field.is_none() && self.hosted.is_none() && self.packets.is_none() && self.refused.is_none())
        {
            self.build(gpu, setup);
        }
        let physics = self.physics.clone().expect("built");
        let place = Self::place(&physics, size, screen.em(0.75));
        self.place = Some(place);

        // Touches add particles around them, in open space.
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
        if setup.packets {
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
            return;
        }
        if setup.hosted {
            let field = self.hosted.as_mut().expect("built");
            let speed = physics.speed;
            let mut arrivals = more.iter().map(|&(position, color)| {
                self.added += 1;
                let heading = v3::heading(SEED, self.added as u32, speed);
                hosted::Particle { position, heading, color, phase: 0 }
            });
            field.rules = rules;
            if let Some(world) = self.world.as_mut() {
                world.rules = rules;
                for p in arrivals.by_ref() {
                    world.arrive(p);
                }
                for _ in 0..passes {
                    world.pass();
                }
                field.upload_colors(gpu.queue, &world.colors);
            } else {
                for p in arrivals {
                    field.arrive(p);
                }
                field.simulate(gpu.queue, gpu.device, passes);
            }
            field.render(gpu.queue, encoder, target, place, ENVIRONMENT);
            return;
        }
        let field = self.field.as_mut().expect("built");
        if let Some((sim, colors)) = self.cpu.as_mut() {
            for &(p, c) in more.iter().take(v3::render::MOST_PARTICLES.saturating_sub(sim.particles.len())) {
                sim.add_wanderer(p, c);
            }
            for _ in 0..passes {
                sim.pass_drawing(colors);
            }
            field.upload_colors(gpu.queue, colors);
        } else {
            field.add(gpu.queue, &more);
            field.simulate(encoder, passes);
        }
        field.render(gpu.queue, encoder, target, place, ENVIRONMENT);
    }

    fn build(&mut self, gpu: &Gpu, setup: Setup) {
        let (columns, rows) = (setup.density, setup.density);
        let kind = PlayField::ALL[setup.field.min(PlayField::ALL.len() - 1)];
        let physics = v3::play::physics(kind, columns, rows);
        let count = v3::play::count(setup.level, (columns * rows) as usize);
        let seeds = v3::play::seeds(&physics, count, SEED);
        self.cpu = None;
        self.field = None;
        self.hosted = None;
        self.world = None;
        self.packets = None;
        self.packet_world = None;
        self.refused = None;
        self.auto = 1.0;
        if setup.packets {
            let world = v3::play::packets(kind, columns, rows, count, SEED);
            match v3packets::Field::new(gpu.device, gpu.queue, gpu.format, &world) {
                Ok(field) => self.packets = Some(field),
                Err(why) => self.refused = Some(why),
            }
            self.packet_world = setup.cpu.then_some(world);
        } else if setup.hosted {
            let world = v3::play::world(kind, columns, rows, count, SEED);
            let field = v3hosted::Field::new(gpu.device, gpu.queue, gpu.format, &world, ROOM);
            self.hosted = Some(field);
            self.world = setup.cpu.then_some(world);
        } else if setup.cpu {
            let mut sim = Sim::new(physics.clone(), SEED, |_| 0);
            for &(p, c) in &seeds {
                sim.add_wanderer(p, c);
            }
            let colors = vec![v3::render::EMPTY; sim.nodes.len()];
            self.field = Some(Field::new(gpu.device, gpu.queue, gpu.format, &physics, SEED, &[], 0));
            self.cpu = Some((sim, colors));
        } else {
            self.field = Some(Field::new(gpu.device, gpu.queue, gpu.format, &physics, SEED, &seeds, ROOM));
        }
        self.physics = Some(physics);
        self.setup = Some(setup);
        self.held.clear();
    }

    /// A line of readout in the corner: what's running and how fast.
    pub fn draw(&self, shapes: &mut Shapes, s: Screen) {
        let (Some(setup), Some(physics)) = (self.setup, self.physics.as_ref()) else { return };
        let (columns, rows) = physics.arrangement.size();
        // Packets alive, and destroyed by a node's bound.
        let (particles, destroyed) = match (&self.packet_world, &self.packets) {
            _ if !setup.packets => (0, 0),
            (Some(w), _) => (w.total(), w.destroyed()),
            (None, Some(f)) => (f.alive.map_or(f.placed, |(alive, _)| alive), f.destroyed()),
            _ => (0, 0),
        };
        let particles = match (&self.world, &self.hosted, &self.cpu, &self.field) {
            _ if setup.packets => particles,
            (Some(w), ..) => w.total(),
            (None, Some(f), ..) => f.total as usize,
            (.., Some((sim, _)), _) => sim.particles.len(),
            (.., None, Some(f)) => f.count as usize,
            _ => 0,
        };
        let fps = 1.0 / self.frame_time.max(1e-3);
        let text = format!(
            "{} · {} · {} · {}×{} nodes · {} {} · {:.0} fps · {:.0} passes/s",
            if setup.packets {
                "v3.05"
            } else if setup.hosted {
                "v03.02"
            } else {
                "v03.01"
            },
            PlayField::ALL[setup.field.min(1)].name(),
            if setup.cpu { "CPU" } else { "GPU" },
            columns,
            rows,
            thousands(particles),
            if setup.packets { "packets" } else { "particles" },
            fps,
            self.ran as f32 * fps,
        );
        let size = s.em(0.55);
        let w = shapes.text_width(size, &text);
        let x = s.em(0.9);
        shapes.text(Vec2::new(x + w * 0.5, s.em(0.4)), size, &text, rgba(0xb8bcc8, 0.9));
        // Loud: what the bound on a node's perception destroyed, or why the field couldn't be built.
        let alarm = match &self.refused {
            Some(why) if setup.packets => Some(format!("not built: {why}")),
            _ if destroyed > 0 => Some(format!("{} packets destroyed: a node overflowed", thousands(destroyed))),
            _ => None,
        };
        if let Some(alarm) = alarm {
            let a = shapes.text_width(size, &alarm);
            shapes.text(Vec2::new(x + a * 0.5, s.em(1.1)), size, &alarm, rgba(0xe5484d, 1.0));
        }
        // What the GPU's last counted pass did with the copies, while v3.05's GPU is checked on phones.
        if let (Some(f), None) = (&self.packets, &self.packet_world) {
            let c = f.census;
            let line = format!(
                "last pass, copies: held {} · stepped {} · waiting {} · lost {} · remembered {} · over a full node {}",
                c.held, c.stepped, c.waiting, c.lost, c.remembered, c.over
            );
            let a = shapes.text_width(size, &line);
            shapes.text(Vec2::new(x + a * 0.5, s.em(1.8)), size, &line, rgba(0xb8bcc8, 0.9));
            if let Some((at, c)) = f.trouble {
                let line = format!(
                    "first loss, after pass {at}: held {} · stepped {} · waiting {} · lost {} · remembered {} · over a full node {}",
                    c.held, c.stepped, c.waiting, c.lost, c.remembered, c.over
                );
                let a = shapes.text_width(size, &line);
                shapes.text(Vec2::new(x + a * 0.5, s.em(2.5)), size, &line, rgba(0xe5484d, 1.0));
                let w = c.words;
                let line = format!(
                    "why: no copy {} · other phase {} · word mismatch {} · words {:#x} want {:#x} · node {} packet+1 {}",
                    c.absent, c.other_phase, c.mismatched, w[0], w[1], w[2], w[3]
                );
                let a = shapes.text_width(size, &line);
                shapes.text(Vec2::new(x + a * 0.5, s.em(3.2)), size, &line, rgba(0xe5484d, 1.0));
            }
        }
    }
}
