//! Play fields: the physics a large-scale sim starts from, and its starting particles.
//!
//! - **Basic:** a rectangular outer boundary around the nodes, in the screen's orientation.
//! - **Bolt:** a hexagonal outer boundary and a square inner boundary.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use crate::capability::mix;
use crate::physics::ROW;
use crate::{Arrangement, Barrier, Physics, Polygon, Pos};

/// A play field's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayField {
    Basic,
    Bolt,
}

impl PlayField {
    pub const ALL: [PlayField; 2] = [PlayField::Basic, PlayField::Bolt];

    pub fn name(self) -> &'static str {
        match self {
            PlayField::Basic => "Basic",
            PlayField::Bolt => "Bolt",
        }
    }
}

/// Nodes along the long side and the short side, of the largest field (benches and parity tests).
pub const SIZE: (u32, u32) = (720, 480);

/// Densities of space a play field can have: nodes across it each way. The field covers the same
/// space whatever its density.
pub const DENSITIES: [u32; 9] = [30, 60, 90, 120, 180, 240, 360, 480, 720];

/// Particle quantities, as a fraction of the node count: from well below it to well above.
pub const LEVELS: [(u32, u32); 6] = [(1, 16), (1, 4), (1, 2), (1, 1), (2, 1), (4, 1)];

/// The particles' colours, a few, laid out in bands across the field at the start.
pub const COLORS: [u32; 5] = crate::hosted::PALETTE;

/// How many particles a level holds on `nodes` nodes.
pub fn count(level: usize, nodes: usize) -> usize {
    let (num, den) = LEVELS[level.min(LEVELS.len() - 1)];
    nodes * num as usize / den as usize
}

/// The physics of a play field `columns` by `rows` nodes (offset rows): its arrangement and
/// barriers, with the default rules.
pub fn physics(field: PlayField, columns: u32, rows: u32) -> Physics {
    let arrangement = Arrangement::OffsetRows { columns, rows };
    let (w, h) = (columns as f32 - 0.5, (rows - 1) as f32 * ROW);
    let barriers = match field {
        // Along the outermost nodes, so every stretch of it is within a node's read.
        PlayField::Basic => vec![Barrier::bounds(Pos::new(0.0, 0.0), Pos::new(w, h), 1.0)],
        PlayField::Bolt => {
            let center = Pos::new(w * 0.5, h * 0.5);
            // A hexagon with corners along the long side, as large as fits.
            let wide = w >= h;
            let (long, short) = if wide { (w, h) } else { (h, w) };
            let radius = (long * 0.5).min(short / 3f32.sqrt()) - 0.5;
            let angle = if wide { 0.0 } else { FRAC_PI_2 };
            vec![
                Barrier::Enclosure(Polygon::regular(center, radius, 6, angle, 1.0)),
                Barrier::Solid(Polygon::regular(center, radius * 0.3, 4, FRAC_PI_4, 1.0)),
            ]
        }
    };
    Physics { arrangement, barriers, ..Physics::default() }
}

/// Where the starting particles go and their colours: `count` spots spread at random over the
/// open space, coloured by which band across the field they fall in.
pub fn seeds(physics: &Physics, count: usize, seed: u64) -> Vec<(Pos, u32)> {
    let corners = physics.barriers.iter().flat_map(|b| b.polygon().corners.iter().copied());
    let (lo, hi) = corners.fold((Pos::new(f32::MAX, f32::MAX), Pos::new(f32::MIN, f32::MIN)), |(lo, hi), c| {
        (Pos::new(lo.x.min(c.x), lo.y.min(c.y)), Pos::new(hi.x.max(c.x), hi.y.max(c.y)))
    });
    if lo.x > hi.x {
        return Vec::new();
    }
    let unit = |k: u64| (mix(seed ^ k) >> 40) as f32 / (1u64 << 24) as f32;
    let mut out = Vec::with_capacity(count);
    let mut k = 0u64;
    while out.len() < count && k < count as u64 * 8 + 64 {
        let p = Pos::new(lo.x + unit(2 * k) * (hi.x - lo.x), lo.y + unit(2 * k + 1) * (hi.y - lo.y));
        k += 1;
        if physics.open(p) {
            let band = (((p.x - lo.x) / (hi.x - lo.x)) * COLORS.len() as f32) as usize;
            out.push((p, COLORS[band.min(COLORS.len() - 1)]));
        }
    }
    out
}

/// v03.02: a play field as which nodes exist (`hosted`), seeded with `count` particles.
pub fn world(field: PlayField, columns: u32, rows: u32, count: usize, seed: u64) -> crate::hosted::World {
    let physics = physics(field, columns, rows);
    let speed = physics.speed;
    // Colours in wedges around the middle, so each borders the colours before and after it.
    let middle = Pos::new(columns as f32 * 0.5, rows as f32 * crate::ROW * 0.5);
    let wedge = |p: Pos| {
        let turn = (p.y - middle.y).atan2(p.x - middle.x) / std::f32::consts::TAU + 0.5;
        COLORS[((turn * COLORS.len() as f32) as usize).min(COLORS.len() - 1)]
    };
    let seeded: Vec<crate::hosted::Particle> = seeds(&physics, count, seed)
        .into_iter()
        .enumerate()
        .map(|(k, (position, _))| crate::hosted::Particle {
            position,
            heading: crate::heading(seed, k as u32, speed),
            color: wedge(position),
            phase: 0,
        })
        .collect();
    crate::hosted::World::new(columns, rows, |p| physics.open(p), &seeded)
}

/// v3.04: a play field of headless packets (`packet`): its nodes exist where the field is open,
/// and its bounds are the nodes' own (no barrier list). Seeded like [`world`], each seed a packet
/// held by its locale.
pub fn packets(field: PlayField, columns: u32, rows: u32, count: usize, seed: u64) -> crate::packet::World {
    packets_holding(field, columns, rows, count, seed, crate::packet::CAPACITY)
}

/// [`packets`], with nodes holding at most `capacity` packets.
pub fn packets_holding(
    field: PlayField,
    columns: u32,
    rows: u32,
    count: usize,
    seed: u64,
    capacity: usize,
) -> crate::packet::World {
    let shape = physics(field, columns, rows);
    let middle = Pos::new(columns as f32 * 0.5, rows as f32 * crate::ROW * 0.5);
    let wedge = |p: Pos| {
        let turn = (p.y - middle.y).atan2(p.x - middle.x) / std::f32::consts::TAU + 0.5;
        COLORS[((turn * COLORS.len() as f32) as usize).min(COLORS.len() - 1)]
    };
    let physics = Physics { barriers: Vec::new(), ..shape.clone() };
    let mut w = crate::packet::World::field(physics, |p| shape.open(p));
    w.capacity = capacity;
    for (k, (position, _)) in seeds(&shape, count, seed).into_iter().enumerate() {
        let heading = crate::heading(seed, k as u32, shape.speed);
        // Where nodes are: its nearest node, and that of its first intention, exist.
        let p = crate::packet::Packet::new(position, heading, wedge(position));
        let lives = |q: Pos| w.nodes[w.nearest(q)[0]].present;
        if lives(p.position) && lives(p.intention) {
            w.add(p);
        }
    }
    w
}
