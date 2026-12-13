//! v3 on the GPU (`v3.wgsl`), mirroring `crates/v3`'s pass, and the display both share
//! (`v3view.wgsl`): the CPU reference uploads its node colours into the same buffer the GPU's
//! nodes fold into.

use engine::wgpu;
use v3::{Barrier, Physics, Pos};

const MOST_EDGES: usize = 16;
const MOST_BARRIERS: usize = 4;
const PARTICLE_BYTES: u64 = 48;
const FEEDBACK_BYTES: u64 = 32;
const PARAMS_BYTES: u64 = 32 + 32 * 16;
const VIEW_BYTES: u64 = 32 + 4 * 16 + 32 * 16;
const GROUP: u32 = 256;

/// One particle as the GPU holds it: as `v3::Sim::add_wanderer` makes it.
fn particle_words(physics: &Physics, seed: u64, index: u32, position: Pos, color: u32) -> [u8; 48] {
    let heading = v3::heading(seed, index, physics.speed);
    let intention = Pos::new(position.x + heading.x, position.y + heading.y);
    let near = physics.arrangement.nearest(intention, physics.locale);
    let mut out = [0u8; 48];
    let floats = [position.x, position.y, heading.x, heading.y, intention.x, intention.y];
    for (k, f) in floats.iter().enumerate() {
        out[k * 4..k * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    let words = [color, 0, 0, near[0] as u32, near[1] as u32, near[2] as u32];
    for (k, w) in words.iter().enumerate() {
        out[24 + k * 4..28 + k * 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// The edges, two vec4s each, and each barrier's first edge, edge count and whether it encloses.
fn edge_words(physics: &Physics) -> (Vec<u8>, Vec<u8>, u32, u32) {
    let mut edges = Vec::new();
    let mut barriers = Vec::new();
    let mut n = 0u32;
    for b in physics.barriers.iter().take(MOST_BARRIERS) {
        let mine: Vec<_> = b.edges().into_iter().take(MOST_EDGES - n as usize).collect();
        let encloses = matches!(b, Barrier::Enclosure(_)) as u32;
        barriers.extend([n, mine.len() as u32, encloses, 0].iter().flat_map(|w| w.to_le_bytes()));
        for e in &mine {
            let f = [e.a.x, e.a.y, e.b.x, e.b.y, e.normal.x, e.normal.y, e.restitution, 0.0];
            edges.extend(f.iter().flat_map(|v| v.to_le_bytes()));
        }
        n += mine.len() as u32;
    }
    let count = (barriers.len() / 16) as u32;
    edges.resize(32 * 16, 0);
    barriers.resize(4 * 16, 0);
    (edges, barriers, n, count)
}

/// Where the field sits on screen: the screen pixel of the sim's (0, 0), and pixels per node
/// spacing.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub origin: [f32; 2],
    pub scale: f32,
}

/// A play field's nodes and particles on the GPU, and its display.
pub struct Field {
    pub count: u32,
    pub capacity: u32,
    columns: u32,
    rows: u32,
    seed: u64,
    physics: Physics,
    params: wgpu::Buffer,
    view: wgpu::Buffer,
    pub particles: wgpu::Buffer,
    pub colors: wgpu::Buffer,
    edges: Vec<u8>,
    barriers: Vec<u8>,
    edge_count: u32,
    barrier_count: u32,
    group: wgpu::BindGroup,
    view_group: wgpu::BindGroup,
    ready: wgpu::ComputePipeline,
    feedback: wgpu::ComputePipeline,
    advance: wgpu::ComputePipeline,
    move_particles: wgpu::ComputePipeline,
    display: wgpu::RenderPipeline,
}

impl Field {
    /// Uploads a play field with `seeds` as its starting particles, room for `room` more.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        physics: &Physics,
        seed: u64,
        seeds: &[(Pos, u32)],
        room: u32,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let (columns, rows) = physics.arrangement.size();
        let (columns, rows) = (columns as u32, rows as u32);
        let nodes = (columns * rows) as u64;
        let capacity = (seeds.len() as u32 + room).min(v3::render::MOST_PARTICLES as u32);
        let count = seeds.len().min(capacity as usize) as u32;

        let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let zeroed = |label, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage: storage,
                mapped_at_creation: false,
            })
        };
        let particles = zeroed("v3 particles", capacity as u64 * PARTICLE_BYTES);
        let start: Vec<u8> = seeds
            .iter()
            .take(count as usize)
            .enumerate()
            .flat_map(|(k, &(p, c))| particle_words(physics, seed, k as u32, p, c))
            .collect();
        let feedback: Vec<wgpu::Buffer> =
            (0..3).map(|_| zeroed("v3 feedback", capacity as u64 * FEEDBACK_BYTES)).collect();
        let node_state = zeroed("v3 nodes", nodes * 8);
        let win = zeroed("v3 folds", nodes * 4);
        let empty: Vec<u8> = (0..nodes).flat_map(|_| v3::render::EMPTY.to_le_bytes()).collect();
        let colors = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("v3 colours"),
            contents: &empty,
            usage: storage,
        });
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("v3 params", PARAMS_BYTES);
        let view = uniform("v3 view", VIEW_BYTES);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let rw = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let uni = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("v3"),
            entries: &[
                entry(0, uni),
                entry(1, rw),
                entry(2, rw),
                entry(3, rw),
                entry(4, rw),
                entry(5, rw),
                entry(6, rw),
                entry(7, rw),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("v3"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3.wgsl").into()),
        });
        let compute = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let buffers = [&params, &particles, &feedback[0], &feedback[1], &feedback[2], &node_state, &win, &colors];
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(k, b)| wgpu::BindGroupEntry { binding: k as u32, resource: b.as_entire_binding() })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("v3"),
            layout: &layout,
            entries: &entries,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3 view"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3view.wgsl").into()),
        });
        let display = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("v3 view"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("v3 view"),
            layout: &display.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: colors.as_entire_binding() },
            ],
        });
        let (edges, barriers, edge_count, barrier_count) = edge_words(physics);
        let field = Self {
            count,
            capacity,
            columns,
            rows,
            seed,
            physics: physics.clone(),
            params,
            view,
            particles,
            colors,
            edges,
            barriers,
            edge_count,
            barrier_count,
            group,
            view_group,
            ready: compute("ready"),
            feedback: compute("feedback"),
            advance: compute("advance"),
            move_particles: compute("particles_run"),
            display,
        };
        queue.write_buffer(&field.particles, 0, &start);
        field.write_params(queue);
        field
    }

    fn write_params(&self, queue: &wgpu::Queue) {
        let mut data: Vec<u8> =
            [self.columns, self.rows, self.count, self.edge_count].iter().flat_map(|w| w.to_le_bytes()).collect();
        data.extend(self.physics.read.to_le_bytes());
        data.extend([0u8; 12]);
        data.extend(&self.edges);
        debug_assert_eq!(data.len() as u64, PARAMS_BYTES);
        queue.write_buffer(&self.params, 0, &data);
    }

    /// Adds particles, as `v3::Sim::add_wanderer` would, while there's room. Returns how many.
    pub fn add(&mut self, queue: &wgpu::Queue, more: &[(Pos, u32)]) -> usize {
        let n = more.len().min((self.capacity - self.count) as usize);
        if n == 0 {
            return 0;
        }
        let data: Vec<u8> = more[..n]
            .iter()
            .enumerate()
            .flat_map(|(k, &(p, c))| particle_words(&self.physics, self.seed, self.count + k as u32, p, c))
            .collect();
        queue.write_buffer(&self.particles, self.count as u64 * PARTICLE_BYTES, &data);
        self.count += n as u32;
        self.write_params(queue);
        n
    }

    /// Lets every node and particle try to run, `passes` times: each pass, the ready nodes update,
    /// then the ready particles.
    pub fn simulate(&self, encoder: &mut wgpu::CommandEncoder, passes: u32) {
        let nodes = (self.columns * self.rows).div_ceil(GROUP);
        let split = |groups: u32| (groups.min(65_535), groups.div_ceil(65_535));
        let steps = [
            (&self.ready, (nodes, 1)),
            (&self.feedback, split((self.count * 3).div_ceil(GROUP))),
            (&self.advance, (nodes, 1)),
            (&self.move_particles, split(self.count.div_ceil(GROUP))),
        ];
        for _ in 0..passes {
            for (pipeline, (x, y)) in steps {
                if x == 0 {
                    continue;
                }
                let mut pass = encoder
                    .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("v3"), timestamp_writes: None });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.group, &[]);
                pass.dispatch_workgroups(x, y, 1);
            }
        }
    }

    /// The CPU reference's node colours, in place of the GPU's own.
    pub fn upload_colors(&self, queue: &wgpu::Queue, colors: &[u32]) {
        let data: Vec<u8> = colors.iter().flat_map(|c| c.to_le_bytes()).collect();
        queue.write_buffer(&self.colors, 0, &data);
    }

    /// Draws the field at `place`, clearing the target to `environment` first.
    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        place: Place,
        environment: u32,
    ) {
        let mut data: Vec<u8> = Vec::new();
        data.extend(place.origin[0].to_le_bytes());
        data.extend(place.origin[1].to_le_bytes());
        data.extend(place.scale.to_le_bytes());
        for w in [environment, self.columns, self.rows, self.edge_count, self.barrier_count] {
            data.extend(w.to_le_bytes());
        }
        data.extend(&self.barriers);
        data.extend(&self.edges);
        debug_assert_eq!(data.len() as u64, VIEW_BYTES);
        queue.write_buffer(&self.view, 0, &data);
        let c = |k: u32| ((environment >> k) & 255) as f64 / 255.0;
        let clear = wgpu::Color { r: c(16), g: c(8), b: c(0), a: 1.0 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("v3 view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.display);
        pass.set_bind_group(0, &self.view_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use v3::play::{PlayField, count, physics, seeds};

    fn words(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer, n: usize) -> Vec<u32> {
        let size = n as u64 * 4;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &readback, 0, size);
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let bytes = slice.get_mapped_range().expect("mapped").to_vec();
        bytes.chunks(4).map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes"))).collect()
    }

    /// Reads back every particle's position, heading and phase.
    fn particles(device: &wgpu::Device, queue: &wgpu::Queue, field: &Field) -> Vec<(Pos, Pos, u32)> {
        let size = field.count as u64 * PARTICLE_BYTES;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&field.particles, 0, &readback, 0, size);
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let bytes = slice.get_mapped_range().expect("mapped").to_vec();
        let f = |b: &[u8], k: usize| f32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
        bytes
            .chunks(PARTICLE_BYTES as usize)
            .map(|b| (Pos::new(f(b, 0), f(b, 1)), Pos::new(f(b, 2), f(b, 3)), f(b, 7).to_bits()))
            .collect()
    }

    /// The GPU's nodes and particles follow the CPU reference: after each run of passes, every
    /// particle is where the reference has it, at the same phase. Needs a GPU, so it is skipped
    /// by default: `cargo test -p sand -- --ignored`.
    #[test]
    #[ignore]
    fn verification_v3_gpu_matches_reference() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        for field_kind in PlayField::ALL {
            let physics = physics(field_kind, 48, 30);
            let seeded = seeds(&physics, count(4, 48 * 30), 5);
            let mut sim = v3::Sim::new(physics.clone(), 5, |_| 0);
            for &(p, c) in &seeded {
                sim.add_wanderer(p, c);
            }
            let mut field = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &physics, 5, &seeded, 64);
            let more: Vec<(Pos, u32)> = (0..20).map(|k| (Pos::new(20.0 + k as f32 * 0.05, 12.0), 0xffffff)).collect();
            let mut passes = 0;
            let mut colors = vec![v3::render::EMPTY; sim.nodes.len()];
            for chunk in [1, 1, 3, 10, 25] {
                if passes == 5 {
                    // Particles added along the way join both.
                    for &(p, c) in &more {
                        sim.add_wanderer(p, c);
                    }
                    field.add(&queue, &more);
                }
                let mut encoder = device.create_command_encoder(&Default::default());
                field.simulate(&mut encoder, chunk);
                queue.submit([encoder.finish()]);
                for _ in 0..chunk {
                    sim.pass_drawing(&mut colors);
                }
                passes += chunk;
                let gpu = particles(&device, &queue, &field);
                assert_eq!(gpu.len(), sim.particles.len());
                for (j, (p, (at, heading, phase))) in sim.particles.iter().zip(gpu).enumerate() {
                    assert_eq!(p.phase, phase, "{field_kind:?}, after {passes} passes, particle {j}'s phase");
                    let off = p.position.distance(at).max(p.heading.distance(heading));
                    assert!(
                        off < 1e-3,
                        "{field_kind:?}, after {passes} passes, particle {j}: {:?} vs {at:?}",
                        p.position
                    );
                }
                // And render: each node picked the same winner.
                assert_eq!(
                    words(&device, &queue, &field.colors, colors.len()),
                    colors,
                    "{field_kind:?}, after {passes}"
                );
            }
        }
    }
}
