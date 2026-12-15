// v3.05 on the GPU: `v3::packet::World::pass`, mirrored. Each packet lives as a copy in every
// existing node of its locale. Each node has its own store of `capacity` copies (`copies`, from
// i * capacity), with the feedback it gave each copy kept beside it; nothing is shared between
// nodes but what they publish. Every kernel runs one thread per node. A pass:
// - `ready`: check local phases (it exists, and no existing neighbour is behind).
// - `publish`: a ready node gives feedback to the packets intending into it (does an intention
//   cross the node's outer bound), folds its mix and colour, and advances its phase.
// - `step`: each copy the node holds steps once each node of its locale has given it feedback
//   (found by position and phase in that node's small store); every copy alike. A packet a
//   locale node has moved past without (it had no room) is destroyed. Into the node's `stepped`
//   store, beside the intention it was held under.
// - `remember`: the node takes in the packets now claiming it from its own and its neighbours'
//   stepped stores (each from the first of them holding it), then arrivals, up to its capacity;
//   the rest are lost to it.

const ROW: f32 = 0.8660254;
const EMPTY: u32 = 0x161a22u;
// `hosted::PALETTE`: the colours in their cycle.
fn palette(c: u32) -> u32 {
    switch c {
        case 0u: { return 0xe8a23au; }
        case 1u: { return 0xa5c45au; }
        case 2u: { return 0x4fb3a9u; }
        case 3u: { return 0x8f7ad8u; }
        default: { return 0xd9546au; }
    }
}
const HUES: u32 = 5u;
const NONE: u32 = 0xffffffffu;
// Feedback word: bit 0 given, bit 1 crosses the bound, the phase it was given at above.
const GIVEN: u32 = 1u;
const CROSSES: u32 = 2u;
const PHASE_BITS: u32 = 0x3fffffffu;

struct Params {
    columns: u32,
    rows: u32,
    // Copies a node can hold (`packet::CAPACITY`).
    capacity: u32,
    // Arrivals this batch, and the phase they arrive at: the nodes take them in the pass that
    // advances them past it.
    arrivals: u32,
    arrival_phase: u32,
    // `hosted::Rules`.
    convert: u32,
    collide: u32,
    pad: u32,
}

// A copy of a packet, with its node's feedback for it: the feedback word, and where its
// intention crosses the node's bound, if it does.
struct Copy {
    position: vec2<f32>,
    intention: vec2<f32>,
    heading: vec2<f32>,
    color: u32,
    phase: u32,
    age: u32,
    feedback: u32,
    point: vec2<f32>,
}

// A copy after its step, beside the intention it was held under (whose locale held it).
struct Stepped {
    copy: Copy,
    before: vec2<f32>,
}

struct Arrival {
    copy: Copy,
    node: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
// Each node: phase, flags (1: exists, 2: ready), outer-bound field x and y (f32 bits).
@group(0) @binding(1) var<storage, read_write> nodes: array<vec4<u32>>;
// Each node's colour, then each node's mix (6 bits per colour).
@group(0) @binding(2) var<storage, read_write> colors: array<u32>;
// Each node's store: `capacity` copies from i * capacity.
@group(0) @binding(3) var<storage, read_write> copies: array<Copy>;
@group(0) @binding(4) var<storage, read_write> stepped: array<Stepped>;
// How many copies each node holds, then how many it stepped.
@group(0) @binding(5) var<storage, read_write> counts: array<u32>;
// (node, packet) for each node of each arrival's locale, by node, then arrival.
@group(0) @binding(6) var<storage, read_write> arrivals: array<Arrival>;
// An observer, not physics, over the last pass of a batch: the packets alive (counted by the
// first node of each locale), then copies held going into the step, stepped, waiting, lost,
// remembered, and lost to a full node.
@group(0) @binding(7) var<storage, read_write> tally: array<atomic<u32>>;

fn tell(k: u32, v: u32) {
    if v > 0u {
        atomicAdd(&tally[k], v);
    }
}

fn node_count() -> u32 { return params.columns * params.rows; }

fn exists(i: u32) -> bool { return (nodes[i].y & 1u) == 1u; }

fn ready_node(i: u32) -> bool { return (nodes[i].y & 2u) == 2u; }

fn bound(i: u32) -> vec2<f32> { return vec2(bitcast<f32>(nodes[i].z), bitcast<f32>(nodes[i].w)); }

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

// `hosted::nearest3`: the three nodes nearest `p`, from a few around it in each nearby row. Kept
// in plain variables, not a small indexed array: some mobile drivers (Adreno) miscompile those.
struct Three {
    d0: f32,
    d1: f32,
    d2: f32,
    i0: u32,
    i1: u32,
    i2: u32,
}

// `t` with node i at squared distance d taken in, if it's among the three nearest (ties to the
// lower index).
fn take(t: Three, d: f32, i: u32) -> Three {
    if t.i0 == i || t.i1 == i || t.i2 == i {
        return t;
    }
    if d < t.d0 || (d == t.d0 && i < t.i0) {
        return Three(d, t.d0, t.d1, i, t.i0, t.i1);
    }
    if d < t.d1 || (d == t.d1 && i < t.i1) {
        return Three(t.d0, d, t.d1, t.i0, i, t.i1);
    }
    if d < t.d2 || (d == t.d2 && i < t.i2) {
        return Three(t.d0, t.d1, d, t.i0, t.i1, i);
    }
    return t;
}

fn nearest(p: vec2<f32>) -> vec3<u32> {
    let columns = i32(params.columns);
    let rows = i32(params.rows);
    let r = clamp(i32(floor(p.y / ROW)), 0, rows - 1);
    var t = Three(3.4e38, 3.4e38, 3.4e38, NONE, NONE, NONE);
    for (var rr = max(r - 1, 0); rr <= min(r + 2, rows - 1); rr++) {
        var shift = 0.0;
        if (rr & 1) == 1 {
            shift = 0.5;
        }
        let c = clamp(i32(floor(p.x - shift)), 0, columns - 1);
        for (var cc = max(c - 1, 0); cc <= min(c + 2, columns - 1); cc++) {
            let i = u32(rr * columns + cc);
            let off = spot(rr, cc) - p;
            t = take(t, off.x * off.x + off.y * off.y, i);
        }
    }
    return vec3(t.i0, t.i1, t.i2);
}

fn lives(p: vec2<f32>) -> bool { return exists(nearest(p).x); }

fn in_locale(l: vec3<u32>, i: u32) -> bool { return exists(i) && (l.x == i || l.y == i || l.z == i); }

// The first existing node of a locale.
fn first_of(l: vec3<u32>) -> u32 {
    if exists(l.x) {
        return l.x;
    }
    if exists(l.y) {
        return l.y;
    }
    if exists(l.z) {
        return l.z;
    }
    return NONE;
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
    var a = vec2(r + 1, c + lean + 1);
    switch k {
        case 0u: { a = vec2(r, c - 1); }
        case 1u: { a = vec2(r, c + 1); }
        case 2u: { a = vec2(r - 1, c + lean); }
        case 3u: { a = vec2(r - 1, c + lean + 1); }
        case 4u: { a = vec2(r + 1, c + lean); }
        default: {}
    }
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
        if palette(c) == color {
            return c;
        }
    }
    return HUES;
}

fn reflect_off(h: vec2<f32>, n: vec2<f32>) -> vec2<f32> {
    return h - n * (2.0 * dot(h, n));
}

// Where a path from `start` to `end` crosses node i's outer bound (the line halfway to its missing
// neighbours), and 1 beside it; 0 beside it if it doesn't.
fn crossing(i: u32, start: vec2<f32>, end: vec2<f32>) -> vec3<f32> {
    let n = bound(i);
    if length(n) > 0.0 {
        let at = node_spot(i) - n * 0.5;
        let s0 = dot(start - at, n);
        let s1 = dot(end - at, n);
        if s0 >= -1e-5 && s1 < 0.0 {
            let s = max(s0, 0.0);
            return vec3(start + (end - start) * (s / (s - s1)), 1.0);
        }
    }
    return vec3(0.0, 0.0, 0.0);
}

@compute @workgroup_size(64)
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

@compute @workgroup_size(64)
fn publish(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() || !ready_node(i) {
        return;
    }
    let base = i * params.capacity;
    var mix = 0u;
    var best = 0u;
    var winner = EMPTY;
    for (var k = 0u; k < counts[i]; k++) {
        let c = copies[base + k];
        var feedback = GIVEN | ((c.phase & PHASE_BITS) << 2u);
        let point = crossing(i, c.position, c.intention);
        if point.z == 1.0 {
            feedback |= CROSSES;
            copies[base + k].point = point.xy;
        }
        copies[base + k].feedback = feedback;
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
    let base = k * params.capacity;
    let want = GIVEN | ((c.phase & PHASE_BITS) << 2u);
    for (var o = 0u; o < counts[k]; o++) {
        let d = copies[base + o];
        if all(d.position == c.position) && d.phase == c.phase && (d.feedback & ~CROSSES) == want {
            return base + o;
        }
    }
    return NONE;
}

// An observer's diagnosis of a lost copy: for each node of its locale without its feedback, is
// there a copy at its position at all, at its phase, and what feedback word does it carry?
fn why_lost(c: Copy, l: vec3<u32>) {
    why_lost_at(c, l.x);
    why_lost_at(c, l.y);
    why_lost_at(c, l.z);
}

fn why_lost_at(c: Copy, n: u32) {
    let want = GIVEN | ((c.phase & PHASE_BITS) << 2u);
    {
        if !exists(n) || nodes[n].x <= c.phase || feedback_of(n, c) != NONE {
            return;
        }
        let base = n * params.capacity;
        var at = NONE;
        var phased = NONE;
        for (var o = 0u; o < counts[n]; o++) {
            let d = copies[base + o];
            if all(d.position == c.position) {
                at = base + o;
                if d.phase == c.phase {
                    phased = base + o;
                }
            }
        }
        if at == NONE {
            tell(7u, 1u);
        } else if phased == NONE {
            tell(8u, 1u);
        } else {
            tell(9u, 1u);
            atomicMax(&tally[10], copies[phased].feedback);
            atomicMax(&tally[11], want);
            atomicMax(&tally[12], nodes[n].x);
            atomicMax(&tally[13], c.phase + 1u);
        }
    }
}

const WAITING: u32 = 0xfffffffeu;
const LOST: u32 = 0xfffffffdu;

// Node n's feedback for the packet `p`: the index of its copy with it; NONE if the node doesn't
// exist; WAITING if it hasn't given feedback yet; LOST if it moved past the packet without it.
fn look(n: u32, p: Copy) -> u32 {
    if !exists(n) {
        return NONE;
    }
    let f = feedback_of(n, p);
    if f != NONE {
        return f;
    }
    if nodes[n].x > p.phase {
        return LOST;
    }
    return WAITING;
}

@compute @workgroup_size(64)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    let base = i * params.capacity;
    var kept = 0u;
    var waited = 0u;
    var losses = 0u;
    for (var o = 0u; o < counts[i]; o++) {
        let p = copies[base + o];
        let before = p.intention;
        let l = nearest(before);
        let fb = vec3(look(l.x, p), look(l.y, p), look(l.z, p));
        let waiting = fb.x == WAITING || fb.y == WAITING || fb.z == WAITING;
        let lost = fb.x == LOST || fb.y == LOST || fb.z == LOST;
        if lost {
            losses += 1u;
            why_lost(p, l);
            continue;
        }
        var s = p;
        if !waiting {
            s = advance(p, l, fb);
        } else {
            waited += 1u;
        }
        stepped[base + kept] = Stepped(s, before);
        kept += 1u;
    }
    counts[node_count() + i] = kept;
    tell(1u, counts[i]);
    tell(2u, kept - waited);
    tell(3u, waited);
    tell(4u, losses);
}

// The packet step, as any copy runs it, given its locale and their feedback.
// A contact from node n's feedback `f` for `p`, if earlier on its move than `hit` (t, normal).
fn contact(hit: vec3<f32>, p: Copy, n: u32, f: u32) -> vec3<f32> {
    if f == NONE || (copies[f].feedback & CROSSES) != CROSSES {
        return hit;
    }
    let by = p.intention - p.position;
    let at = copies[f].point;
    let normal = bound(n);
    let s0 = dot(p.position - at, normal);
    let s1 = dot(p.position + by - at, normal);
    if s0 >= -1e-5 && s1 < 0.0 {
        let t = max(s0 / (s0 - s1), 0.0);
        if t < hit.x {
            return vec3(t, normal);
        }
    }
    return hit;
}

// A local node's pull on a packet of hue c: (toward x, toward y, own, takers).
fn meeting(n: u32, p: Copy, c: u32, next: u32) -> vec4<f32> {
    if !exists(n) {
        return vec4(0.0);
    }
    let m = colors[node_count() + n];
    var all_of = 0u;
    for (var h = 0u; h < HUES; h++) {
        all_of += mixed(m, h);
    }
    let toward = (node_spot(n) - p.position) * f32(all_of - mixed(m, c));
    return vec4(toward, f32(mixed(m, c)), f32(mixed(m, next)));
}

fn bound_if(n: u32) -> vec2<f32> {
    if exists(n) {
        return bound(n);
    }
    return vec2(0.0);
}

fn advance(p: Copy, l: vec3<u32>, fb: vec3<u32>) -> Copy {
    // Travel like a Roomba: the earliest contact ends the move.
    let by = p.intention - p.position;
    var hit = vec3(3.4e38, 0.0, 0.0);
    hit = contact(hit, p, l.x, fb.x);
    hit = contact(hit, p, l.y, fb.y);
    hit = contact(hit, p, l.z, fb.z);
    let hit_t = hit.x;
    let hit_n = hit.yz;
    var position = p.position + by;
    var heading = p.heading;
    if hit_t < 3.0e38 {
        let t = max(hit_t - 1e-4 / max(length(by), 1e-6), 0.0);
        position = p.position + by * t;
        heading = reflect_off(heading, hit_n) * 1.0;
    }
    var sum = vec2(0.0, 0.0);
    sum = sum + bound_if(l.x);
    sum = sum + bound_if(l.y);
    sum = sum + bound_if(l.z);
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
        let m0 = meeting(l.x, p, c, next);
        let m1 = meeting(l.y, p, c, next);
        let m2 = meeting(l.z, p, c, next);
        var toward = vec2(0.0, 0.0);
        toward = toward + m0.xy;
        toward = toward + m1.xy;
        toward = toward + m2.xy;
        let own = u32(m0.z) + u32(m1.z) + u32(m2.z);
        let takers = u32(m0.w) + u32(m1.w) + u32(m2.w);
        let g = dot(toward, toward);
        if params.collide == 1u && g > 0.0 && dot(heading, toward) > 0.0 {
            heading = heading - toward * (2.0 * dot(heading, toward) / g);
        }
        let d = hash(bitcast<u32>(p.position.x) ^ hash(bitcast<u32>(p.position.y) ^ hash(p.phase ^ 0x9e3779b9u)));
        if takers > 0u && (d & 0xffffu) < params.convert * takers / (takers + own) {
            color = palette(next);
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
    return Copy(position, position + heading, heading, color, p.phase + 1u, p.age + 1u, p.feedback, p.point);
}

// Which of node i's sources a packet held under the intention `before` comes from: the first of
// them in that intention's locale (8 if none).
fn source_of(i: u32, before: vec2<f32>) -> u32 {
    let l = nearest(before);
    for (var s = 0u; s < 7u; s++) {
        let k = source(i, s);
        if k != NONE && in_locale(l, k) {
            return s;
        }
    }
    return 8u;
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

@compute @workgroup_size(64)
fn remember(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= node_count() {
        return;
    }
    let base = i * params.capacity;
    var n = 0u;
    var alive = 0u;
    var over = 0u;
    if exists(i) {
        for (var s = 0u; s < 7u; s++) {
            let k = source(i, s);
            if k == NONE || !exists(k) {
                continue;
            }
            for (var o = 0u; o < counts[node_count() + k]; o++) {
                let t = stepped[k * params.capacity + o];
                let l = nearest(t.copy.intention);
                let claimed = in_locale(l, i) && source_of(i, t.before) == s;
                if claimed && n >= params.capacity {
                    over += 1u;
                }
                if claimed && n < params.capacity {
                    var c = t.copy;
                    // A node keeps its own feedback beside the copies it already held.
                    if s != 0u {
                        c.feedback = 0u;
                    }
                    copies[base + n] = c;
                    n += 1u;
                    if first_of(l) == i {
                        alive += 1u;
                    }
                }
            }
        }
        if params.arrival_phase + 1u == nodes[i].x {
            var a = arrivals_from(i);
            while a < params.arrivals && arrivals[a].node == i {
                if n < params.capacity {
                    var c = arrivals[a].copy;
                    c.feedback = 0u;
                    copies[base + n] = c;
                    n += 1u;
                    if first_of(nearest(c.intention)) == i {
                        alive += 1u;
                    }
                }
                a += 1u;
            }
        }
    }
    counts[i] = n;
    tell(0u, alive);
    tell(5u, n);
    tell(6u, over);
}
