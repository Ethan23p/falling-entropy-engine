//! How the play field looks, on the GPU: from what its cells publish (and where their packets are) to every
//! pixel. The choices in [`Look`] are apart from each other and from the simulation, so any of them goes with
//! any other: what makes matter, what regions it is drawn in and how fine, how their edges run, and the lattice.
//!
//! Two passes (`look.wgsl`): each region is read once, into a picture with one texel to a region; then every
//! pixel is drawn from that picture, or reads the fields for itself.

use engine::glam::Vec2;
use engine::wgpu;
use v4::{Pos, ROW, Universe};

/// What makes matter, as named in the config and the menu.
pub const SOURCES: &[&str] = &["Density fields", "A ball for each cell", "A ball for each packet"];
pub const FIELDS: usize = 0;
pub const PACKETS: usize = 2;
pub const SHAPES: &[&str] = &["None", "Triangles", "Squares", "Hexagons"];
pub const NONE: usize = 0;
pub const TRIANGLES: usize = 1;
pub const SQUARES: usize = 2;
pub const HEXAGONS: usize = 3;
pub const EDGES: &[&str] = &["Rough", "Rounded", "The fields' own"];
pub const LATTICES: &[&str] = &["None", "Dots at centers", "Dots at corners", "Lines", "Triangles"];

/// The choices. `Default` is what ships.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub source: usize,
    pub shape: usize,
    /// Regions across a cell. Under 1, cells across a region.
    pub fine: f32,
    /// Every other row of squares shifted by half of one.
    pub offset: bool,
    /// Squares as high as they are wide. If not, they are a little lower, in line with the rows of cells.
    pub square: bool,
    pub edges: usize,
    pub round: f32,
    /// How far an edge fades, in cells.
    pub soft: f32,
    /// The local density from which a place is matter. A yellow packet by itself makes a third of 1.
    pub dense: f32,
    /// How large balls are: against what their density field makes of them, or by mass to a power.
    pub ball: f32,
    pub ball_fields: bool,
    pub ball_power: f32,
    /// How far apart balls start to flow together, in cells, and whether those of different colours do.
    pub blend: f32,
    pub blend_all: bool,
    /// How much of the ground shows through thin matter.
    pub shade: f32,
    pub lattice: usize,
    pub lattice_size: f32,
    pub lattice_opacity: f32,
    pub lattice_over: bool,
    /// Half the width of the line where cells end, in cells. 0 is none.
    pub outline: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            source: FIELDS,
            shape: SQUARES,
            fine: 3.0,
            offset: false,
            square: false,
            edges: 0,
            round: 1.0,
            soft: 0.0,
            dense: 0.2,
            ball: 1.0,
            ball_fields: true,
            ball_power: 0.5,
            blend: 0.4,
            blend_all: false,
            shade: 0.0,
            lattice: 1,
            lattice_size: 0.04,
            lattice_opacity: 1.0,
            lattice_over: false,
            outline: 0.0,
        }
    }
}

/// The sizes the menu steps through, as regions across a cell. The config has everything between and beyond.
pub const SIZES: [f32; 12] = [0.125, 0.25, 1.0 / 3.0, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 16.0, 32.0];

/// The next size finer than `fine`, or coarser.
pub fn step(fine: f32, finer: bool) -> f32 {
    let next =
        if finer { SIZES.iter().find(|s| **s > fine * 1.01) } else { SIZES.iter().rev().find(|s| **s < fine * 0.99) };
    next.copied().unwrap_or(fine)
}

/// How large a region is, in cells.
pub fn size_name(fine: f32) -> String {
    let short = |v: f32| format!("{}", (v * 100.0).round() / 100.0);
    match fine {
        _ if (fine - 1.0).abs() < 0.01 => "1 cell".into(),
        _ if fine > 1.0 => format!("1/{} cell", short(fine)),
        _ => format!("{} cells", short(1.0 / fine)),
    }
}

/// The inks that go with a look.
#[derive(Clone, Copy)]
pub struct Inks {
    pub environment: u32,
    pub lattice: u32,
    pub edge: u32,
}

/// One frame, as the shader reads it.
#[derive(Default)]
pub struct Picture {
    look: Vec<u8>,
    cells: Vec<u8>,
    grains: Vec<u8>,
    dims: (u32, u32),
}

/// The most regions either way. Finer than this, they would be smaller than a pixel on any screen.
const MOST: i32 = 4096;
/// The most rings of cells a ball can reach over: more would stall the GPU.
const RINGS: f32 = 4.0;

fn put(out: &mut Vec<u8>, all: &[f32]) {
    all.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

fn put_u(out: &mut Vec<u8>, all: &[u32]) {
    all.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

fn put_i(out: &mut Vec<u8>, all: &[i32]) {
    all.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

impl Picture {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The field with its origin at `origin` on screen and `scale` pixels to a cell. `ground` and `ink` say how
    /// each cell shows, empty and by what it holds, and `grain` how each packet does.
    pub fn of(
        u: &Universe,
        look: &Look,
        (origin, scale): (Vec2, f32),
        inks: Inks,
        ground: impl Fn(usize) -> u32,
        ink: impl Fn(usize) -> u32,
        grain: impl Fn(&v4::Packet) -> u32,
    ) -> Picture {
        let space = u.physics.space;
        let mut out = Picture::default();
        let mut widest: f32 = 0.0;
        let mut first = 0;
        for (i, c) in u.cells.iter().enumerate() {
            let d = c.density();
            let wall = if u.is_wall(i) { 1 << 31 } else { 0 };
            let count = c.cached.len().min(0xffff) as u32;
            put(&mut out.cells, &[d.origin.x, d.origin.y, d.value, d.slope]);
            put_u(&mut out.cells, &[ink(i), ground(i), first, count | wall]);
            first += count;
            for p in &c.cached[..count as usize] {
                let at = space.spot(i) + p.position;
                put(&mut out.grains, &[at.x, at.y, p.mass]);
                put_u(&mut out.grains, &[grain(p)]);
                let mass = if look.source == PACKETS { p.mass } else { d.value };
                widest = widest.max(radius(look, mass, mass * d.slope / d.value.max(1e-6)));
            }
        }
        // No finer than the screen's pixels, and no more than fit.
        let (least, most) = space.extent();
        let long = (most.x - least.x).max(most.y - least.y);
        let size = (1.0 / look.fine.max(1e-3)).max(1.0 / scale).max(3.0 * long / MOST as f32);
        let tall = if look.square && look.shape == SQUARES { 1.0 } else { ROW };
        let (first, last) = if look.shape == TRIANGLES {
            let edge = size / 3f32.sqrt();
            let at = |p: Pos| ((p.x / (edge * ROW)).floor() as i32 * 2, (p.y / edge).floor() as i32);
            (at(least), at(most))
        } else {
            let at = |p: Pos| ((p.x / size).floor() as i32, (p.y / (size * tall)).floor() as i32);
            (at(least), at(most))
        };
        let dims = (last.0 - first.0 + 5, last.1 - first.1 + 5);
        out.dims = (dims.0.clamp(1, 2 * MOST) as u32, dims.1.clamp(1, 2 * MOST) as u32);
        // A region a ball is read for reaches as far as the region does.
        let reach = widest + look.blend.max(0.0) + size.min(1.0) + 0.6;
        let l = &mut out.look;
        put(l, &[origin.x, origin.y, scale, size]);
        put_i(l, &[space.columns as i32, space.rows as i32, first.0 - 2, first.1 - 2]);
        put_u(l, &[out.dims.0, out.dims.1, look.shape as u32, look.source as u32]);
        put(l, &[tall]);
        put_u(l, &[look.offset as u32, look.edges as u32]);
        put(l, &[look.round, look.soft, look.dense, look.ball]);
        put_u(l, &[look.ball_fields as u32]);
        put(l, &[look.ball_power, look.blend.max(0.0)]);
        put_u(l, &[look.blend_all as u32]);
        put(l, &[look.shade]);
        put_u(l, &[look.lattice as u32]);
        put(l, &[look.lattice_size, look.lattice_opacity]);
        put_u(l, &[look.lattice_over as u32, inks.lattice, inks.environment, inks.edge]);
        put(l, &[look.outline]);
        put_i(l, &[reach.ceil().clamp(1.0, RINGS) as i32, 0]);
        out
    }
}

/// How large a ball is, as the shader has it.
fn radius(look: &Look, value: f32, slope: f32) -> f32 {
    if look.ball_fields {
        look.ball * (value - 3.0 * look.dense).max(0.0) / slope.max(1e-6)
    } else {
        look.ball * value.max(1e-6).powf(look.ball_power)
    }
}

/// The pipelines and what they read, made once the GPU is there.
pub struct Painter {
    read: wgpu::RenderPipeline,
    draw: wgpu::RenderPipeline,
    fields: wgpu::BindGroupLayout,
    regions: wgpu::BindGroupLayout,
}

const INK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const GROUND: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Painter {
    pub fn new(gpu: &engine::Gpu) -> Painter {
        let device = gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("look"),
            source: wgpu::ShaderSource::Wgsl(include_str!("look.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let fields = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("look: fields"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, buffer(storage)),
                entry(2, buffer(storage)),
            ],
        });
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let regions = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("look: regions"),
            entries: &[entry(0, texture), entry(1, texture)],
        });
        let pipeline = |name, layouts: &[Option<&wgpu::BindGroupLayout>], targets: &[wgpu::TextureFormat]| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: layouts,
                ..Default::default()
            });
            let targets: Vec<_> = targets.iter().map(|&format| Some(format.into())).collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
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
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let read = pipeline("read_regions", &[Some(&fields)], &[INK, GROUND]);
        let draw = pipeline("draw", &[Some(&fields), Some(&regions)], &[gpu.format]);
        Painter { read, draw, fields, regions }
    }

    /// Records both passes, over the whole of `target`.
    pub fn paint(
        &self,
        gpu: &engine::Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        picture: &Picture,
    ) {
        let device = gpu.device;
        let buffer = |bytes: &[u8], usage| {
            // A buffer can't be empty.
            let size = bytes.len().max(32) as u64;
            let usage = usage | wgpu::BufferUsages::COPY_DST;
            let made =
                device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
            gpu.queue.write_buffer(&made, 0, bytes);
            made
        };
        let look = buffer(&picture.look, wgpu::BufferUsages::UNIFORM);
        let cells = buffer(&picture.cells, wgpu::BufferUsages::STORAGE);
        let grains = buffer(&picture.grains, wgpu::BufferUsages::STORAGE);
        let fields = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("look: fields"),
            layout: &self.fields,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: look.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: cells.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: grains.as_entire_binding() },
            ],
        });
        let most = device.limits().max_texture_dimension_2d;
        let texture = |format| {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("look: regions"),
                size: wgpu::Extent3d {
                    width: picture.dims.0.min(most),
                    height: picture.dims.1.min(most),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            made.create_view(&Default::default())
        };
        let (inks, grounds) = (texture(INK), texture(GROUND));
        let regions = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("look: regions"),
            layout: &self.regions,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&inks) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&grounds) },
            ],
        });
        fn onto(view: &wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'_>> {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("look: read"),
                color_attachments: &[onto(&inks), onto(&grounds)],
                ..Default::default()
            });
            pass.set_pipeline(&self.read);
            pass.set_bind_group(0, &fields, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("look: draw"),
            color_attachments: &[onto(target)],
            ..Default::default()
        });
        pass.set_pipeline(&self.draw);
        pass.set_bind_group(0, &fields, &[]);
        pass.set_bind_group(1, &regions, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_steps_through_every_size_both_ways() {
        let mut fine = SIZES[0];
        for next in &SIZES[1..] {
            fine = step(fine, true);
            assert_eq!(fine, *next);
        }
        for next in SIZES[..SIZES.len() - 1].iter().rev() {
            fine = step(fine, false);
            assert_eq!(fine, *next);
        }
        assert_eq!(size_name(3.0), "1/3 cell");
        assert_eq!(size_name(1.0 / 3.0), "3 cells");
    }

    #[test]
    fn extreme_looks_still_fit_the_gpu() {
        let u = crate::scene::Run::new(&crate::scene::sandbox()).universe;
        let inks = Inks { environment: 0, lattice: 0, edge: 0 };
        for fine in [0.0, 1e-3, 0.05, 1.0, 64.0, 1e6] {
            for shape in [NONE, TRIANGLES, SQUARES, HEXAGONS] {
                let look = Look { fine, shape, ball: 100.0, blend: 100.0, ..Look::default() };
                let p = Picture::of(&u, &look, (Vec2::ZERO, 30.0), inks, |_| 0, |_| 0, |_| 0);
                assert!(p.dims.0 <= 8192 && p.dims.1 <= 8192, "{fine} {shape}: {:?}", p.dims);
                assert_eq!(p.look.len(), 136, "as the shader's struct");
                assert_eq!(p.cells.len(), 32 * u.cells.len());
            }
        }
    }
}
