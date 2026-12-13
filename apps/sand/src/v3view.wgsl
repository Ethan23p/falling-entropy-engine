// v3's display: each node's colour, as render folded it, over the bricks of the node lattice;
// open space is the dark play field, everything barred off the lighter environment around it.

const ROW: f32 = 0.8660254;

struct View {
    // Screen pixel of the sim's (0, 0), and pixels per node spacing.
    origin: vec2<f32>,
    scale: f32,
    environment: u32,
    columns: u32,
    rows: u32,
    edge_count: u32,
    // Each barrier: its first edge and edge count, and 1 if it encloses (open inside).
    barrier_count: u32,
    barriers: array<vec4<u32>, 4>,
    // Each edge: (a.xy, b.xy), then (normal.xy, restitution, 0).
    edges: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> colors: array<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn unpack(c: u32) -> vec3<f32> {
    return vec3(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
}

fn rnd(v: f32) -> f32 {
    return sign(v) * floor(abs(v) + 0.5);
}

// `Physics::open`: on the open side of every barrier.
fn open(p: vec2<f32>) -> bool {
    for (var b = 0u; b < view.barrier_count; b++) {
        let info = view.barriers[b];
        var inside_all = true;
        var outside_any = false;
        for (var e = info.x; e < info.x + info.y; e++) {
            let a = view.edges[e * 2u].xy;
            let n = view.edges[e * 2u + 1u].xy;
            let side = dot(p - a, n) >= 0.0;
            inside_all = inside_all && side;
            outside_any = outside_any || side;
        }
        if info.z == 1u && !inside_all {
            return false;
        }
        if info.z == 0u && !outside_any {
            return false;
        }
    }
    return true;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = (pos.xy - view.origin) / view.scale;
    if !open(p) {
        return vec4(unpack(view.environment), 1.0);
    }
    let r = u32(clamp(rnd(p.y / ROW), 0.0, f32(view.rows - 1u)));
    var shift = 0.0;
    if r % 2u == 1u {
        shift = 0.5;
    }
    let c = u32(clamp(rnd(p.x - shift), 0.0, f32(view.columns - 1u)));
    return vec4(unpack(colors[r * view.columns + c]), 1.0);
}
