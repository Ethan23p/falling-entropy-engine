//! v3.05 on the GPU (`v3packets.wgsl`), mirroring `v3::packet::World::pass`: headless packets,
//! each a copy in every node of its locale, every node with its own bounded store. Drawn by
//! `v3packetsview.wgsl`: the CPU reference uploads its node colours into the
//! same buffer the GPU's nodes fold into.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use engine::wgpu;
use v3::packet::{Packet, World};

/// One copy: position, intention, heading, colour, phase, age and its node's feedback (a word and
/// a point).
const COPY_BYTES: u64 = 48;
/// A stepped copy: the copy and the intention it was held under.
const STEPPED_BYTES: u64 = COPY_BYTES + 8;
const ARRIVAL_BYTES: u64 = COPY_BYTES + 8;
const MOST_ARRIVALS: u32 = 4096;
const GROUP: u32 = 64;
const TALLY_BYTES: u64 = 64;

/// Where the field sits on screen: the screen pixel of the sim's (0, 0), and pixels per node
/// spacing.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub origin: [f32; 2],
    pub scale: f32,
}

fn copy_words(p: &Packet) -> [u32; 12] {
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
        0,
        0,
        0,
    ]
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The packets alive, read back from the GPU's tally a frame or two late: an observer.
struct Tally {
    buffer: wgpu::Buffer,
    /// 0 idle, 1 copied, 2 mapping.
    stage: u8,
    mapped: Arc<AtomicU32>,
    /// Packets placed by the batch the tally in flight counts, and the passes run by its end.
    placed: usize,
    passes: u32,
}

/// What the GPU's last counted pass did, copy by copy: an observer's diagnosis.
#[derive(Clone, Copy, Debug, Default)]
pub struct Census {
    pub held: u32,
    pub stepped: u32,
    pub waiting: u32,
    pub lost: u32,
    pub remembered: u32,
    pub over: u32,
    /// Of the lost copies' locale nodes without feedback: holding no copy at its position, one at
    /// its position but another phase, or one with a feedback word that doesn't match; and the
    /// largest such word, wanted word, node phase and packet phase + 1 seen.
    pub absent: u32,
    pub other_phase: u32,
    pub mismatched: u32,
    pub words: [u32; 4],
}

/// A play field's nodes and the packets they hold, on the GPU, and its display.
pub struct Field {
    /// Packets placed this frame, waiting for the next pass.
    arrivals: Vec<Packet>,
    /// The field's geometry (which nodes exist), for placing arrivals.
    geometry: World,
    /// Packets a node can hold.
    pub capacity: u32,
    pub passes: u32,
    /// Packets placed so far (seeds and arrivals).
    pub placed: usize,
    /// The latest count read back: packets alive, and placed by then.
    pub alive: Option<(usize, usize)>,
    /// The latest count's diagnosis of the pass.
    pub census: Census,
    /// The first counted pass that lost copies or packets: after how many passes, and its census.
    pub trouble: Option<(u32, Census)>,
    /// The physics of meetings between colours; read every batch.
    pub rules: v3::colour::Rules,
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
    pub counts: wgpu::Buffer,
    arrival_buffer: wgpu::Buffer,
    tally: wgpu::Buffer,
    readback: Tally,
    group: wgpu::BindGroup,
    view_group: wgpu::BindGroup,
    pipelines: [wgpu::ComputePipeline; 4],
    display: wgpu::RenderPipeline,
}

impl Field {
    /// How many bytes the largest store takes for a field of `nodes` nodes holding `capacity`
    /// each: it must fit the device's storage limits.
    pub fn store_bytes(nodes: usize, capacity: usize) -> u64 {
        nodes as u64 * capacity as u64 * STEPPED_BYTES
    }

    /// Uploads `world` (its nodes and the copies they hold). Fails if the stores don't fit the
    /// device.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        world: &World,
    ) -> Result<Self, String> {
        use wgpu::util::DeviceExt;
        let n = world.nodes.len();
        let capacity = world.capacity as u32;
        let limits = device.limits();
        let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        let bytes = Self::store_bytes(n, world.capacity);
        if bytes > most {
            return Err(format!("the node stores need {} MB, more than this GPU's {} MB", bytes >> 20, most >> 20));
        }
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
        let copies = zeroed("v3 copies", n as u64 * capacity as u64 * COPY_BYTES);
        for (i, m) in world.nodes.iter().enumerate() {
            assert!(m.held.len() <= world.capacity, "node {i} holds more than its capacity");
            if !m.held.is_empty() {
                let data: Vec<u32> = m.held.iter().flat_map(copy_words).collect();
                queue.write_buffer(&copies, i as u64 * capacity as u64 * COPY_BYTES, &words(&data));
            }
        }
        let stepped = zeroed("v3 stepped", bytes);
        let count_words: Vec<u32> =
            world.nodes.iter().map(|m| m.held.len() as u32).chain(std::iter::repeat_n(0, n)).collect();
        let counts = init("v3 packet counts", &words(&count_words));
        let arrival_buffer = zeroed("v3 packet arrivals", 3 * MOST_ARRIVALS as u64 * ARRIVAL_BYTES);
        let tally = zeroed("v3 packet tally", TALLY_BYTES);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("v3 packet tally readback"),
            size: TALLY_BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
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
        let buffers = [&params, &nodes, &colors, &copies, &stepped, &counts, &arrival_buffer, &tally];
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
            source: wgpu::ShaderSource::Wgsl(include_str!("v3packetsview.wgsl").into()),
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
        let pipelines = ["ready", "publish", "step", "remember"].map(compute);
        Ok(Self {
            arrivals: Vec::new(),
            geometry,
            capacity,
            passes: world.nodes.first().map_or(0, |m| m.phase),
            placed: world.placed,
            alive: None,
            census: Census::default(),
            trouble: None,
            rules: world.rules,
            params,
            view,
            nodes,
            colors,
            copies,
            _stepped: stepped,
            counts,
            arrival_buffer,
            tally,
            readback: Tally { buffer: readback, stage: 0, mapped: Arc::new(AtomicU32::new(0)), placed: 0, passes: 0 },
            group,
            view_group,
            pipelines,
            display,
        })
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
        self.placed += 1;
        true
    }

    /// Runs `passes` passes, all in one submission: the first takes in any arrivals. Counts the
    /// packets alive after the last, if the count isn't still on its way back.
    pub fn simulate(&mut self, queue: &wgpu::Queue, device: &wgpu::Device, passes: u32) {
        self.poll(device);
        if passes == 0 {
            return;
        }
        // (node, packet) for each node of each arrival's locale, by node, then arrival.
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (a, p) in self.arrivals.iter().enumerate() {
            pairs.extend(self.geometry.locale(p).into_iter().map(|k| (k, a)));
        }
        pairs.sort();
        let data: Vec<u32> = pairs
            .iter()
            .flat_map(|&(k, a)| {
                let mut out = copy_words(&self.arrivals[a]).to_vec();
                out.extend([k as u32, 0]);
                out
            })
            .collect();
        if !data.is_empty() {
            queue.write_buffer(&self.arrival_buffer, 0, &words(&data));
        }
        let (columns, rows) = (self.geometry.columns, self.geometry.rows);
        let (convert, collide) = (self.rules.convert, self.rules.collide as u32);
        let params = [columns, rows, self.capacity, pairs.len() as u32, self.passes, convert, collide, 0];
        queue.write_buffer(&self.params, 0, &words(&params));
        let groups = (columns * rows).div_ceil(GROUP);
        let mut encoder = device.create_command_encoder(&Default::default());
        let count = self.readback.stage == 0;
        for pass in 0..passes {
            if count && pass + 1 == passes {
                encoder.clear_buffer(&self.tally, 0, None);
            }
            for pipeline in &self.pipelines {
                let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("v3 packets"),
                    timestamp_writes: None,
                });
                cp.set_pipeline(pipeline);
                cp.set_bind_group(0, &self.group, &[]);
                cp.dispatch_workgroups(groups, 1, 1);
            }
        }
        if count {
            encoder.copy_buffer_to_buffer(&self.tally, 0, &self.readback.buffer, 0, TALLY_BYTES);
            self.readback.stage = 1;
            self.readback.placed = self.placed;
            self.readback.passes = self.passes + passes;
        }
        queue.submit([encoder.finish()]);
        self.passes += passes;
        self.arrivals.clear();
    }

    /// Moves the count of packets alive along; call once a frame.
    fn poll(&mut self, device: &wgpu::Device) {
        let r = &mut self.readback;
        match r.stage {
            1 => {
                r.mapped.store(0, Ordering::Release);
                let mapped = r.mapped.clone();
                r.buffer.slice(..).map_async(wgpu::MapMode::Read, move |res| {
                    mapped.store(if res.is_ok() { 1 } else { 2 }, Ordering::Release)
                });
                r.stage = 2;
            }
            2 => {
                // Natively, map callbacks run only when the device is polled; on the web, by themselves.
                let _ = device.poll(wgpu::PollType::Poll);
                match r.mapped.load(Ordering::Acquire) {
                    0 => {}
                    1 => {
                        let tally: Option<Vec<u32>> = r
                            .buffer
                            .slice(..)
                            .get_mapped_range()
                            .ok()
                            .map(|b| b.as_chunks::<4>().0.iter().map(|&w| u32::from_le_bytes(w)).collect());
                        r.buffer.unmap();
                        r.stage = 0;
                        if let Some(t) = tally {
                            self.alive = Some((t[0] as usize, r.placed));
                            self.census = Census {
                                held: t[1],
                                stepped: t[2],
                                waiting: t[3],
                                lost: t[4],
                                remembered: t[5],
                                over: t[6],
                                absent: t[7],
                                other_phase: t[8],
                                mismatched: t[9],
                                words: [t[10], t[11], t[12], t[13]],
                            };
                            let c = self.census;
                            if self.trouble.is_none() && (c.lost > 0 || c.over > 0 || (t[0] as usize) < r.placed) {
                                self.trouble = Some((r.passes, c));
                            }
                        }
                    }
                    _ => r.stage = 0,
                }
            }
            _ => {}
        }
    }

    /// Packets destroyed by a node's bound, as of the latest count.
    pub fn destroyed(&self) -> usize {
        self.alive.map_or(0, |(alive, placed)| placed.saturating_sub(alive))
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
    use v3::play::{PlayField, count, packets, packets_holding};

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

    /// Waits for the GPU's count of packets alive.
    fn alive(gpu: &mut Field, queue: &wgpu::Queue, device: &wgpu::Device) -> usize {
        gpu.alive = None;
        while gpu.alive.is_none() {
            gpu.simulate(queue, device, 0);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        gpu.alive.expect("counted").0
    }

    /// The GPU follows the CPU reference: after each run of passes, every node holds the same
    /// copies in the same order (positions, headings within 1e-4; colours, phases and ages
    /// equal), every node's phase, colour and mix match, and as many packets are alive. With
    /// room to spare, and with nodes so small they overflow. Needs a GPU:
    /// `cargo test -p sand -- --ignored`.
    #[test]
    #[ignore]
    fn verification_v3_packets_gpu_matches_reference() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        for capacity in [v3::packet::CAPACITY, 6] {
            for kind in PlayField::ALL {
                let mut cpu = packets_holding(kind, 48, 30, count(4, 48 * 30), 5, capacity);
                let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu).expect("fits");
                let mut passes = 0;
                for chunk in [1, 1, 3, 10, 25, 60, 100] {
                    if passes == 5 {
                        for k in 0..40 {
                            let heading = v3::heading(2, k, 0.25);
                            let p = Packet::new(
                                Pos::new(12.0 + k as f32 * 0.07, 12.0),
                                heading,
                                v3::colour::PALETTE[k as usize % 5],
                            );
                            assert_eq!(cpu.arrive(p), gpu.arrive(p));
                        }
                    }
                    gpu.simulate(&queue, &device, chunk);
                    for _ in 0..chunk {
                        cpu.pass();
                    }
                    passes += chunk;
                    let at = format!("capacity {capacity}, {kind:?}, after {passes}");
                    let n = cpu.nodes.len();
                    let nodes = read(&device, &queue, &gpu.nodes, n as u64 * 16);
                    let counts = read(&device, &queue, &gpu.counts, n as u64 * 4);
                    let copies = read(&device, &queue, &gpu.copies, n as u64 * capacity as u64 * COPY_BYTES);
                    let colors = read(&device, &queue, &gpu.colors, n as u64 * 8);
                    for (i, m) in cpu.nodes.iter().enumerate() {
                        assert_eq!(nodes[i * 4], m.phase, "{at}, node {i}: phase");
                        assert_eq!(counts[i] as usize, m.held.len(), "{at}, node {i}: copies");
                        for (o, p) in m.held.iter().enumerate() {
                            let start = (i * capacity + o) * 12;
                            let w = &copies[start..start + 12];
                            let f = |k: usize| f32::from_bits(w[k]);
                            let off = p
                                .position
                                .distance(Pos::new(f(0), f(1)))
                                .max(p.intention.distance(Pos::new(f(2), f(3))))
                                .max(p.heading.distance(Pos::new(f(4), f(5))));
                            assert!(off < 1e-4, "{at}, node {i}, copy {o}: {p:?} vs {w:?}");
                            assert_eq!(
                                (p.color, p.phase, p.age),
                                (w[6], w[7], w[8]),
                                "{at}, node {i}: {p:?} vs {:?}",
                                (f(0), f(1), w[0], w[1], p.position.x.to_bits(), p.position.y.to_bits())
                            );
                        }
                        assert_eq!((colors[i], colors[n + i]), (m.color, m.mix), "{at}, node {i}");
                    }
                    assert_eq!(alive(&mut gpu, &queue, &device), cpu.total(), "{at}: alive");
                    assert_eq!(gpu.destroyed(), cpu.destroyed(), "{at}: destroyed");
                }
                println!("verification v3 packets: capacity {capacity}, {kind:?}: {} destroyed", cpu.destroyed());
            }
        }
    }

    /// How long a pass takes on this machine's GPU at three levels of the default Bolt field: a
    /// measure, never a failure. `cargo test -p sand --release -- --ignored measure_v3_packets --nocapture`.
    #[test]
    #[ignore]
    fn measure_v3_packets_pass() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let descriptor = wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).expect("device");
        let (columns, rows) = (240, 240);
        for level in [0, 3, 5] {
            let cpu = packets(PlayField::Bolt, columns, rows, count(level, (columns * rows) as usize), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu).expect("fits");
            gpu.simulate(&queue, &device, 2);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let started = std::time::Instant::now();
            gpu.simulate(&queue, &device, 10);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let ms = started.elapsed().as_secs_f64() * 100.0;
            println!("measure v3 packets pass: {columns}x{rows}, level {level}: {ms:.1} ms");
        }
    }

    /// How many packets stay alive on this machine's GPU, pass by pass, against the CPU
    /// reference: a measure, never a failure. `cargo test -p sand --release -- --ignored
    /// measure_v3_packets_alive --nocapture`.
    #[test]
    #[ignore]
    fn measure_v3_packets_alive() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        println!("measure v3 packets alive: adapter {:?}", adapter.get_info());
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        for (kind, size, level) in [(PlayField::Basic, 30, 0), (PlayField::Basic, 60, 0), (PlayField::Bolt, 60, 3)] {
            let mut cpu = packets(kind, size, size, count(level, (size * size) as usize), 5);
            let mut gpu = Field::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &cpu).expect("fits");
            let mut line = format!("{kind:?} {size}x{size} level {level}: placed {}", cpu.placed);
            let mut done = 0;
            for at in [1, 2, 3, 5, 10, 30, 100] {
                gpu.simulate(&queue, &device, at - done);
                for _ in done..at {
                    cpu.pass();
                }
                done = at;
                let n = cpu.nodes.len();
                let counts = read(&device, &queue, &gpu.counts, n as u64 * 8);
                let held: u32 = counts[..n].iter().sum();
                let stepped: u32 = counts[n..].iter().sum();
                let cpu_held: usize = cpu.nodes.iter().map(|m| m.held.len()).sum();
                let alive = alive(&mut gpu, &queue, &device);
                line += &format!(
                    "; after {at}: alive {alive} (cpu {}), copies {held} (cpu {cpu_held}), stepped {stepped}",
                    cpu.total()
                );
            }
            println!("measure v3 packets alive: {line}");
        }
    }
}
