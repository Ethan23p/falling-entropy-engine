//! v02 in the game: the kinetic sim (`sim::kinetic`) runs on the CPU, and each frame its materials
//! are uploaded into the lattice's cell buffer, which the render pass draws as it draws v01's.
//! A stopgap until `sim.wgsl` mirrors v02.

use engine::wgpu;
use sim::Material;
use sim::kinetic::{Physics, World};

use crate::gpu::{Lattice, Shape, Stamp};

/// The phase tag the render pass reads in a cell's state words (`STATE_BITS` in render.wgsl).
const STATE_BITS: u32 = 22;

/// The main lattice's v02 world.
pub struct Kinetic {
    pub world: World,
}

impl Kinetic {
    /// The kinetic world holding `built`'s materials, each a fresh particle at rest.
    pub fn of(built: &sim::World) -> Self {
        let mut world = World::new(built.width(), built.height());
        for y in 0..built.height() {
            for x in 0..built.width() {
                let m = built.material(x, y);
                if m != Material::Vacuum {
                    world.paint(x, y, m);
                }
            }
        }
        Self { world }
    }

    /// Applies the brush's stamps: a particle only where v01's brush would place one (never over a
    /// substantial particle; erasing empties anything but bedrock).
    pub fn stamp(&mut self, stamps: &[Stamp]) {
        let w = &mut self.world;
        for s in stamps {
            for y in 0..w.height() {
                for x in 0..w.width() {
                    let on = match s.shape {
                        Shape::Disc { x: cx, y: cy, radius } => {
                            let (dx, dy) = (x as f32 - cx, y as f32 + 0.5 * (x & 1) as f32 - cy);
                            dx * dx + dy * dy <= radius * radius
                        }
                        Shape::Polyhex(t) => t.covers(x, y),
                    };
                    let here = w.material(x, y);
                    let allowed = here != s.material
                        && here != Material::Bedrock
                        && (s.material == Material::Vacuum || !here.is_substantial());
                    if on && allowed {
                        w.paint(x, y, s.material);
                    }
                }
            }
        }
    }

    pub fn simulate(&mut self, physics: Physics, phases: u32) {
        self.world.physics = physics;
        for _ in 0..phases {
            self.world.step();
        }
    }

    /// Uploads the materials into `lattice`'s cell buffer, in the words the render pass reads.
    pub fn upload(&self, queue: &wgpu::Queue, lattice: &Lattice) {
        let w = &self.world;
        let mut bytes = Vec::with_capacity((w.width() * w.height() * 16) as usize);
        for y in 0..w.height() {
            for x in 0..w.width() {
                let m = w.material(x, y) as u32;
                // The even word tagged one phase later than the odd one: the even word is current.
                for word in [m | 1 << STATE_BITS, m, 0, 0] {
                    bytes.extend(word.to_le_bytes());
                }
            }
        }
        queue.write_buffer(&lattice.cells, 0, &bytes);
    }
}
