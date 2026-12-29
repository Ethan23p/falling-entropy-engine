// The play field, drawn from what its cells publish. The first pass reads each region once (a square, a
// hexagon or a triangle, at any resolution) into a small picture with one texel to a region. The second
// draws every pixel from that picture, or reads the fields at the pixel itself.

struct Look {
    // Where the field's origin is on screen, pixels per cell, and one texel's worth of a region in cells.
    origin: vec2f,
    scale: f32,
    size: f32,
    // Columns and rows of cells.
    cells: vec2i,
    // The first region, and how many there are.
    first: vec2i,
    dims: vec2i,
    // What a region is: 0 none (every pixel by itself), 1 triangles, 2 squares, 3 hexagons.
    shape: u32,
    // What makes matter: 0 the local density, 1 a ball for each cell's field, 2 a ball for each packet.
    source: u32,
    // How a region's rows sit: how far apart for their width, and whether every other one is shifted by half.
    tall: f32,
    offset: u32,
    // 0 rough: regions as they are. 1 rounded: they flow into each other. 2 the fields' own outline. 3 sloped:
    // straight cuts from one to the next.
    edges: u32,
    round: f32,
    soft: f32,
    // The local density from which a place is matter.
    dense: f32,
    // Balls: how large, whether by their density field, by mass to which power, and how far they flow together.
    ball: f32,
    ball_fields: u32,
    ball_power: f32,
    blend: f32,
    blend_all: u32,
    shade: f32,
    // 0 none, 1 dots at the cells' centers, 2 dots at their corners, 3 lines around them, 4 triangles too.
    lattice: u32,
    lattice_size: f32,
    lattice_opacity: f32,
    lattice_over: u32,
    lattice_ink: u32,
    environment: u32,
    edge_ink: u32,
    edge_width: f32,
    // How many rings of cells around a place can matter to it.
    rings: i32,
    // How many straight edges bound the field, and what solids look like.
    bounds: u32,
    solid_ink: u32,
    pad0: u32,
    // Where the steps that slate is read at start, how far apart they are, and how many to a row: 0 for no slate.
    slate_from: vec2f,
    slate_step: f32,
    slate_wide: u32,
};

struct Cell {
    // The density field: its origin from the cell's center, its value there, and how it falls.
    origin: vec2f,
    value: f32,
    slope: f32,
    ink: u32,
    ground: u32,
    // Its packets, and whether it is a wall.
    first: u32,
    count: u32,
    // The edges of the solids that reach into it: from which one, and up to which.
    edges_from: u32,
    edges_to: u32,
};

const WALL = 0x80000000u;

struct Grain {
    at: vec2f,
    mass: f32,
    ink: u32,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var<storage, read> cells: array<Cell>;
@group(0) @binding(2) var<storage, read> grains: array<Grain>;
// Edges of solids: the way in, how far along that each lies, and 1 for the last one of a solid. Those that bound
// the field come first, one to a solid, and then each cell's.
@group(0) @binding(3) var<storage, read> solid_edges: array<vec4f>;
// How dense slate makes the field, at even steps over it.
@group(0) @binding(4) var<storage, read> slate_steps: array<f32>;
@group(1) @binding(0) var inks: texture_2d<f32>;
@group(1) @binding(1) var grounds: texture_2d<f32>;

const ROW = 0.8660254;
const TIP = 0.57735027;
// Which of two cells a center right between them goes to, in cells: the one on its right, or below.
const NUDGE = vec2f(0.02, 0.013);

fn rgb(ink: u32) -> vec3f {
    return vec3f(f32((ink >> 16u) & 255u), f32((ink >> 8u) & 255u), f32(ink & 255u)) / 255.0;
}

fn odd(row: i32) -> f32 {
    return f32(row & 1);
}

fn spot(c: vec2i) -> vec2f {
    return vec2f(f32(c.x) + 0.5 * odd(c.y), f32(c.y) * ROW);
}

fn exists(c: vec2i) -> bool {
    return all(c >= vec2i(0)) && all(c < look.cells);
}

fn cell(c: vec2i) -> Cell {
    return cells[c.y * look.cells.x + c.x];
}

fn is_wall(c: vec2i) -> bool {
    return (cell(c).count & WALL) != 0u;
}

/// The place of the cell whose region holds `p`, there or not.
fn region_of(p: vec2f) -> vec2i {
    let r = i32(floor(p.y / ROW));
    let a = vec2i(i32(round(p.x - 0.5 * odd(r))), r);
    let b = vec2i(i32(round(p.x - 0.5 * odd(r + 1))), r + 1);
    return select(b, a, distance(p, spot(a)) <= distance(p, spot(b)));
}

// Regions. Each has a place in the small picture, and a center.

fn across() -> vec2f {
    return vec2f(look.size, look.size * look.tall);
}

fn center(i: vec2i) -> vec2f {
    if look.shape == 1u {
        // Triangles with an edge as long as a cell's side over the resolution, out of a slanted grid.
        let e = look.size * TIP;
        let u = i.x >> 1u;
        let v = i.y - (u >> 1u);
        let third = f32(1 + (i.x & 1)) / 3.0;
        return (f32(u) + third) * e * vec2f(ROW, 0.5) + (f32(v) + third) * e * vec2f(0.0, 1.0);
    }
    let shift = select(0.0, 0.5 * odd(i.y), look.offset != 0u || look.shape == 3u);
    return vec2f(f32(i.x) + shift, f32(i.y)) * across();
}

fn region(p: vec2f) -> vec2i {
    if look.shape == 1u {
        let e = look.size * TIP;
        let a = p.x / (e * ROW);
        let b = p.y / e - 0.5 * a;
        let u = i32(floor(a));
        let v = i32(floor(b));
        let far = select(0, 1, fract(a) + fract(b) > 1.0);
        return vec2i(u * 2 + far, v + (u >> 1u));
    }
    let s = across();
    if look.shape == 3u {
        let r = i32(floor(p.y / s.y));
        let a = vec2i(i32(round(p.x / s.x - 0.5 * odd(r))), r);
        let b = vec2i(i32(round(p.x / s.x - 0.5 * odd(r + 1))), r + 1);
        return select(b, a, distance(p, center(a)) <= distance(p, center(b)));
    }
    let r = i32(round(p.y / s.y));
    let shift = select(0.0, 0.5 * odd(r), look.offset != 0u);
    return vec2i(i32(round(p.x / s.x - shift)), r);
}

// Matter. All of these give an ink, and how far inside matter a place is (0 at the outline, below it outside).

/// The local density: the average of the three cells nearest `p`, in the ink of the densest there.
fn local_density(p: vec2f) -> vec4f {
    let home = region_of(p);
    var near = array<vec2f, 3>(vec2f(9.0, 0.0), vec2f(9.0, 0.0), vec2f(9.0, 0.0));
    var ink = array<u32, 3>(0u, 0u, 0u);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = home + vec2i(x, y);
            if !exists(c) {
                continue;
            }
            let k = cell(c);
            let at = spot(c);
            let one = vec2f(distance(p, at), max(k.value - k.slope * distance(p, at + k.origin), 0.0));
            if one.x < near[0].x {
                near[2] = near[1];
                ink[2] = ink[1];
                near[1] = near[0];
                ink[1] = ink[0];
                near[0] = one;
                ink[0] = k.ink;
            } else if one.x < near[1].x {
                near[2] = near[1];
                ink[2] = ink[1];
                near[1] = one;
                ink[1] = k.ink;
            } else if one.x < near[2].x {
                near[2] = one;
                ink[2] = k.ink;
            }
        }
    }
    var most = 0;
    if near[1].y > near[most].y {
        most = 1;
    }
    if near[2].y > near[most].y {
        most = 2;
    }
    return vec4f(rgb(ink[most]), (near[0].y + near[1].y + near[2].y) / 3.0 - look.dense);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / max(k, 1e-6);
    return min(a, b) - h * h * k * 0.25;
}

/// How large the ball of a field of this value is: as far as the field by itself is dense enough, or by mass.
fn radius(value: f32, slope: f32) -> f32 {
    if look.ball_fields != 0u {
        return look.ball * max(value - 3.0 * look.dense, 0.0) / max(slope, 1e-6);
    }
    return look.ball * pow(max(value, 1e-6), look.ball_power);
}

/// One more ball at a distance: what is nearest so far, and the balls flowing together, all or of one ink.
struct Balls {
    ink: u32,
    near: f32,
    all: f32,
};

fn first_ball(balls: Balls, far: f32, ink: u32) -> Balls {
    if far < balls.near {
        return Balls(ink, far, balls.all);
    }
    return balls;
}

/// A ball for each cell's field, or for each packet. With `own` a region: a packet in it always shows.
fn balls(p: vec2f, own: vec2i, by_region: bool) -> vec4f {
    let home = region_of(p);
    var b = Balls(0u, 1e3, 1e3);
    var heaviest = 0.0;
    var inside = 0u;
    // Twice, since which ink is nearest has to be known before the ones like it can flow together.
    for (var turn = 0; turn < 2; turn++) {
        for (var y = -look.rings; y <= look.rings; y++) {
            for (var x = -look.rings; x <= look.rings; x++) {
                let c = home + vec2i(x, y);
                if !exists(c) {
                    continue;
                }
                let k = cell(c);
                let n = k.count & 0xffffu;
                if n == 0u {
                    continue;
                }
                if look.source == 1u {
                    let far = distance(p, spot(c) + k.origin) - radius(k.value, k.slope);
                    if turn == 0 {
                        b = first_ball(b, far, k.ink);
                    } else if look.blend_all != 0u || k.ink == b.ink {
                        b.all = smin(b.all, far, look.blend);
                    }
                    continue;
                }
                for (var j = 0u; j < n; j++) {
                    let g = grains[k.first + j];
                    let far = distance(p, g.at) - radius(g.mass, g.mass * k.slope / max(k.value, 1e-6));
                    if turn == 0 {
                        b = first_ball(b, far, g.ink);
                        if by_region && g.mass > heaviest && all(region(g.at) == own) {
                            heaviest = g.mass;
                            inside = g.ink;
                        }
                    } else if look.blend_all != 0u || g.ink == b.ink {
                        b.all = smin(b.all, far, look.blend);
                    }
                }
            }
        }
        if heaviest > 0.0 {
            return vec4f(rgb(inside), 1.0);
        }
    }
    return vec4f(rgb(b.ink), -b.all);
}

fn matter(p: vec2f, own: vec2i, by_region: bool) -> vec4f {
    if look.source == 0u {
        return local_density(p);
    }
    return balls(p, own, by_region);
}

struct Read {
    // The ink, and whether there is matter: over 0.
    @location(0) ink: vec4f,
    // The ground, and 0 outside the field, 0.5 for a wall, 1 for an open place.
    @location(1) ground: vec4f,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

/// One region, read once.
@fragment
fn read_regions(@builtin(position) at: vec4f) -> Read {
    let own = vec2i(at.xy) + look.first;
    let p = center(own);
    let within = p + select(NUDGE, vec2f(0.0), look.shape != 2u);
    var c = region_of(within);
    if look.bounds != 0u {
        // Regions go on past the cells, so that the straight edge alone says where the field ends.
        c = clamp(c, vec2i(0), look.cells - 1);
    }
    // Triangles are a sixth of a cell at the same width, so they stay smaller than one for longer.
    let small = look.size < select(0.999, 1.999, look.shape == 1u);
    if (small || look.size < 1.001) && !exists(c) {
        return Read(vec4f(0.0), vec4f(rgb(look.environment), 0.0));
    }
    if small {
        let k = cell(c);
        if is_wall(c) {
            return Read(vec4f(0.0), vec4f(rgb(k.ground), 0.5));
        }
        let m = matter(p + NUDGE * 0.1, own, true);
        return Read(vec4f(m.rgb, m.a), vec4f(rgb(k.ground), 1.0));
    }
    // As large as a cell or larger: it shows whole cells, the one with the most in it.
    let n = i32(ceil(look.size)) - 1;
    let across_it = across() / f32(2 * n + 1);
    var most = 0.0;
    var ink = 0u;
    var walls = 0;
    var some = false;
    var ground = look.environment;
    var wall_ground = look.environment;
    for (var y = -n; y <= n; y++) {
        for (var x = -n; x <= n; x++) {
            let there = region_of(within + vec2f(f32(x), f32(y)) * across_it);
            if !exists(there) {
                continue;
            }
            some = true;
            let one = cell(there);
            if is_wall(there) {
                walls++;
                wall_ground = one.ground;
            } else {
                ground = one.ground;
                if one.value > most {
                    most = one.value;
                    ink = one.ink;
                }
            }
        }
    }
    if !some {
        return Read(vec4f(0.0), vec4f(rgb(look.environment), 0.0));
    }
    if most == 0.0 && f32(walls) >= 0.4 * f32((2 * n + 1) * (2 * n + 1)) {
        return Read(vec4f(0.0), vec4f(rgb(wall_ground), 0.5));
    }
    return Read(vec4f(rgb(ink), select(-1.0, 1.0, most > 0.0)), vec4f(rgb(ground), 1.0));
}

struct Texel {
    ink: vec4f,
    ground: vec4f,
};

fn texel(i: vec2i) -> Texel {
    let t = i - look.first;
    if any(t < vec2i(0)) || any(t >= look.dims) {
        return Texel(vec4f(0.0, 0.0, 0.0, -1.0), vec4f(rgb(look.environment), 0.0));
    }
    return Texel(textureLoad(inks, t, 0), textureLoad(grounds, t, 0));
}

/// Regions flowing into each other: around `p`, how much of what is near is matter, in the ink with the most.
fn rounded(p: vec2f) -> vec4f {
    let own = region(p);
    let wide = select(1, 3, look.shape == 1u);
    let unit = select(across(), vec2f(look.size * 0.5), look.shape == 1u);
    var inks = array<vec4f, 21>();
    var n = 0;
    var all = 0.0;
    var some = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -wide; x <= wide; x++) {
            let i = own + vec2i(x, y);
            let far = length((p - center(i)) / unit) / 1.25;
            let near = max(1.0 - far * far, 0.0);
            var weight = near * near;
            if x == 0 && y == 0 {
                // The less rounding, the more a region counts for itself.
                weight += (1.0 - look.round) * 4.0;
            }
            if weight <= 0.0 {
                continue;
            }
            let t = texel(i);
            // What is past the field or a wall counts as much matter as empty space, so a body stays flush.
            if t.ground.a < 0.75 {
                continue;
            }
            all += weight;
            if t.ink.a > 0.0 {
                some += weight;
                inks[n] = vec4f(t.ink.rgb, weight);
                n++;
            }
        }
    }
    var best = vec4f(0.0);
    var next = vec4f(0.0);
    for (var i = 0; i < n; i++) {
        var sum = 0.0;
        for (var j = 0; j < n; j++) {
            if all3(inks[i].rgb, inks[j].rgb) {
                sum += inks[j].a;
            }
        }
        if sum > best.a + 1e-5 && !all3(inks[i].rgb, best.rgb) {
            next = best;
            best = vec4f(inks[i].rgb, sum);
        } else if sum > next.a && !all3(inks[i].rgb, best.rgb) {
            next = vec4f(inks[i].rgb, sum);
        }
    }
    let sharp = look.scale * look.size * 0.6;
    let mixed = clamp(0.5 + (best.a - next.a) / max(all, 1e-5) * sharp, 0.0, 1.0);
    return vec4f(mix(next.rgb, best.rgb, mixed), some / max(all, 1e-5) - 0.5);
}

/// Regions joined by straight cuts. Between the centers of regions next to each other, how much matter there is
/// changes evenly, a flat facet, so its outline is a straight line across each. This gives the ink with the most
/// at `p`, how far inside matter that is, and how fast it changes there.
struct Facet {
    ink: vec4f,
    slope: f32,
};

fn sloped(p: vec2f) -> Facet {
    // The regions in a ring around a point near `p`: six triangles, four squares, or three of the others.
    var ring = array<vec2f, 6>();
    var n = 3;
    if look.shape == 1u {
        let e = look.size * TIP;
        let a = p.x / (e * ROW);
        let b = p.y / e - 0.5 * a;
        var corner = vec2f(0.0);
        var near = 1e9;
        for (var k = 0; k < 4; k++) {
            let at = floor(vec2f(a, b)) + vec2f(f32(k & 1), f32(k >> 1u));
            let there = at.x * e * vec2f(ROW, 0.5) + at.y * e * vec2f(0.0, 1.0);
            if distance(p, there) < near {
                near = distance(p, there);
                corner = there;
            }
        }
        n = 6;
        for (var k = 0; k < 6; k++) {
            let side = 1.0471976 * f32(k);
            ring[k] = corner + vec2f(cos(side), sin(side)) * e * TIP;
        }
    } else {
        let s = across();
        let r = floor(p.y / s.y);
        if look.shape == 2u && look.offset == 0u {
            n = 4;
            let i = floor(p.x / s.x);
            ring[0] = vec2f(i, r) * s;
            ring[1] = vec2f(i + 1.0, r) * s;
            ring[2] = vec2f(i + 1.0, r + 1.0) * s;
            ring[3] = vec2f(i, r + 1.0) * s;
        } else {
            let f = p.y / s.y - r;
            let shift = 0.5 * odd(i32(r));
            let q = p.x / s.x - shift - 0.5 * f;
            let i = floor(q) + shift;
            ring[0] = vec2f(i + 1.0, r) * s;
            ring[1] = vec2f(i + 0.5, r + 1.0) * s;
            ring[2] = select(vec2f(i, r), vec2f(i + 1.5, r + 1.0), fract(q) + f > 1.0) * s;
        }
    }
    var all = array<Texel, 6>();
    var middle = vec2f(0.0);
    var mean = 0.0;
    var open = 0.0;
    for (var k = 0; k < n; k++) {
        middle += ring[k] / f32(n);
        all[k] = texel(region(ring[k]));
        if look.source != 0u {
            // A region that holds a packet says 1, however small it is: no region counts beyond its own size.
            all[k].ink.a = clamp(all[k].ink.a, -0.5 * look.size, 0.5 * look.size);
        }
        if all[k].ground.a > 0.75 {
            mean += all[k].ink.a;
            open += 1.0;
        }
    }
    if open == 0.0 {
        return Facet(vec4f(0.0, 0.0, 0.0, -1.0), 1.0);
    }
    mean /= open;
    // Past the field or in a wall it goes on as it is here, so a body stays flush.
    var sum = 0.0;
    for (var k = 0; k < n; k++) {
        if all[k].ground.a <= 0.75 {
            all[k].ink.a = mean;
        }
        sum += all[k].ink.a / f32(n);
    }
    // The part of the ring that `p` is in: between the middle, where it is their mean, and two of them.
    var best = 0;
    var u = 0.0;
    var v = 0.0;
    var most = -1e9;
    for (var k = 0; k < n; k++) {
        let a = ring[k] - middle;
        let b = ring[(k + 1) % n] - middle;
        let d = p - middle;
        let whole = a.x * b.y - a.y * b.x;
        let one = (d.x * b.y - d.y * b.x) / whole;
        let two = (a.x * d.y - a.y * d.x) / whole;
        if min(one, two) > most {
            most = min(one, two);
            best = k;
            u = one;
            v = two;
        }
    }
    let after = (best + 1) % n;
    let a = ring[best] - middle;
    let b = ring[after] - middle;
    let to_a = all[best].ink.a - sum;
    let to_b = all[after].ink.a - sum;
    let slope = vec2f(to_a * b.y - to_b * a.y, to_b * a.x - to_a * b.x) / (a.x * b.y - a.y * b.x);
    // The ink with the most in it at `p`.
    var ink = vec3f(0.0);
    var share = 0.0;
    for (var k = 0; k < n; k++) {
        if all[k].ink.a <= 0.0 || all[k].ground.a <= 0.75 {
            continue;
        }
        var held = 0.0;
        for (var j = 0; j < n; j++) {
            if all[j].ink.a > 0.0 && all[j].ground.a > 0.75 && all3(all[j].ink.rgb, all[k].ink.rgb) {
                held += (1.0 - u - v) / f32(n) + select(0.0, u, j == best) + select(0.0, v, j == after);
            }
        }
        if held > share + 1e-5 {
            share = held;
            ink = all[k].ink.rgb;
        }
    }
    return Facet(vec4f(ink, sum + u * to_a + v * to_b), length(slope));
}

/// How dense slate makes `p`, between the steps it was worked out at. It is solid from 1.
fn slate_at(p: vec2f) -> f32 {
    let at = max((p - look.slate_from) / look.slate_step, vec2f(0.0));
    let wide = i32(look.slate_wide);
    let tall = i32(arrayLength(&slate_steps)) / wide;
    let first = min(vec2i(at), vec2i(wide - 2, tall - 2));
    let part = clamp(at - vec2f(first), vec2f(0.0), vec2f(1.0));
    let k = first.y * wide + first.x;
    let above = mix(slate_steps[k], slate_steps[k + 1], part.x);
    let below = mix(slate_steps[k + wide], slate_steps[k + wide + 1], part.x);
    return mix(above, below, part.y);
}

/// Solids over what is drawn so far, their edges smoothed over a pixel: those of the cell at `c`, and what bounds
/// the field over all of it.
fn with_solids(color: vec3f, p: vec2f, c: vec2i, pixel: f32) -> vec3f {
    var out = color;
    if exists(c) {
        // Solids that reach into each other are one: what counts is how deep in the deepest `p` is.
        let k = cell(c);
        var deepest = -1e9;
        var depth = 1e9;
        for (var e = k.edges_from; e < k.edges_to; e++) {
            let edge = solid_edges[e];
            depth = min(depth, dot(p, edge.xy) - edge.z);
            if edge.w > 0.0 {
                deepest = max(deepest, depth);
                depth = 1e9;
            }
        }
        // Half a pixel wider, so that pieces that meet are drawn without a line between them.
        out = solid_over(out, look.solid_ink, deepest + 0.5 * pixel, pixel);
    }
    if look.slate_wide > 0u && exists(c) {
        let here = slate_at(p);
        if here > 0.0 {
            // How fast it changes here says how wide a pixel is in it.
            let by = 0.5 * look.slate_step;
            let across = slate_at(p + vec2f(by, 0.0)) - slate_at(p - vec2f(by, 0.0));
            let down = slate_at(p + vec2f(0.0, by)) - slate_at(p - vec2f(0.0, by));
            let rises = max(length(vec2f(across, down)) / (2.0 * by), 1.0);
            out = solid_over(out, look.solid_ink, (here - 1.0) / rises, pixel);
        }
    }
    var past = -1e9;
    for (var e = 0u; e < look.bounds; e++) {
        let edge = solid_edges[e];
        past = max(past, dot(p, edge.xy) - edge.z);
    }
    return solid_over(out, look.environment, past, pixel);
}

fn solid_over(color: vec3f, ink: u32, depth: f32, pixel: f32) -> vec3f {
    let line = clamp((look.edge_width - depth) / pixel + 0.5, 0.0, 1.0) * step(1e-6, look.edge_width);
    return mix(color, mix(rgb(ink), rgb(look.edge_ink), line), clamp(depth / pixel + 0.5, 0.0, 1.0));
}

fn all3(a: vec3f, b: vec3f) -> bool {
    return all(abs(a - b) < vec3f(0.002));
}

/// Dots or lines for the cells themselves: how much of one is at `p`.
fn lattice(p: vec2f, c: vec2i, pixel: f32) -> f32 {
    if look.lattice == 0u || !exists(c) {
        return 0.0;
    }
    let v = p - spot(c);
    var far = 9.0;
    if look.lattice == 1u {
        far = length(v);
    }
    for (var k = 0; k < 6; k++) {
        let side = 1.0471976 * f32(k);
        let corner = vec2f(cos(side + 0.5235988), sin(side + 0.5235988));
        if look.lattice == 2u {
            far = min(far, distance(v, corner * TIP));
        }
        if look.lattice >= 3u {
            far = min(far, 0.5 - dot(v, vec2f(cos(side), sin(side))));
        }
        if look.lattice == 4u && dot(v, corner) >= 0.0 {
            far = min(far, abs(v.x * corner.y - v.y * corner.x));
        }
    }
    let size = max(look.lattice_size, 0.6 * pixel);
    return clamp((size - far) / pixel + 0.5, 0.0, 1.0) * look.lattice_opacity;
}

/// How much of the line where cells end is at `p`.
fn outline(p: vec2f, c: vec2i, pixel: f32) -> f32 {
    if look.edge_width <= 0.0 || !exists(c) || is_wall(c) {
        return 0.0;
    }
    let v = p - spot(c);
    var far = 9.0;
    for (var k = 0; k < 6; k++) {
        let side = 1.0471976 * f32(k);
        let way = vec2f(cos(side), sin(side));
        let from_it = 0.5 - dot(v, way);
        if from_it < look.edge_width + pixel {
            let next = region_of(spot(c) + way);
            if !exists(next) || is_wall(next) {
                far = min(far, from_it);
            }
        }
    }
    return clamp((look.edge_width - far) / pixel + 0.5, 0.0, 1.0);
}

fn over(below: vec3f, ink: vec4f, ground: vec3f) -> vec3f {
    // Shaded, thin matter shows some of the ground.
    let thin = clamp(ink.a / max(look.dense, 0.05), 0.0, 1.0);
    return mix(ink.rgb, ground, look.shade * (1.0 - thin));
}

@fragment
fn draw(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = 1.0 / look.scale;
    let p = (at.xy - look.origin) * pixel;
    let c = region_of(p);
    let environment = rgb(look.environment);
    var color = vec3f(0.0);
    let soft = max(look.soft, 0.0);

    // The ground, and matter on regions as they are, smoothed over the pixel.
    var ground = vec3f(0.0);
    var open = 0.0;
    var rough = vec4f(0.0);
    if look.shape == 0u {
        var here = environment;
        if exists(c) {
            here = rgb(cell(c).ground);
            open = select(1.0, 0.0, is_wall(c));
        }
        ground = here;
    } else {
        for (var k = 0; k < 4; k++) {
            let by = (vec2f(f32(k & 1), f32(k >> 1u)) - 0.5) * 0.5 * pixel;
            let t = texel(region(p + by));
            ground += t.ground.rgb * 0.25;
            open += select(0.0, 0.25, t.ground.a > 0.75);
            if t.ink.a > 0.0 {
                rough += vec4f(over(t.ground.rgb, t.ink, t.ground.rgb), 1.0) * 0.25;
            }
        }
    }
    // Regions larger than cells end where the field does.
    if look.size > 1.001 && look.shape != 0u && !exists(c) {
        return vec4f(environment, 1.0);
    }
    let marks = max(lattice(p, c, pixel), 0.0);
    let ink = rgb(look.lattice_ink);
    color = ground;
    if look.lattice_over == 0u {
        color = mix(color, ink, marks);
    }

    if look.shape != 0u && look.edges == 0u {
        color = color * (1.0 - rough.a) + rough.rgb;
    } else if look.shape != 0u && look.edges == 1u {
        let m = rounded(p);
        let sharp = max(look.size * look.scale * 0.6, 1.0) / (1.0 + soft * look.scale);
        color = mix(color, m.rgb, clamp(m.a * sharp * 2.0 + 0.5, 0.0, 1.0) * open);
    } else if look.shape != 0u && look.edges == 3u {
        let m = sloped(p);
        let covered = clamp(m.ink.a / (max(m.slope, 1e-4) * pixel + soft) + 0.5, 0.0, 1.0) * open;
        color = mix(color, over(ground, m.ink, ground), covered);
    } else {
        // The outline is the fields' own.
        var m = matter(p, vec2i(0), false);
        var edge = pixel;
        if look.source == 0u {
            // How fast the density changes here says how wide a pixel is in it.
            let dx = local_density(p + vec2f(pixel, 0.0)).a - m.a;
            let dy = local_density(p + vec2f(0.0, pixel)).a - m.a;
            edge = clamp(length(vec2f(dx, dy)), 1e-4, 4.0 * pixel);
        }
        let covered = clamp(m.a / (edge + soft) + 0.5, 0.0, 1.0) * open;
        var paint = over(ground, m, ground);
        if look.shape != 0u {
            let t = texel(region(p));
            if t.ink.a > 0.0 {
                paint = over(ground, vec4f(t.ink.rgb, m.a), ground);
            }
        }
        color = mix(color, paint, covered);
    }
    if look.lattice_over != 0u {
        color = mix(color, ink, marks);
    }
    color = mix(color, rgb(look.edge_ink), outline(p, c, pixel));
    color = with_solids(color, p, c, pixel);
    return vec4f(color, 1.0);
}
