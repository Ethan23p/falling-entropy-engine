// v3 on the GPU: `crates/v3`'s pass, mirrored. Each node and each particle is its own process;
// every dispatch lets each try to run, and its gate decides whether it does:
// - `ready`, per node: check local phases (no adjacent node behind); a node that will update
//   starts its fold over again.
// - `feedback`, per node and local particle: the node reads the particle's published intention
//   and publishes feedback for it at its phase (what lies ahead, from the barriers it reads),
//   folding it into its colour. A particle's local nodes are the ones its locale names, so this
//   runs one thread per (particle, slot of its locale); slot k is node k's published feedback.
// - `advance`, per node: advance phase, and the fold's winner becomes the node's colour.
// - `particles`, per particle: once every local node has published feedback at its phase, it
//   travels against the reported barriers, finds its new locale, publishes its new intention and
//   advances its phase.
// Nodes carry no fields here yet, so feedback has no push.

const ROW: f32 = 0.8660254;
const EMPTY: u32 = 0x161a22u;
const MOST_EDGES: u32 = 16u;

struct Params {
    columns: u32,
    rows: u32,
    count: u32,
    edge_count: u32,
    reach: f32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
    // Each edge: (a.xy, b.xy), then (normal.xy, restitution, 0).
    edges: array<vec4<f32>, 32>,
}

struct Particle {
    position: vec2<f32>,
    heading: vec2<f32>,
    intention: vec2<f32>,
    color: u32,
    phase: u32,
    age: u32,
    n0: u32,
    n1: u32,
    n2: u32,
}

// One node's published feedback for one particle: the particle's phase plus one (0: none), and
// up to two contacts, each its point and the barrier side it lies on.
struct Feedback {
    phase: u32,
    count: u32,
    e0: u32,
    e1: u32,
    p0: vec2<f32>,
    p1: vec2<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(2) var<storage, read_write> fb0: array<Feedback>;
@group(0) @binding(3) var<storage, read_write> fb1: array<Feedback>;
@group(0) @binding(4) var<storage, read_write> fb2: array<Feedback>;
// Each node's phase, and whether it updates in this dispatch.
@group(0) @binding(5) var<storage, read_write> nodes: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read_write> win: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read_write> colors: array<u32>;

fn edge_a(e: u32) -> vec2<f32> { return params.edges[e * 2u].xy; }
fn edge_b(e: u32) -> vec2<f32> { return params.edges[e * 2u].zw; }
fn edge_normal(e: u32) -> vec2<f32> { return params.edges[e * 2u + 1u].xy; }
fn edge_restitution(e: u32) -> f32 { return params.edges[e * 2u + 1u].z; }

fn node_count() -> u32 { return params.columns * params.rows; }

fn position_of(i: u32) -> vec2<f32> {
    let r = i / params.columns;
    let c = i % params.columns;
    var shift = 0.0;
    if r % 2u == 1u {
        shift = 0.5;
    }
    return vec2(f32(c) + shift, f32(r) * ROW);
}

// Rounds half away from zero, as Rust's `round` does.
fn rnd(v: f32) -> f32 {
    return sign(v) * floor(abs(v) + 0.5);
}

fn dist(a: vec2<f32>, b: vec2<f32>) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    return sqrt(dx * dx + dy * dy);
}

fn hash(x: u32) -> u32 {
    let s = x * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

// `v3::render::key`.
fn key(node: u32, phase: u32, particle: u32) -> u32 {
    let draw = hash(hash(node ^ hash(phase)) ^ particle);
    return 0x80000000u | (draw & 0x7fe00000u) | (particle & 0x1fffffu);
}

@compute @workgroup_size(256)
fn ready(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    let phase = nodes[i].x;
    let r = i32(i / params.columns);
    let c = i32(i % params.columns);
    var lean = 0;
    if r % 2 == 0 {
        lean = -1;
    }
    var around = array<vec2<i32>, 6>(
        vec2(r, c - 1), vec2(r, c + 1),
        vec2(r - 1, c + lean), vec2(r - 1, c + lean + 1),
        vec2(r + 1, c + lean), vec2(r + 1, c + lean + 1),
    );
    var go = 1u;
    for (var k = 0; k < 6; k++) {
        let a = around[k];
        if a.x >= 0 && a.x < i32(params.rows) && a.y >= 0 && a.y < i32(params.columns) {
            if nodes[u32(a.x) * params.columns + u32(a.y)].x < phase {
                go = 0u;
            }
        }
    }
    nodes[i].y = go;
    if go == 1u {
        atomicStore(&win[i], 0u);
    }
}

@compute @workgroup_size(256)
fn feedback(@builtin(global_invocation_id) id: vec3<u32>) {
    let t = id.x + id.y * 65535u * 256u;
    let j = t / 3u;
    let k = t % 3u;
    if j >= params.count {
        return;
    }
    let p = particles[j];
    var node = p.n0;
    if k == 1u {
        node = p.n1;
    } else if k == 2u {
        node = p.n2;
    }
    if nodes[node].y == 0u {
        return;
    }
    // What lies ahead of the particle's path, as this node reads it.
    let here = position_of(node);
    let start = p.position;
    let goal = p.intention;
    var out = Feedback(p.phase + 1u, 0u, 0u, 0u, vec2(0.0), vec2(0.0));
    for (var e = 0u; e < params.edge_count; e++) {
        let a = edge_a(e);
        let n = edge_normal(e);
        var s0 = dot(start - a, n);
        let s1 = dot(goal - a, n);
        if s0 < -1e-5 || s1 >= 0.0 {
            continue;
        }
        s0 = max(s0, 0.0);
        let point = start + (goal - start) * (s0 / (s0 - s1));
        let along = edge_b(e) - a;
        let u = dot(point - a, along) / dot(along, along);
        if u >= -1e-4 && u <= 1.0 + 1e-4 && dist(here, point) <= params.reach {
            if out.count == 0u {
                out.e0 = e;
                out.p0 = point;
                out.count = 1u;
            } else if out.count == 1u {
                out.e1 = e;
                out.p1 = point;
                out.count = 2u;
            }
        }
    }
    if k == 0u {
        fb0[j] = out;
    } else if k == 1u {
        fb1[j] = out;
    } else {
        fb2[j] = out;
    }
    atomicMax(&win[node], key(node, nodes[node].x, j));
}

@compute @workgroup_size(256)
fn advance(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() || nodes[i].y == 0u {
        return;
    }
    nodes[i].x += 1u;
    let w = atomicLoad(&win[i]);
    if w == 0u {
        colors[i] = EMPTY;
    } else {
        colors[i] = particles[w & 0x1fffffu].color;
    }
}

// The earliest contact along the path so far: its fraction of the way and its barrier side.
struct Hit {
    t: f32,
    e: u32,
    found: bool,
}

fn consider(h: Hit, start: vec2<f32>, by: vec2<f32>, point: vec2<f32>, e: u32) -> Hit {
    let n = edge_normal(e);
    let s0 = dot(start - point, n);
    let s1 = dot(start + by - point, n);
    if s0 >= -1e-5 && s1 < 0.0 {
        let t = max(s0 / (s0 - s1), 0.0);
        if !h.found || t < h.t {
            return Hit(t, e, true);
        }
    }
    return h;
}

fn consider_all(h0: Hit, f: Feedback, start: vec2<f32>, by: vec2<f32>) -> Hit {
    var h = h0;
    if f.count >= 1u {
        h = consider(h, start, by, f.p0, f.e0);
    }
    if f.count >= 2u {
        h = consider(h, start, by, f.p1, f.e1);
    }
    return h;
}

@compute @workgroup_size(256)
fn particles_run(@builtin(global_invocation_id) id: vec3<u32>) {
    let j = id.x + id.y * 65535u * 256u;
    if j >= params.count {
        return;
    }
    var p = particles[j];
    let f0 = fb0[j];
    let f1 = fb1[j];
    let f2 = fb2[j];
    let want = p.phase + 1u;
    if f0.phase != want || f1.phase != want || f2.phase != want {
        return;
    }
    // Mutate state & move: travel against every reported barrier; the move ends at the first.
    let by = p.intention - p.position;
    var h = Hit(0.0, 0u, false);
    h = consider_all(h, f0, p.position, by);
    h = consider_all(h, f1, p.position, by);
    h = consider_all(h, f2, p.position, by);
    if h.found {
        let t = max(h.t - 1e-4 / max(length(by), 1e-6), 0.0);
        p.position = p.position + by * t;
        let n = edge_normal(h.e);
        p.heading = (p.heading - n * (2.0 * dot(p.heading, n))) * edge_restitution(h.e);
    } else {
        p.position = p.position + by;
    }
    p.age += 1u;
    // Find & publish new nodes within vicinity: the three nearest its intent.
    let intent = p.position + p.heading;
    let r0 = clamp(i32(rnd(intent.y / ROW)), 0, i32(params.rows) - 1);
    let c0 = clamp(i32(rnd(intent.x)), 0, i32(params.columns) - 1);
    var bd = array<f32, 3>(3.4e38, 3.4e38, 3.4e38);
    var bi = array<u32, 3>(0xffffffffu, 0xffffffffu, 0xffffffffu);
    for (var r = max(r0 - 2, 0); r <= min(r0 + 2, i32(params.rows) - 1); r++) {
        for (var c = max(c0 - 2, 0); c <= min(c0 + 2, i32(params.columns) - 1); c++) {
            let i = u32(r) * params.columns + u32(c);
            let d = dist(position_of(i), intent);
            // Insert in order of distance, then index.
            var at = 3;
            for (var s = 2; s >= 0; s--) {
                if d < bd[s] || (d == bd[s] && i < bi[s]) {
                    at = s;
                }
            }
            if at < 3 {
                for (var s = 2; s > at; s--) {
                    bd[s] = bd[s - 1];
                    bi[s] = bi[s - 1];
                }
                bd[at] = d;
                bi[at] = i;
            }
        }
    }
    p.n0 = bi[0];
    p.n1 = bi[1];
    p.n2 = bi[2];
    // Publish new intention; advance local phase.
    p.intention = p.position + p.heading;
    p.phase += 1u;
    particles[j] = p;
}
