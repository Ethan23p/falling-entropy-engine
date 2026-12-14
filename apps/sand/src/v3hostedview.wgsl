// v03.02's display: each existing node's colour over the bricks of the lattice; where no node
// exists is the lighter environment around the dark play field.

const ROW: f32 = 0.8660254;

struct View {
    origin: vec2<f32>,
    scale: f32,
    environment: u32,
    columns: u32,
    rows: u32,
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> nodes: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read> colors: array<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn unpack(c: u32) -> vec3<f32> {
    return vec3(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = (pos.xy - view.origin) / view.scale;
    let rf = floor(p.y / ROW + 0.5);
    if rf < 0.0 || rf > f32(view.rows - 1u) {
        return vec4(unpack(view.environment), 1.0);
    }
    let r = u32(rf);
    var shift = 0.0;
    if (r & 1u) == 1u {
        shift = 0.5;
    }
    let cf = floor(p.x - shift + 0.5);
    if cf < 0.0 || cf > f32(view.columns - 1u) {
        return vec4(unpack(view.environment), 1.0);
    }
    let i = r * view.columns + u32(cf);
    if (nodes[i].y & 1u) == 0u {
        return vec4(unpack(view.environment), 1.0);
    }
    return vec4(unpack(colors[i]), 1.0);
}
