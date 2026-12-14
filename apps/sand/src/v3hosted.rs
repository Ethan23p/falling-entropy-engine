//! v03.02 on the GPU (`v3hosted.wgsl`), mirroring `v3::hosted::World::pass`, and the display
//! both share (`v3hostedview.wgsl`): the CPU reference uploads its node colours into the same
//! buffer the GPU's nodes fold into.

use engine::wgpu;
use v3::hosted::{Particle, World};

const PARTICLE_BYTES: u64 = 24;
const ARRIVAL_BYTES: u64 = 32;
const MOST_ARRIVALS: u32 = 4096;
const GROUP: u32 = 256;

pub use crate::v3gpu::Place;

fn particle_bytes(p: &Particle) -> [u8; 24] {
    let mut out = [0u8; 24];
    let words = [
        p.position.x.to_bits(),
        p.position.y.to_bits(),
        p.heading.x.to_bits(),
        p.heading.y.to_bits(),
        p.color,
        p.phase,
    ];
    for (k, w) in words.iter().enumerate() {
        out[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A play field's nodes and the particles they hold, on the GPU, and its display.
pub struct Field {
    /// The particles held, and the room for them.
    pub total: u32,
    pub capacity: u32,
    /// The field's geometry (which nodes exist, their bound fields), for placing arrivals.
    geometry: World,
    arrivals: Vec<Particle>,
    /// Which of the two particle arrays is current, and the passes run.
    flip: bool,
    pub passes: u32,
    /// The physics of meetings between colours; read every pass.
    pub rules: v3::hosted::Rules,
    params: wgpu::Buffer,
    view: wgpu::Buffer,
    /// Held for the bind groups' sake.
    _nodes: wgpu::Buffer,
    pub colors: wgpu::Buffer,
    /// Read back only by the parity test.
    #[cfg_attr(not(test), allow(dead_code))]
    pub particles: [wgpu::Buffer; 2],
    #[cfg_attr(not(test), allow(dead_code))]
    pub ranges: [wgpu::Buffer; 2],
    arrival_buffer: wgpu::Buffer,
    groups: [wgpu::BindGroup; 2],
    view_group: wgpu::BindGroup,
    ready: wgpu::ComputePipeline,
    step: wgpu::ComputePipeline,
    pull: wgpu::ComputePipeline,
    scan_blocks: wgpu::ComputePipeline,
    scan_totals: wgpu::ComputePipeline,
    fill: wgpu::ComputePipeline,
    display: wgpu::RenderPipeline,
}

impl Field {
    /// Uploads `world` (its nodes and the particles they hold), with room for `room` more.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        world: &World,
        room: u32,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let n = world.nodes() as u64;
        let total = world.particles.len() as u32;
        let capacity = total + room;
        let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let init = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: storage,
            })
        };
        let zeroed = |label, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage: storage,
                mapped_at_creation: false,
            })
        };
        let node_words: Vec<u32> = (0..world.nodes())
            .flat_map(|i| {
                [world.phase[i], world.present[i] as u32, world.bound[i].x.to_bits(), world.bound[i].y.to_bits()]
            })
            .collect();
        let nodes = init("v3 nodes", &words(&node_words));
        // Each node's colour, then its mix.
        let colors = init("v3 colours", &words(&[&world.colors[..], &world.mix[..]].concat()));
        let particles = [
            zeroed("v3 particles a", capacity as u64 * PARTICLE_BYTES),
            zeroed("v3 particles b", capacity as u64 * PARTICLE_BYTES),
        ];
        let start: Vec<u8> = world.particles.iter().flat_map(particle_bytes).collect();
        queue.write_buffer(&particles[0], 0, &start);
        let range_words: Vec<u32> = (0..world.nodes()).flat_map(|i| [world.start[i], world.count[i]]).collect();
        let ranges = [init("v3 ranges a", &words(&range_words)), zeroed("v3 ranges b", n * 8)];
        let scan = zeroed("v3 scan", (n + n.div_ceil(GROUP as u64)) * 4);
        let arrival_buffer = zeroed("v3 arrivals", MOST_ARRIVALS as u64 * ARRIVAL_BYTES);
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("v3 params", 32);
        let view = uniform("v3 view", 32);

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
        let mut entries = vec![entry(0, uni)];
        entries.extend((1..=8).map(|b| entry(b, rw)));
        let layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("v3 hosted"), entries: &entries });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("v3 hosted"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3 hosted"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3hosted.wgsl").into()),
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
        let group = |a: usize| {
            let b = 1 - a;
            let buffers = [
                &params,
                &nodes,
                &colors,
                &particles[a],
                &particles[b],
                &ranges[a],
                &ranges[b],
                &scan,
                &arrival_buffer,
            ];
            let entries: Vec<_> = buffers
                .iter()
                .enumerate()
                .map(|(k, buf)| wgpu::BindGroupEntry { binding: k as u32, resource: buf.as_entire_binding() })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("v3 hosted"),
                layout: &layout,
                entries: &entries,
            })
        };
        let groups = [group(0), group(1)];

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3 hosted view"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3hostedview.wgsl").into()),
        });
        let display = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("v3 hosted view"),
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
            label: Some("v3 hosted view"),
            layout: &display.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: nodes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: colors.as_entire_binding() },
            ],
        });
        let mut geometry = world.clone();
        geometry.particles.clear();
        geometry.count.iter_mut().for_each(|c| *c = 0);
        Self {
            total,
            capacity,
            geometry,
            arrivals: Vec::new(),
            flip: false,
            passes: 0,
            rules: world.rules,
            params,
            view,
            _nodes: nodes,
            colors,
            particles,
            ranges,
            arrival_buffer,
            groups,
            view_group,
            ready: compute("ready"),
            step: compute("step"),
            pull: compute("pull"),
            scan_blocks: compute("scan_blocks"),
            scan_totals: compute("scan_totals"),
            fill: compute("fill"),
            display,
        }
    }

    /// The current particle array and ranges (for reading back).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn current(&self) -> usize {
        self.flip as usize
    }

    /// Places a particle from outside: it joins its host on the next pass, if that node exists
    /// and there's room, at the phase its host reaches then. Every node exists from the start at
    /// phase 0 and none is ever behind its neighbours, so each pass advances them all: a host's
    /// phase is the passes run.
    pub fn arrive(&mut self, mut p: Particle) -> bool {
        let h = self.geometry.home(p.position);
        let room = self.total as usize + self.arrivals.len() < self.capacity as usize;
        if !self.geometry.present[h] || !room || self.arrivals.len() >= MOST_ARRIVALS as usize {
            return false;
        }
        p.phase = self.passes + 1;
        self.arrivals.push(p);
        true
    }

    /// Runs `passes` passes: the first takes in any arrivals.
    pub fn simulate(&mut self, queue: &wgpu::Queue, device: &wgpu::Device, passes: u32) {
        let geometry = &self.geometry;
        self.arrivals.sort_by_key(|p| geometry.home(p.position));
        let data: Vec<u8> = self
            .arrivals
            .iter()
            .flat_map(|p| {
                let mut out = particle_bytes(p).to_vec();
                out.extend((geometry.home(p.position) as u32).to_le_bytes());
                out.extend(0u32.to_le_bytes());
                out
            })
            .collect();
        if !data.is_empty() {
            queue.write_buffer(&self.arrival_buffer, 0, &data);
        }
        let (columns, rows) = (self.geometry.columns, self.geometry.rows);
        let nodes = columns * rows;
        let node_groups = nodes.div_ceil(GROUP);
        for pass in 0..passes {
            let arrivals = if pass == 0 { self.arrivals.len() as u32 } else { 0 };
            // Each pass reads its own params, so it gets its own submission.
            let (convert, collide) = (self.rules.convert, self.rules.collide as u32);
            let params = [columns, rows, self.total, arrivals, convert, collide, 0, 0];
            queue.write_buffer(&self.params, 0, &words(&params));
            let mut encoder = device.create_command_encoder(&Default::default());
            let group = &self.groups[self.flip as usize];
            let particle_groups = self.total.div_ceil(GROUP).max(1);
            let steps: [(&wgpu::ComputePipeline, (u32, u32)); 6] = [
                (&self.ready, (node_groups, 1)),
                (&self.step, (particle_groups.min(65_535), particle_groups.div_ceil(65_535))),
                (&self.pull, (node_groups, 1)),
                (&self.scan_blocks, (node_groups, 1)),
                (&self.scan_totals, (1, 1)),
                (&self.fill, (node_groups, 1)),
            ];
            for (pipeline, (x, y)) in steps {
                let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("v3 hosted"),
                    timestamp_writes: None,
                });
                cp.set_pipeline(pipeline);
                cp.set_bind_group(0, group, &[]);
                cp.dispatch_workgroups(x, y, 1);
            }
            queue.submit([encoder.finish()]);
            self.total += arrivals;
            self.flip = !self.flip;
            self.passes += 1;
        }
        if passes > 0 {
            self.arrivals.clear();
        }
    }

    /// The CPU reference's node colours, in place of the GPU's own.
    pub fn upload_colors(&self, queue: &wgpu::Queue, colors: &[u32]) {
        queue.write_buffer(&self.colors, 0, &words(colors));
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
        for f in [place.origin[0], place.origin[1], place.scale] {
            data.extend(f.to_le_bytes());
        }
        data.extend(words(&[environment, self.geometry.columns, self.geometry.rows, 0, 0]));
        queue.write_buffer(&self.view, 0, &data);
        let c = |k: u32| ((environment >> k) & 255) as f64 / 255.0;
        let clear = wgpu::Color { r: c(16), g: c(8), b: c(0), a: 1.0 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("v3 hosted view"),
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
    use v3::Pos;
    use v3::play::{PlayField, count, world};

    fn read(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer, bytes: u64) -> Vec<u32> {
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.max(4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &readback, 0, bytes.max(4));
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let bytes = slice.get_mapped_range().expect("mapped").to_vec();
        bytes.chunks(4).map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes"))).collect()
    }

    /// The GPU follows the CPU reference: after each run of passes, every node holds the same
    /// particles in the same order (positions and headings within 1e-4, phases and colours
    /// equal), and every node's colour matches. Needs a GPU: `cargo test -p sand -- --ignored`.
    #[test]
    #[ignore]
    fn verification_v3_hosted_gpu_matches_reference() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        for kind in PlayField::ALL {
            let mut cpu = world(kind, 48, 30, count(4, 48 * 30), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu, 256);
            let mut passes = 0;
            for chunk in [1, 1, 3, 10, 25, 60] {
                if passes == 5 {
                    for k in 0..40 {
                        let p = Particle {
                            position: Pos::new(12.0 + k as f32 * 0.07, 12.0),
                            heading: v3::heading(2, k, 0.25),
                            color: v3::hosted::PALETTE[k as usize % 5],
                            phase: 0,
                        };
                        assert_eq!(cpu.phase[cpu.home(p.position)], gpu.passes);
                        cpu.arrive(p);
                        assert!(gpu.arrive(p));
                    }
                }
                gpu.simulate(&queue, &device, chunk);
                for _ in 0..chunk {
                    cpu.pass();
                }
                passes += chunk;
                assert_eq!(gpu.total as usize, cpu.total(), "{kind:?}, after {passes}");
                let n = cpu.nodes() as u64;
                let ranges = read(&device, &queue, &gpu.ranges[gpu.current()], n * 8);
                let words = read(&device, &queue, &gpu.particles[gpu.current()], gpu.total as u64 * PARTICLE_BYTES);
                for i in 0..cpu.nodes() {
                    assert_eq!(
                        (ranges[i * 2], ranges[i * 2 + 1]),
                        (cpu.start[i], cpu.count[i]),
                        "{kind:?}, after {passes}, node {i}"
                    );
                }
                for (j, p) in cpu.particles.iter().enumerate() {
                    let w = &words[j * 6..j * 6 + 6];
                    let f = |k: usize| f32::from_bits(w[k]);
                    let off = p.position.distance(Pos::new(f(0), f(1))).max(p.heading.distance(Pos::new(f(2), f(3))));
                    assert!(off < 1e-4, "{kind:?}, after {passes}, particle {j}: {p:?} vs {w:?}");
                    assert_eq!((p.color, p.phase), (w[4], w[5]), "{kind:?}, after {passes}, particle {j}");
                }
                let colors = read(&device, &queue, &gpu.colors, n * 8);
                assert_eq!(colors[..n as usize], cpu.colors, "{kind:?}, after {passes}: colours");
                assert_eq!(colors[n as usize..], cpu.mix, "{kind:?}, after {passes}: mix");
            }
        }
    }

    /// How long a pass takes on this machine's GPU at each level of the full Bolt field: a
    /// measure, never a failure. `cargo test -p sand --release -- --ignored measure_v3_hosted`.
    #[test]
    #[ignore]
    fn measure_v3_hosted_pass() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let descriptor = wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).expect("device");
        let (columns, rows) = v3::play::SIZE;
        for level in [0, 3, 5] {
            let cpu = world(PlayField::Bolt, columns, rows, count(level, (columns * rows) as usize), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu, 0);
            gpu.simulate(&queue, &device, 2);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let started = std::time::Instant::now();
            gpu.simulate(&queue, &device, 10);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let ms = started.elapsed().as_secs_f64() * 100.0;
            println!("measure v3 hosted pass: level {level}, {} particles: {ms:.1} ms", gpu.total);
        }
    }
}
