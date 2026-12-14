//! v3.04 on the GPU (`v3packets.wgsl`), mirroring `v3::packet::World::pass`: headless packets,
//! each a copy in every node of its locale. Drawn by v03.02's display (`v3hostedview.wgsl`): the
//! CPU reference uploads its node colours into the same buffer the GPU's nodes fold into.

use engine::wgpu;
use v3::packet::{Packet, World};

/// One copy: the packet (10 words), its holder, and its holder's feedback (5 words), padded.
const COPY_BYTES: u64 = 64;
const ARRIVAL_BYTES: u64 = COPY_BYTES + 16;
const MOST_ARRIVALS: u32 = 4096;
const GROUP: u32 = 256;

pub use crate::v3gpu::Place;

fn copy_words(p: &Packet, holder: u32) -> [u32; 16] {
    [
        p.position.x.to_bits(),
        p.position.y.to_bits(),
        p.intention.x.to_bits(),
        p.intention.y.to_bits(),
        p.heading.x.to_bits(),
        p.heading.y.to_bits(),
        p.color,
        p.phase,
        p.age,
        holder,
        0,
        0,
        0,
        0,
        0,
        0,
    ]
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A play field's nodes and the packets they hold, on the GPU, and its display.
pub struct Field {
    /// Packets placed this frame, waiting for the next pass.
    arrivals: Vec<Packet>,
    /// The field's geometry (which nodes exist), for placing arrivals.
    geometry: World,
    /// Room for copies.
    pub capacity: u32,
    /// Which half of the ranges is current, and the passes run.
    half: u32,
    pub passes: u32,
    /// The physics of meetings between colours; read every pass.
    pub rules: v3::hosted::Rules,
    params: wgpu::Buffer,
    view: wgpu::Buffer,
    /// Read back by the parity test.
    #[cfg_attr(not(test), allow(dead_code))]
    pub nodes: wgpu::Buffer,
    pub colors: wgpu::Buffer,
    /// Read back by the parity test.
    #[cfg_attr(not(test), allow(dead_code))]
    pub copies: wgpu::Buffer,
    /// Held for the bind group's sake.
    _stepped: wgpu::Buffer,
    /// Read back by the parity test.
    #[cfg_attr(not(test), allow(dead_code))]
    pub ranges: wgpu::Buffer,
    /// Held for the bind group's sake.
    _scan: wgpu::Buffer,
    arrival_buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    view_group: wgpu::BindGroup,
    pipelines: [wgpu::ComputePipeline; 8],
    display: wgpu::RenderPipeline,
}

impl Field {
    /// Uploads `world` (its nodes and the copies they hold), with room for `room` more packets.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        world: &World,
        room: u32,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let n = world.nodes.len();
        let held: u32 = world.nodes.iter().map(|n| n.held.len() as u32).sum();
        // Each packet is held by up to three nodes.
        let capacity = held + room * 3 + 1024;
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
        let node_words: Vec<u32> = world
            .nodes
            .iter()
            .flat_map(|m| [m.phase, m.present as u32, m.bound.x.to_bits(), m.bound.y.to_bits()])
            .collect();
        let nodes = init("v3 packet nodes", &words(&node_words));
        let color_words: Vec<u32> =
            world.nodes.iter().map(|m| m.color).chain(world.nodes.iter().map(|m| m.mix)).collect();
        let colors = init("v3 packet colours", &words(&color_words));
        let copies = zeroed("v3 copies", capacity as u64 * COPY_BYTES);
        let start: Vec<u32> = world
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(i, m)| m.held.iter().flat_map(move |p| copy_words(p, i as u32)))
            .collect();
        queue.write_buffer(&copies, 0, &words(&start));
        let stepped = zeroed("v3 stepped", capacity as u64 * COPY_BYTES);
        let mut range_words = Vec::with_capacity(n * 4);
        let mut at = 0u32;
        for m in &world.nodes {
            range_words.extend([at, m.held.len() as u32]);
            at += m.held.len() as u32;
        }
        range_words.resize(n * 4, 0);
        let ranges = init("v3 packet ranges", &words(&range_words));
        let blocks = n.div_ceil(GROUP as usize);
        let mut scan_words = vec![0u32; n + blocks + 1];
        scan_words[n + blocks] = held;
        let scan = init("v3 packet scan", &words(&scan_words));
        let arrival_buffer = zeroed("v3 packet arrivals", 3 * MOST_ARRIVALS as u64 * ARRIVAL_BYTES);
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("v3 packet params", 32);
        let view = uniform("v3 packet view", 32);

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
        entries.extend((1..=7).map(|b| entry(b, rw)));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("v3 packets"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("v3 packets"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3 packets"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3packets.wgsl").into()),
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
        let buffers = [&params, &nodes, &colors, &copies, &stepped, &ranges, &scan, &arrival_buffer];
        let group_entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(k, buf)| wgpu::BindGroupEntry { binding: k as u32, resource: buf.as_entire_binding() })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("v3 packets"),
            layout: &layout,
            entries: &group_entries,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("v3 packets view"),
            source: wgpu::ShaderSource::Wgsl(include_str!("v3hostedview.wgsl").into()),
        });
        let display = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("v3 packets view"),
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
            label: Some("v3 packets view"),
            layout: &display.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: nodes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: colors.as_entire_binding() },
            ],
        });
        let mut geometry = world.clone();
        for m in &mut geometry.nodes {
            m.held.clear();
            m.feedback.clear();
        }
        let pipelines =
            ["ready", "resolve", "fold", "step", "count", "scan_blocks", "scan_totals", "fill"].map(compute);
        Self {
            arrivals: Vec::new(),
            geometry,
            capacity,
            half: 0,
            passes: 0,
            rules: world.rules,
            params,
            view,
            nodes,
            colors,
            copies,
            _stepped: stepped,
            ranges,
            _scan: scan,
            arrival_buffer,
            group,
            view_group,
            pipelines,
            display,
        }
    }

    /// Which half of the ranges is current.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn half(&self) -> u32 {
        self.half
    }

    /// Places a packet from outside, where nodes are: its locale takes it in on the next pass, at
    /// the phase its nodes are at (every node advances each pass, so that's the passes run).
    pub fn arrive(&mut self, mut p: Packet) -> bool {
        let lives = |q: v3::Pos| self.geometry.nodes[self.geometry.nearest(q)[0]].present;
        let pairs: usize = self.arrivals.iter().map(|a| self.geometry.locale(a).len()).sum();
        let locale = self.geometry.locale(&p);
        if locale.is_empty()
            || !lives(p.position)
            || !lives(p.intention)
            || pairs + locale.len() > 3 * MOST_ARRIVALS as usize
        {
            return false;
        }
        p.phase = self.passes;
        self.arrivals.push(p);
        true
    }

    /// Runs `passes` passes: the first takes in any arrivals.
    pub fn simulate(&mut self, queue: &wgpu::Queue, device: &wgpu::Device, passes: u32) {
        // (node, packet) for each node of each arrival's locale, by node, then arrival.
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (a, p) in self.arrivals.iter().enumerate() {
            pairs.extend(self.geometry.locale(p).into_iter().map(|k| (k, a)));
        }
        pairs.sort();
        let data: Vec<u32> = pairs
            .iter()
            .flat_map(|&(k, a)| {
                let mut out = copy_words(&self.arrivals[a], k as u32).to_vec();
                out.extend([k as u32, 0, 0, 0]);
                out
            })
            .collect();
        if !data.is_empty() {
            queue.write_buffer(&self.arrival_buffer, 0, &words(&data));
        }
        let (columns, rows) = (self.geometry.columns, self.geometry.rows);
        let node_groups = (columns * rows).div_ceil(GROUP);
        let copy_groups = self.capacity.div_ceil(GROUP);
        let copy_grid = (copy_groups.min(65_535), copy_groups.div_ceil(65_535));
        for pass in 0..passes {
            let arrivals = if pass == 0 { pairs.len() as u32 } else { 0 };
            let (convert, collide) = (self.rules.convert, self.rules.collide as u32);
            let params = [columns, rows, self.half, arrivals, convert, collide, self.capacity, 0];
            // Each pass reads its own params, so it gets its own submission.
            queue.write_buffer(&self.params, 0, &words(&params));
            let mut encoder = device.create_command_encoder(&Default::default());
            let grids = [
                (node_groups, 1),
                copy_grid,
                (node_groups, 1),
                copy_grid,
                (node_groups, 1),
                (node_groups, 1),
                (1, 1),
                (node_groups, 1),
            ];
            for (pipeline, (x, y)) in self.pipelines.iter().zip(grids) {
                let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("v3 packets"),
                    timestamp_writes: None,
                });
                cp.set_pipeline(pipeline);
                cp.set_bind_group(0, &self.group, &[]);
                cp.dispatch_workgroups(x, y, 1);
            }
            queue.submit([encoder.finish()]);
            self.half = 1 - self.half;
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
            label: Some("v3 packets view"),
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
    use v3::play::{PlayField, count, packets};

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
    /// copies in the same order (positions, intentions and headings within 1e-4; colours, phases
    /// and ages equal), and every node's phase, colour and mix match. Needs a GPU:
    /// `cargo test -p sand -- --ignored`.
    #[test]
    #[ignore]
    fn verification_v3_packets_gpu_matches_reference() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        for kind in PlayField::ALL {
            let mut cpu = packets(kind, 48, 30, count(4, 48 * 30), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu, 256);
            let mut passes = 0;
            for chunk in [1, 1, 3, 10, 25, 60] {
                if passes == 5 {
                    for k in 0..40 {
                        let heading = v3::heading(2, k, 0.25);
                        let p = Packet::new(
                            Pos::new(12.0 + k as f32 * 0.07, 12.0),
                            heading,
                            v3::hosted::PALETTE[k as usize % 5],
                        );
                        assert_eq!(cpu.arrive(p), gpu.arrive(p));
                    }
                }
                gpu.simulate(&queue, &device, chunk);
                for _ in 0..chunk {
                    cpu.pass();
                }
                passes += chunk;
                let n = cpu.nodes.len();
                let nodes = read(&device, &queue, &gpu.nodes, n as u64 * 16);
                let ranges = read(&device, &queue, &gpu.ranges, n as u64 * 16);
                let held: usize = cpu.nodes.iter().map(|m| m.held.len()).sum();
                let copies = read(&device, &queue, &gpu.copies, held as u64 * COPY_BYTES);
                let colors = read(&device, &queue, &gpu.colors, n as u64 * 8);
                let half = gpu.half() as usize;
                for (i, m) in cpu.nodes.iter().enumerate() {
                    assert_eq!(nodes[i * 4], m.phase, "{kind:?}, after {passes}, node {i}: phase");
                    let (start, len) = (ranges[(half * n + i) * 2] as usize, ranges[(half * n + i) * 2 + 1] as usize);
                    assert_eq!(len, m.held.len(), "{kind:?}, after {passes}, node {i}: copies");
                    for (o, p) in m.held.iter().enumerate() {
                        let w = &copies[(start + o) * 16..(start + o) * 16 + 16];
                        let f = |k: usize| f32::from_bits(w[k]);
                        let off = p
                            .position
                            .distance(Pos::new(f(0), f(1)))
                            .max(p.intention.distance(Pos::new(f(2), f(3))))
                            .max(p.heading.distance(Pos::new(f(4), f(5))));
                        assert!(off < 1e-4, "{kind:?}, after {passes}, node {i}, copy {o}: {p:?} vs {w:?}");
                        assert_eq!((p.color, p.phase, p.age), (w[6], w[7], w[8]), "{kind:?}, after {passes}, node {i}");
                    }
                    assert_eq!((colors[i], colors[n + i]), (m.color, m.mix), "{kind:?}, after {passes}, node {i}");
                }
            }
        }
    }

    /// How long a pass takes on this machine's GPU at each level of the full Bolt field: a
    /// measure, never a failure. `cargo test -p sand --release -- --ignored measure_v3_packets --nocapture`.
    #[test]
    #[ignore]
    fn measure_v3_packets_pass() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let descriptor = wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).expect("device");
        let (columns, rows) = v3::play::SIZE;
        for level in [0, 3] {
            let cpu = packets(PlayField::Bolt, columns, rows, count(level, (columns * rows) as usize), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu, 0);
            gpu.simulate(&queue, &device, 2);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let started = std::time::Instant::now();
            gpu.simulate(&queue, &device, 10);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let ms = started.elapsed().as_secs_f64() * 100.0;
            println!("measure v3 packets pass: level {level}: {ms:.1} ms");
        }
    }
}
