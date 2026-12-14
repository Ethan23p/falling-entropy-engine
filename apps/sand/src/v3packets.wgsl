// v3.04 on the GPU: `v3::packet::World::pass`, mirrored. Each packet lives as a copy in every
// existing node of its locale; each node's copies sit together in one array (`copies`), each with
// the feedback its node gave it beside it. A pass:
// - `ready`, per node: check local phases (it exists, and no existing neighbour is behind).
// - `resolve`, per copy: a ready node's feedback for the packet: does its intention cross the
//   node's outer bound (the line halfway to a missing neighbour), and where.
// - `fold`, per node: a ready node's mix and colour from its copies; it advances its phase.
// - `step`, per copy: once each node of its locale has feedback for it (found by position and
//   phase among that node's copies), the packet steps; every copy alike. Into `stepped`, with
//   the copy's own feedback carried along.
// - `count`, per node: how many packets now claim it, from itself, its neighbours (each packet
//   from the first source holding it) and arrivals.
// - `scan_*`: where each node's copies will sit (memory only).
// - `fill`, per node: copies them in, in the same order as the CPU.

const ROW: f32 = 0.8660254;
const EMPTY: u32 = 0x161a22u;
// `hosted::PALETTE`: the colours in their cycle.
const PALETTE = array<u32, 5>(0xe8a23au, 0xa5c45au, 0x4fb3a9u, 0x8f7ad8u, 0xd9546au);
const HUES: u32 = 5u;
const NONE: u32 = 0xffffffffu;

struct Params {
    columns: u32,
    rows: u32,
    // Which half of `ranges` is current (0 or 1).
    half: u32,
    arrivals: u32,
    // `hosted::Rules`.
    convert: u32,
    collide: u32,
    // Room for copies.
    capacity: u32,
    pad: u32,
}

// A copy of a packet, the node holding it, and that node's feedback for it.
struct Copy {
    position: vec2<f32>,
    intention: vec2<f32>,
    heading: vec2<f32>,
    color: u32,
    phase: u32,
    age: u32,
    holder: u32,
    // Feedback: for the packet at its phase `fb_phase`; flags 1: given, 2: crosses the bound at
    // `fb_point`.
    fb_phase: u32,
    fb_flags: u32,
    fb_point: vec2<f32>,
    pad0: u32,
    pad1: u32,
}

struct Arrival {
    copy: Copy,
    node: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
// Each node: phase, flags (1: exists, 2: ready), outer-bound field x and y (f32 bits).
@group(0) @binding(1) var<storage, read_write> nodes: array<vec4<u32>>;
// Each node's colour, then each node's mix (6 bits per colour).
@group(0) @binding(2) var<storage, read_write> colors: array<u32>;
@group(0) @binding(3) var<storage, read_write> copies: array<Copy>;
@group(0) @binding(4) var<storage, read_write> stepped: array<Copy>;
// Each node's copies, (start, count): the current half, then the other.
@group(0) @binding(5) var<storage, read_write> ranges: array<vec2<u32>>;
// Each node's new count, then its new start; past the nodes, each block's total, then the
// number of copies.
@group(0) @binding(6) var<storage, read_write> scan: array<u32>;
// (node, packet) for each node of each arrival's locale, by node, then arrival.
@group(0) @binding(7) var<storage, read_write> arrivals: array<Arrival>;

fn node_count() -> u32 { return params.columns * params.rows; }

fn blocks() -> u32 { return (node_count() + 255u) / 256u; }

fn total() -> u32 { return scan[node_count() + blocks()]; }

fn exists(i: u32) -> bool { return (nodes[i].y & 1u) == 1u; }

fn ready_node(i: u32) -> bool { return (nodes[i].y & 2u) == 2u; }

fn bound(i: u32) -> vec2<f32> { return vec2(bitcast<f32>(nodes[i].z), bitcast<f32>(nodes[i].w)); }

fn range_of(i: u32) -> vec2<u32> { return ranges[params.half * node_count() + i]; }

fn spot(r: i32, c: i32) -> vec2<f32> {
    var shift = 0.0;
    if (r & 1) == 1 {
        shift = 0.5;
    }
    return vec2(f32(c) + shift, f32(r) * ROW);
}

fn node_spot(i: u32) -> vec2<f32> {
    return spot(i32(i / params.columns), i32(i % params.columns));
}

// `hosted::nearest3`: the three nodes nearest `p`, from a few around it in each nearby row.
fn nearest(p: vec2<f32>) -> vec3<u32> {
    let columns = i32(params.columns);
    let rows = i32(params.rows);
    let r = clamp(i32(floor(p.y / ROW)), 0, rows - 1);
    var bd = array<f32, 3>(3.4e38, 3.4e38, 3.4e38);
    var bi = array<u32, 3>(NONE, NONE, NONE);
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

fn lives(p: vec2<f32>) -> bool { return exists(nearest(p).x); }

fn claims(c: Copy, i: u32) -> bool {
    let l = nearest(c.intention);
    return exists(i) && (l.x == i || l.y == i || l.z == i);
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

// Neighbour `k` (0..6) of node i, in `hosted::around`'s order; NONE off the lattice.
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
        return NONE;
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

fn same(a: Copy, b: Copy) -> bool {
    return all(a.position == b.position) && all(a.intention == b.intention) && all(a.heading == b.heading)
        && a.color == b.color && a.phase == b.phase && a.age == b.age;
}

fn reflect_off(h: vec2<f32>, n: vec2<f32>) -> vec2<f32> {
    return h - n * (2.0 * dot(h, n));
}

fn index(id: vec3<u32>) -> u32 { return id.x + id.y * 65535u * 256u; }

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
            if n != NONE && exists(n) && nodes[n].x < nodes[i].x {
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
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let j = index(id);
    if j >= total() {
        return;
    }
    let c = copies[j];
    let i = c.holder;
    if !ready_node(i) {
        return;
    }
    var flags = 1u;
    var point = vec2(0.0, 0.0);
    let n = bound(i);
    if length(n) > 0.0 {
        let at = node_spot(i) - n * 0.5;
        let s0 = dot(c.position - at, n);
        let s1 = dot(c.intention - at, n);
        if s0 >= -1e-5 && s1 < 0.0 {
            let s = max(s0, 0.0);
            point = c.position + (c.intention - c.position) * (s / (s - s1));
            flags = 3u;
        }
    }
    copies[j].fb_phase = c.phase;
    copies[j].fb_flags = flags;
    copies[j].fb_point = point;
}

@compute @workgroup_size(256)
fn fold(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() || !ready_node(i) {
        return;
    }
    let range = range_of(i);
    var mix = 0u;
    var best = 0u;
    var winner = EMPTY;
    for (var k = 0u; k < range.y; k++) {
        let c = copies[range.x + k];
        let h = hue(c.color);
        if h < HUES {
            mix = mix_add(mix, h);
        }
        let draw = key(i, nodes[i].x, 0u, k);
        if draw > best {
            best = draw;
            winner = c.color;
        }
    }
    colors[i] = winner;
    colors[node_count() + i] = mix;
    nodes[i].x += 1u;
}

// Node `k`'s copy of the packet at `c`'s position and phase, with feedback for it; NONE if none.
fn feedback_of(k: u32, c: Copy) -> u32 {
    let range = range_of(k);
    for (var o = 0u; o < range.y; o++) {
        let d = copies[range.x + o];
        if all(d.position == c.position) && d.phase == c.phase && (d.fb_flags & 1u) == 1u && d.fb_phase == c.phase {
            return range.x + o;
        }
    }
    return NONE;
}

@compute @workgroup_size(256)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    let j = index(id);
    if j >= total() {
        return;
    }
    let p = copies[j];
    stepped[j] = p;
    let l = nearest(p.intention);
    var local = array<u32, 3>(l.x, l.y, l.z);
    var fb = array<u32, 3>(NONE, NONE, NONE);
    for (var k = 0; k < 3; k++) {
        if exists(local[k]) {
            fb[k] = feedback_of(local[k], p);
            if fb[k] == NONE {
                return;
            }
        }
    }
    // Travel like a Roomba: the earliest contact ends the move.
    let by = p.intention - p.position;
    var hit_t = 3.4e38;
    var hit_n = vec2(0.0, 0.0);
    for (var k = 0; k < 3; k++) {
        if fb[k] != NONE && (copies[fb[k]].fb_flags & 2u) == 2u {
            let at = copies[fb[k]].fb_point;
            let n = bound(local[k]);
            let s0 = dot(p.position - at, n);
            let s1 = dot(p.position + by - at, n);
            if s0 >= -1e-5 && s1 < 0.0 {
                let t = max(s0 / (s0 - s1), 0.0);
                if t < hit_t {
                    hit_t = t;
                    hit_n = n;
                }
            }
        }
    }
    var position = p.position + by;
    var heading = p.heading;
    if hit_t < 3.0e38 {
        let t = max(hit_t - 1e-4 / max(length(by), 1e-6), 0.0);
        position = p.position + by * t;
        heading = reflect_off(heading, hit_n) * 1.0;
    }
    var sum = vec2(0.0, 0.0);
    for (var k = 0; k < 3; k++) {
        if exists(local[k]) {
            sum = sum + bound(local[k]);
        }
    }
    if !lives(position) {
        position = p.position;
        if length(sum) > 1e-6 && dot(heading, sum) < 0.0 {
            heading = reflect_off(heading, sum * (1.0 / length(sum)));
        }
    }
    var color = p.color;
    let c = hue(p.color);
    if c < HUES {
        let next = (c + 1u) % HUES;
        var toward = vec2(0.0, 0.0);
        var own = 0u;
        var takers = 0u;
        for (var k = 0; k < 3; k++) {
            if exists(local[k]) {
                let m = colors[node_count() + local[k]];
                var all_of = 0u;
                for (var h = 0u; h < HUES; h++) {
                    all_of += mixed(m, h);
                }
                toward = toward + (node_spot(local[k]) - p.position) * f32(all_of - mixed(m, c));
                own += mixed(m, c);
                takers += mixed(m, next);
            }
        }
        let g = dot(toward, toward);
        if params.collide == 1u && g > 0.0 && dot(heading, toward) > 0.0 {
            heading = heading - toward * (2.0 * dot(heading, toward) / g);
        }
        let d = hash(bitcast<u32>(p.position.x) ^ hash(bitcast<u32>(p.position.y) ^ hash(p.phase ^ 0x9e3779b9u)));
        if takers > 0u && (d & 0xffffu) < params.convert * takers / (takers + own) {
            color = PALETTE[next];
        }
    }
    if !lives(position + heading) {
        if length(sum) > 1e-6 && dot(heading, sum) < 0.0 {
            heading = reflect_off(heading, sum * (1.0 / length(sum)));
        } else {
            heading = heading * -1.0;
        }
        if !lives(position + heading) {
            heading = heading * -1.0;
        }
    }
    var s = p;
    s.position = position;
    s.intention = position + heading;
    s.heading = heading;
    s.color = color;
    s.phase = p.phase + 1u;
    s.age = p.age + 1u;
    stepped[j] = s;
}

// The first arrival pair for a node at least `i`.
fn arrivals_from(i: u32) -> u32 {
    var lo = 0u;
    var hi = params.arrivals;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if arrivals[mid].node < i {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

// Is copy `c` held by one of node i's sources before source `s`?
fn earlier(i: u32, s: u32, c: Copy) -> bool {
    for (var e = 0u; e < s; e++) {
        let k = source(i, e);
        if k == NONE {
            continue;
        }
        let range = range_of(k);
        for (var o = 0u; o < range.y; o++) {
            if same(stepped[range.x + o], c) {
                return true;
            }
        }
    }
    return false;
}

@compute @workgroup_size(256)
fn count(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    var n = 0u;
    if exists(i) {
        for (var s = 0u; s < 7u; s++) {
            let k = source(i, s);
            if k == NONE {
                continue;
            }
            let range = range_of(k);
            for (var o = 0u; o < range.y; o++) {
                let c = stepped[range.x + o];
                if claims(c, i) && !earlier(i, s, c) {
                    n += 1u;
                }
            }
        }
        var a = arrivals_from(i);
        while a < params.arrivals && arrivals[a].node == i {
            n += 1u;
            a += 1u;
        }
    }
    scan[i] = n;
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

// Exclusive scan of the block totals, by one workgroup; the grand total goes after them.
@compute @workgroup_size(256)
fn scan_totals(@builtin(local_invocation_id) lid: vec3<u32>) {
    let count = blocks();
    let per = (count + 255u) / 256u;
    let base = node_count();
    var sum = 0u;
    for (var k = 0u; k < per; k++) {
        let b = lid.x * per + k;
        if b < count {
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
        if b < count {
            let t = scan[base + b];
            scan[base + b] = running;
            running += t;
        }
    }
    if lid.x == 255u {
        scan[base + count] = min(shared_sums[255], params.capacity);
    }
}

fn put(at: u32, c: Copy, holder: u32, carry: bool) {
    if at >= params.capacity {
        return;
    }
    var d = c;
    d.holder = holder;
    if !carry {
        d.fb_flags = 0u;
        d.fb_phase = 0u;
        d.fb_point = vec2(0.0, 0.0);
    }
    copies[at] = d;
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
            if k == NONE {
                continue;
            }
            let range = range_of(k);
            for (var o = 0u; o < range.y; o++) {
                let c = stepped[range.x + o];
                if claims(c, i) && !earlier(i, s, c) {
                    // A node keeps its own feedback beside the copies it already held.
                    put(start + n, c, i, s == 0u);
                    n += 1u;
                }
            }
        }
        var a = arrivals_from(i);
        while a < params.arrivals && arrivals[a].node == i {
            put(start + n, arrivals[a].copy, i, false);
            n += 1u;
            a += 1u;
        }
    }
    ranges[(1u - params.half) * node_count() + i] = vec2(start, n);
}
