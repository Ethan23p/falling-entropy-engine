// v03.02 on the GPU: `v3::hosted::World::pass`, mirrored. Particles live with the node nearest
// them, each node's together in one array (src); a pass:
// - `ready`, per node: check local phases (it exists, and no existing neighbour is behind).
// - `step`, per particle: once its existing local nodes have caught up to its phase, it reads
//   their mix and outer-bound fields, settles its heading and colour, and moves (never to where
//   no node exists).
// - `pull`, per node: counts the particles, in itself, its neighbours and the arrivals, now
//   nearest it, and folds its colour and mix from those whose locale holds it.
// - `scan_*`: where each node's particles will sit (memory only).
// - `fill`, per node: copies them in, in the same order as the CPU (itself, neighbours left,
//   right, above, below, then arrivals), and advances its phase.

const ROW: f32 = 0.8660254;
const EMPTY: u32 = 0x161a22u;
// `hosted::PALETTE`: the colours in their cycle.
const PALETTE = array<u32, 5>(0xe8a23au, 0xa5c45au, 0x4fb3a9u, 0x8f7ad8u, 0xd9546au);
const HUES: u32 = 5u;

struct Params {
    columns: u32,
    rows: u32,
    total: u32,
    arrivals: u32,
    // `hosted::Rules`.
    convert: u32,
    collide: u32,
    pad0: u32,
    pad1: u32,
}

struct Particle {
    position: vec2<f32>,
    heading: vec2<f32>,
    color: u32,
    phase: u32,
}

struct Arrival {
    particle: Particle,
    home: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
// Each node: phase, flags (1: exists, 2: ready), outer-bound field x and y (f32 bits).
@group(0) @binding(1) var<storage, read_write> nodes: array<vec4<u32>>;
// Each node's colour, then each node's mix.
@group(0) @binding(2) var<storage, read_write> colors: array<u32>;
@group(0) @binding(3) var<storage, read_write> src: array<Particle>;
@group(0) @binding(4) var<storage, read_write> dst: array<Particle>;
// Each node's particles: (start, count).
@group(0) @binding(5) var<storage, read_write> src_ranges: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read_write> dst_ranges: array<vec2<u32>>;
// Each node's new count, then its new start; past the nodes, each block's total.
@group(0) @binding(7) var<storage, read_write> scan: array<u32>;
@group(0) @binding(8) var<storage, read_write> arrivals: array<Arrival>;
// Past the nodes' colours (binding 2), each node's mix: 6 bits per colour, how many particles
// of each hold it in their locale.
fn mix_of(i: u32) -> u32 { return colors[node_count() + i]; }

fn mixed(mix: u32, c: u32) -> u32 { return (mix >> (c * 6u)) & 63u; }

fn mix_add(mix: u32, c: u32) -> u32 {
    if mixed(mix, c) < 63u {
        return mix + (1u << (c * 6u));
    }
    return mix;
}

// `hosted::hue`: where a colour sits in the cycle; HUES if outside it.
fn hue(color: u32) -> u32 {
    for (var c = 0u; c < HUES; c++) {
        if PALETTE[c] == color {
            return c;
        }
    }
    return HUES;
}

fn node_spot(i: u32) -> vec2<f32> {
    return spot(i32(i / params.columns), i32(i % params.columns));
}

fn node_count() -> u32 { return params.columns * params.rows; }

fn exists(i: u32) -> bool { return (nodes[i].y & 1u) == 1u; }

fn bound(i: u32) -> vec2<f32> { return vec2(bitcast<f32>(nodes[i].z), bitcast<f32>(nodes[i].w)); }

fn spot(r: i32, c: i32) -> vec2<f32> {
    var shift = 0.0;
    if (r & 1) == 1 {
        shift = 0.5;
    }
    return vec2(f32(c) + shift, f32(r) * ROW);
}

// `hosted::nearest3`: the three nodes nearest `p`, from a few around it in each nearby row.
fn locale(p: vec2<f32>) -> vec3<u32> {
    let columns = i32(params.columns);
    let rows = i32(params.rows);
    let r = clamp(i32(floor(p.y / ROW)), 0, rows - 1);
    var bd = array<f32, 3>(3.4e38, 3.4e38, 3.4e38);
    var bi = array<u32, 3>(0xffffffffu, 0xffffffffu, 0xffffffffu);
    for (var rr = max(r - 1, 0); rr <= min(r + 2, rows - 1); rr++) {
        var shift = 0.0;
        if (rr & 1) == 1 {
            shift = 0.5;
        }
        let c = clamp(i32(floor(p.x - shift)), 0, columns - 1);
        for (var cc = max(c - 1, 0); cc <= min(c + 2, columns - 1); cc++) {
            let i = u32(rr * columns + cc);
            let off = spot(rr, cc) - p;
            let d = off.x * off.x + off.y * off.y;
            var at = 3;
            for (var s = 2; s >= 0; s--) {
                if d < bd[s] || (d == bd[s] && i < bi[s]) {
                    at = s;
                }
            }
            let seen = bi[0] == i || bi[1] == i || bi[2] == i;
            if at < 3 && !seen {
                for (var s = 2; s > at; s--) {
                    bd[s] = bd[s - 1];
                    bi[s] = bi[s - 1];
                }
                bd[at] = d;
                bi[at] = i;
            }
        }
    }
    return vec3(bi[0], bi[1], bi[2]);
}

fn hash(x: u32) -> u32 {
    let s = x * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

// `hosted::key`.
fn key(node: u32, phase: u32, source: u32, offset: u32) -> u32 {
    return hash(hash(node ^ hash(phase)) ^ ((source << 24u) | offset)) | 1u;
}

// Neighbour `k` (0..6) of node i, in `hosted::around`'s order; 0xffffffff off the lattice.
fn neighbor(i: u32, k: u32) -> u32 {
    let r = i32(i / params.columns);
    let c = i32(i % params.columns);
    var lean = 0;
    if (r & 1) == 0 {
        lean = -1;
    }
    var at = array<vec2<i32>, 6>(
        vec2(r, c - 1), vec2(r, c + 1),
        vec2(r - 1, c + lean), vec2(r - 1, c + lean + 1),
        vec2(r + 1, c + lean), vec2(r + 1, c + lean + 1),
    );
    let a = at[k];
    if a.x < 0 || a.x >= i32(params.rows) || a.y < 0 || a.y >= i32(params.columns) {
        return 0xffffffffu;
    }
    return u32(a.x) * params.columns + u32(a.y);
}

// Source s of node i: itself (0), then its neighbours.
fn source(i: u32, s: u32) -> u32 {
    if s == 0u {
        return i;
    }
    return neighbor(i, s - 1u);
}

@compute @workgroup_size(256)
fn ready(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    var flags = nodes[i].y & 1u;
    if flags == 1u {
        var go = true;
        for (var k = 0u; k < 6u; k++) {
            let n = neighbor(i, k);
            if n != 0xffffffffu && exists(n) && nodes[n].x < nodes[i].x {
                go = false;
            }
        }
        if go {
            flags = 3u;
        }
    }
    nodes[i].y = flags;
}

@compute @workgroup_size(256)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    let j = id.x + id.y * 65535u * 256u;
    if j >= params.total {
        return;
    }
    var p = src[j];
    let local = locale(p.position);
    for (var k = 0; k < 3; k++) {
        let n = local[k];
        if exists(n) && nodes[n].x < p.phase {
            return;
        }
    }
    let c = hue(p.color);
    if c < HUES {
        let next = (c + 1u) % HUES;
        var toward = vec2(0.0, 0.0);
        var own = 0u;
        var takers = 0u;
        for (var k = 0; k < 3; k++) {
            let n = local[k];
            if exists(n) {
                let m = mix_of(n);
                var all = 0u;
                for (var h = 0u; h < HUES; h++) {
                    all += mixed(m, h);
                }
                toward = toward + (node_spot(n) - p.position) * f32(all - mixed(m, c));
                own += mixed(m, c);
                takers += mixed(m, next);
            }
        }
        let g = dot(toward, toward);
        if params.collide == 1u && g > 0.0 && dot(p.heading, toward) > 0.0 {
            p.heading = p.heading - toward * (2.0 * dot(p.heading, toward) / g);
        }
        let d = hash(bitcast<u32>(p.position.x) ^ hash(bitcast<u32>(p.position.y) ^ hash(p.phase ^ 0x9e3779b9u)));
        if takers > 0u && (d & 0xffffu) < params.convert * takers / (takers + own) {
            p.color = PALETTE[next];
        }
    }
    for (var k = 0; k < 3; k++) {
        let n = local[k];
        let b = bound(n);
        if exists(n) && dot(p.heading, b) < 0.0 {
            p.heading = p.heading - b * (2.0 * dot(p.heading, b));
        }
    }
    let next = p.position + p.heading;
    if exists(locale(next).x) {
        p.position = next;
    }
    p.phase += 1u;
    src[j] = p;
}

// The first arrival whose home is at least `i`.
fn arrivals_from(i: u32) -> u32 {
    var lo = 0u;
    var hi = params.arrivals;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if arrivals[mid].home < i {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

@compute @workgroup_size(256)
fn pull(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    if !exists(i) {
        scan[i] = 0u;
        return;
    }
    let is_ready = (nodes[i].y & 2u) == 2u;
    var n = 0u;
    var best = 0u;
    var winner = EMPTY;
    var mix = 0u;
    for (var s = 0u; s < 7u; s++) {
        let k = source(i, s);
        if k == 0xffffffffu {
            continue;
        }
        let range = src_ranges[k];
        for (var o = 0u; o < range.y; o++) {
            let local = locale(src[range.x + o].position);
            if local.x == i {
                n += 1u;
            }
            if is_ready && (local.x == i || local.y == i || local.z == i) {
                let h = hue(src[range.x + o].color);
                if h < HUES {
                    mix = mix_add(mix, h);
                }
                let draw = key(i, nodes[i].x, s, o);
                if draw > best {
                    best = draw;
                    winner = src[range.x + o].color;
                }
            }
        }
    }
    var a = arrivals_from(i);
    while a < params.arrivals && arrivals[a].home == i {
        n += 1u;
        a += 1u;
    }
    scan[i] = n;
    if is_ready {
        colors[i] = winner;
        colors[node_count() + i] = mix;
    }
}

var<workgroup> shared_sums: array<u32, 256>;

// Exclusive scan within each block of 256 nodes; each block's total goes past the nodes.
@compute @workgroup_size(256)
fn scan_blocks(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>,
               @builtin(workgroup_id) wid: vec3<u32>) {
    let i = id.x;
    var v = 0u;
    if i < node_count() {
        v = scan[i];
    }
    shared_sums[lid.x] = v;
    workgroupBarrier();
    for (var off = 1u; off < 256u; off *= 2u) {
        var add = 0u;
        if lid.x >= off {
            add = shared_sums[lid.x - off];
        }
        workgroupBarrier();
        shared_sums[lid.x] += add;
        workgroupBarrier();
    }
    if i < node_count() {
        scan[i] = shared_sums[lid.x] - v;
    }
    if lid.x == 255u {
        scan[node_count() + wid.x] = shared_sums[255];
    }
}

// Exclusive scan of the block totals, by one workgroup.
@compute @workgroup_size(256)
fn scan_totals(@builtin(local_invocation_id) lid: vec3<u32>) {
    let blocks = (node_count() + 255u) / 256u;
    let per = (blocks + 255u) / 256u;
    let base = node_count();
    var sum = 0u;
    for (var k = 0u; k < per; k++) {
        let b = lid.x * per + k;
        if b < blocks {
            sum += scan[base + b];
        }
    }
    shared_sums[lid.x] = sum;
    workgroupBarrier();
    for (var off = 1u; off < 256u; off *= 2u) {
        var add = 0u;
        if lid.x >= off {
            add = shared_sums[lid.x - off];
        }
        workgroupBarrier();
        shared_sums[lid.x] += add;
        workgroupBarrier();
    }
    var running = shared_sums[lid.x] - sum;
    for (var k = 0u; k < per; k++) {
        let b = lid.x * per + k;
        if b < blocks {
            let t = scan[base + b];
            scan[base + b] = running;
            running += t;
        }
    }
}

@compute @workgroup_size(256)
fn fill(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) wid: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    let start = scan[i] + scan[node_count() + wid.x];
    var n = 0u;
    if exists(i) {
        for (var s = 0u; s < 7u; s++) {
            let k = source(i, s);
            if k == 0xffffffffu {
                continue;
            }
            let range = src_ranges[k];
            for (var o = 0u; o < range.y; o++) {
                let p = src[range.x + o];
                if locale(p.position).x == i {
                    dst[start + n] = p;
                    n += 1u;
                }
            }
        }
        var a = arrivals_from(i);
        while a < params.arrivals && arrivals[a].home == i {
            dst[start + n] = arrivals[a].particle;
            n += 1u;
            a += 1u;
        }
        if (nodes[i].y & 2u) == 2u {
            nodes[i].x += 1u;
        }
    }
    dst_ranges[i] = vec2(start, n);
}
