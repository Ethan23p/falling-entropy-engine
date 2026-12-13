//! v03.01: the v3 model at play-field scale. A 720 by 480 node field (turned with the screen),
//! Basic or Bolt, seeded with particles at one of six levels, run on the GPU (`v3gpu`) or by the
//! CPU reference (`v3::Sim`), both drawn by the same display. Touching adds particles.

use std::collections::HashMap;

use engine::glam::Vec2;
use engine::{Gpu, Phase, Pointer, Screen, Shapes, rgba, wgpu};
use v3::play::{COLORS, LEVELS, PlayField, SIZE};
use v3::{Pos, ROW, Sim};

use crate::v3gpu::{Field, Place};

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
    pub cpu: bool,
    pub portrait: bool,
}

/// The labels of the six levels, for the config.
pub fn level_names() -> Vec<String> {
    let nodes = (SIZE.0 * SIZE.1) as usize;
    LEVELS
        .iter()
        .enumerate()
        .map(|(k, &(num, den))| {
            let ratio = if den == 1 { format!("{num}×") } else { format!("1/{den}") };
            format!("{ratio} the nodes ({})", thousands(v3::play::count(k, nodes)))
        })
        .collect()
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
    physics: Option<v3::Physics>,
    place: Option<Place>,
    /// Held touches, and how many presses have started (each takes the next colour).
    held: HashMap<u64, (Vec2, u32)>,
    presses: u32,
    added: u64,
    /// Smoothed frame time, for the readout.
    frame_time: f32,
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
        passes: u32,
        dt: f32,
    ) {
        self.frame_time = if self.frame_time == 0.0 { dt } else { self.frame_time * 0.95 + dt * 0.05 };
        if self.setup != Some(setup) || self.field.is_none() {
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
        let (columns, rows) = if setup.portrait { (SIZE.1, SIZE.0) } else { SIZE };
        let kind = PlayField::ALL[setup.field.min(PlayField::ALL.len() - 1)];
        let physics = v3::play::physics(kind, columns, rows);
        let count = v3::play::count(setup.level, (columns * rows) as usize);
        let seeds = v3::play::seeds(&physics, count, SEED);
        self.cpu = None;
        self.field = None;
        if setup.cpu {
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
        let particles = match (&self.cpu, &self.field) {
            (Some((sim, _)), _) => sim.particles.len(),
            (None, Some(f)) => f.count as usize,
            _ => 0,
        };
        let text = format!(
            "v03.01 · {} · {} · {}×{} nodes · {} particles · {:.0} fps",
            PlayField::ALL[setup.field.min(1)].name(),
            if setup.cpu { "CPU" } else { "GPU" },
            columns,
            rows,
            thousands(particles),
            1.0 / self.frame_time.max(1e-3),
        );
        let size = s.em(0.55);
        let w = shapes.text_width(size, &text);
        shapes.text(Vec2::new(s.em(0.9) + w * 0.5, s.em(0.4)), size, &text, rgba(0xb8bcc8, 0.9));
    }
}
