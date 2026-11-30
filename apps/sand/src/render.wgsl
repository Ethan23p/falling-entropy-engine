// The observer (the doc's View): samples the lattice into pixels, each cell a proper hexagon.
// Flat-topped hexes in columns, odd columns half a cell lower: the lattice's own topology.
//
// The render resolution is set apart from the screen: the lattice is drawn at `hex` virtual
// pixels per hexagon (corner to corner), and each virtual pixel covers `texel` screen pixels, so
// a low resolution shows chunky hexes at any screen size.

struct View {
    width: i32,
    height: i32,
    // The hexagon's size, centre to corner, in virtual pixels, and screen pixels per virtual pixel.
    size: f32,
    texel: f32,
    // The lattice's top-left on screen, in pixels.
    origin: vec2<f32>,
    // How dark hex edges draw, 0 to 1.
    edges: f32,
    // The ghost: the brush's pending stamp (`Placed`), its pieces (0: none) and material.
    ghost_pieces: u32,
    ghost_material: u32,
    // 1: cells draw as square bricks, 2 across, in the same column-offset pattern.
    bricks: u32,
    // The ghost's threshold, its last word in ghost[1].z.
    threshold0: u32,
    threshold1: u32,
    // Each centre in .xy (a uniform array's stride is 16 bytes); the origin in ghost[0].zw.
    ghost: array<vec4<i32>, 4>,
    // The focus: cells farther than .z hexes from axial .xy draw dimmed, when .w is 1.
    focus: vec4<i32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> cells: array<u32>;

// Four words a cell; the first two are its state words: the state (bits 0-19) and its phase
// (bits 20-31). See sim.wgsl.
const STATE_BITS: u32 = 22u;
const PHASE_MASK: u32 = 0x3ffu;
const SQRT3: f32 = 1.7320508;

// The index of cell i's current word, of the two it keeps: the one tagged with the later phase.
fn current(i: i32) -> i32 {
    let even = cells[4 * i] >> STATE_BITS;
    let odd = cells[4 * i + 1] >> STATE_BITS;
    return select(4 * i + 1, 4 * i, ((even - odd) & PHASE_MASK) == 1u);
}

const BEDROCK: vec3<f32> = vec3(0.031, 0.035, 0.047);
const AIR: vec3<f32> = vec3(0.075, 0.082, 0.106);
const SAND: vec3<f32> = vec3(0.871, 0.718, 0.431);
// Vacuum: a deep violet, darker than air and distinct from bedrock.
const VACUUM: vec3<f32> = vec3(0.098, 0.035, 0.157);
// Slate: a cool blue-grey stone; water: a clear mid blue.
const SLATE: vec3<f32> = vec3(0.322, 0.361, 0.420);
const WATER: vec3<f32> = vec3(0.165, 0.412, 0.773);

fn color(material: u32) -> vec3<f32> {
    // Codes past water read as vacuum.
    var colors = array<vec3<f32>, 7>(AIR, SAND, BEDROCK, VACUUM, SLATE, WATER, VACUUM);
    return colors[min(material, 6u)];
}

// The axial cell nearest fractional axial (q, r).
fn round_axial(q: f32, r: f32) -> vec2<i32> {
    let s = -q - r;
    var rq = round(q);
    var rr = round(r);
    let rs = round(s);
    let dq = abs(rq - q);
    let dr = abs(rr - r);
    let ds = abs(rs - s);
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    return vec2(i32(rq), i32(rr));
}

// The sim's hash (`random::hash`), for the ghost's tie-break; `mix` is a built-in here.
fn scramble(v0: u32) -> u32 {
    var v = v0;
    v ^= v >> 16u;
    v *= 0x7feb352du;
    v ^= v >> 15u;
    v *= 0x846ca68bu;
    return v ^ (v >> 16u);
}

fn hash(x: i32, y: i32, phase: u32, salt: u32) -> u32 {
    return scramble(u32(x) ^ scramble(u32(y) ^ scramble(phase ^ scramble(salt))));
}

// Whether the cell at axial `p` is under the ghost (`Placed::covers`, as the sim's `covers`).
fn under_ghost(p: vec2<i32>) -> bool {
    let a = p - view.ghost[0].zw;
    var hex = 0xffffffffu;
    var line = 0xffffffffu;
    for (var k = 0u; k < view.ghost_pieces; k++) {
        let d = a - view.ghost[k].xy;
        let h = u32(abs(d.x) + abs(d.y) + abs(d.x + d.y));
        let l = u32(d.x * d.x + d.x * d.y + d.y * d.y);
        if h < hex || (h == hex && l < line) {
            hex = h;
            line = l;
        }
    }
    let tie = ((hash(a.x, a.y, 0u, 0x7e7bu) & 0xffffu) << 16u) | (u32(a.x & 255) << 8u) | u32(a.y & 255);
    let t = vec3(view.threshold0, view.threshold1, u32(view.ghost[1].z));
    return hex < t.x || (hex == t.x && (line < t.y || (line == t.y && tie <= t.z)));
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the screen; the scissor keeps it to the lattice's area.
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    // The virtual pixel this screen pixel falls in, at its centre.
    let v = floor((pos.xy - view.origin) / view.texel) + 0.5;
    // Relative to cell (0, 0)'s centre, then to fractional axial coordinates (`lattice::to_axial`).
    let s = view.size;
    var x: i32;
    var y: i32;
    // How far inside its cell's edge the pixel is, in virtual pixels.
    var inset: f32;
    if view.bricks == 1u {
        x = i32(floor(v.x / (2.0 * s)));
        let down = v.y / (2.0 * s) - 0.5 * f32(x & 1);
        y = i32(floor(down));
        let local = vec2(v.x - 2.0 * s * f32(x), 2.0 * s * (down - f32(y)));
        inset = min(min(local.x, 2.0 * s - local.x), min(local.y, 2.0 * s - local.y));
    } else {
        let p = v - vec2(s, 0.5 * SQRT3 * s);
        let h = round_axial(p.x * 2.0 / (3.0 * s), (-p.x / 3.0 + p.y * SQRT3 / 3.0) / s);
        x = h.x;
        y = h.y + (h.x - (h.x & 1)) / 2;
        let centre = vec2(1.5 * s * f32(h.x), SQRT3 * s * (f32(h.y) + 0.5 * f32(h.x)));
        let d = abs(p - centre);
        inset = 0.5 * SQRT3 * s - max(d.y, 0.5 * SQRT3 * d.x + 0.5 * d.y);
    }
    if x < 0 || x >= view.width || y < 0 || y >= view.height {
        discard;
    }
    // Axial coordinates (`lattice::to_axial`), for the ghost.
    let a = vec2(x, y - (x - (x & 1)) / 2);
    var c = color(cells[current(y * view.width + x)] & 7u);

    // Edges: darker within a virtual pixel of the cell's sides.
    if inset < 1.0 && s >= 3.0 {
        c = c * (1.0 - view.edges);
    }

    // The focus: outside it, cells sink toward the backdrop.
    if view.focus.w == 1 {
        let d = a - view.focus.xy;
        if max(max(abs(d.x), abs(d.y)), abs(d.x + d.y)) > view.focus.z {
            c = c * 0.28;
        }
    }

    // The ghost: the brush's pending stamp, washed toward its material and lightened.
    if view.ghost_pieces > 0u && under_ghost(a) {
        c = mix(c, color(view.ghost_material), 0.6) + vec3(0.12);
    }
    return vec4(c, 1.0);
}
