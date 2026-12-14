//! v03.02: particles held by the nodes. A particle's data lives with the node it's nearest, its
//! host; there is no separate particle store and no IDs. Nodes and particles juggle continuous
//! positions:
//! - a **particle** runs its own step once its local nodes have caught up to its phase: it reads
//!   their fields, settles its heading, moves, and advances its phase;
//! - a **node** sees a particle coming because the particle sits in a neighbour and its position
//!   now lies nearest this node: each node pulls in exactly those, from itself and its six
//!   neighbours. It folds its colour from the particles whose locale holds it, and advances its
//!   phase when no neighbour is behind.
//!
//! Particles of different colours meet through the nodes' **mix** field: each node publishes how
//! many particles of each colour hold it in their locale. A particle reads its local nodes' mix:
//! where other colours gather it turns away from them (a collision), and where the colour after
//! its own (in [`PALETTE`]'s cycle) is present it may take that colour (propagation).
//!
//! The play field is which nodes exist. A node missing a neighbour in some direction is an outer
//! bound: its field (static, from the lattice alone) turns back particles heading out.
//!
//! Each node's particles sit together in one array, in node order (`start`, `count`); a pass
//! rebuilds it from what every node pulled. That's only how memory holds the nodes' sets.

use crate::Pos;
use crate::physics::ROW;

/// A particle: a position, the step it keeps taking, a colour and its phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Pos,
    pub heading: Pos,
    pub color: u32,
    pub phase: u32,
}

/// The colour of a node with no local particles.
pub const EMPTY: u32 = 0x161a22;

/// The particle colours, in their cycle: each is taken over by the next (the last by the first).
pub const PALETTE: [u32; 5] = [0xe8a23a, 0xa5c45a, 0x4fb3a9, 0x8f7ad8, 0xd9546a];

/// Bits per colour in a node's mix: each count stops at 63.
const MIX_BITS: u32 = 6;

/// The physics of meetings between colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Odds (out of 65536) that a particle surrounded by the next colour takes it, each step;
    /// scaled by that colour's share of the next colour and its own around it.
    pub convert: u32,
    /// Whether particles turn away from other colours.
    pub collide: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { convert: 1 << 14, collide: true }
    }
}

/// How many of colour `c` a mix counts.
pub fn mixed(mix: u32, c: usize) -> u32 {
    (mix >> (c as u32 * MIX_BITS)) & ((1 << MIX_BITS) - 1)
}

/// A mix with one more of colour `c` (stopping at 63).
pub fn mix_add(mix: u32, c: usize) -> u32 {
    if mixed(mix, c) < (1 << MIX_BITS) - 1 { mix + (1 << (c as u32 * MIX_BITS)) } else { mix }
}

/// Where a colour sits in the cycle; none for a colour outside it.
pub fn hue(color: u32) -> Option<usize> {
    PALETTE.iter().position(|&c| c == color)
}

/// A particle's draw for this step, from its position and phase.
fn draw(p: &Particle) -> u32 {
    let h = crate::render::hash;
    h(p.position.x.to_bits() ^ h(p.position.y.to_bits() ^ h(p.phase ^ 0x9e37_79b9)))
}

/// The nodes of a play field, with the particles they hold.
#[derive(Clone, Debug)]
pub struct World {
    pub columns: u32,
    pub rows: u32,
    /// Constant: which nodes exist, and each node's outer-bound field (the inward normal where
    /// it's missing neighbours; zero inside).
    pub present: Vec<bool>,
    pub bound: Vec<Pos>,
    /// Live: each node's phase and colour, and its particles: `particles[start..start + count]`.
    pub phase: Vec<u32>,
    pub colors: Vec<u32>,
    /// Live: each node's mix (how many of each colour's particles hold it in their locale).
    pub mix: Vec<u32>,
    pub rules: Rules,
    pub start: Vec<u32>,
    pub count: Vec<u32>,
    pub particles: Vec<Particle>,
    /// Particles placed from outside (a touch), joining their host on the next pass.
    arrivals: Vec<Particle>,
}

/// The six neighbour offsets of node (r, c), in a fixed order: left, right, then the two above
/// and the two below.
pub fn around(r: i64, c: i64) -> [(i64, i64); 6] {
    let lean = if r % 2 == 0 { -1 } else { 0 };
    [(r, c - 1), (r, c + 1), (r - 1, c + lean), (r - 1, c + lean + 1), (r + 1, c + lean), (r + 1, c + lean + 1)]
}

/// Where node (r, c) sits, on the lattice or off it.
pub fn spot(r: i64, c: i64) -> Pos {
    let shift = if r.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
    Pos::new(c as f32 + shift, r as f32 * ROW)
}

/// A colour pick: a node's random draw for the particle at `offset` within neighbour `source`'s
/// set (0 is the node itself), at its phase. The highest wins.
pub fn key(node: u32, phase: u32, source: u32, offset: u32) -> u32 {
    let h = crate::render::hash;
    h(h(node ^ h(phase)) ^ (source << 24 | offset)) | 1
}

/// The three nodes of a `columns` by `rows` lattice nearest `p`, nearest first (ties by index),
/// on or off the field. By arithmetic: a few nodes around it in each of the nearby rows (the
/// triangle holding it is among them, and its corners are its three nearest; toward the field's
/// edges, where no triangle holds it, the wider window still has them).
pub fn nearest3(columns: u32, rows: u32, p: Pos) -> [usize; 3] {
    let (columns, rows) = (columns as i64, rows as i64);
    let r = ((p.y / ROW).floor() as i64).clamp(0, rows - 1);
    let mut best = [(f32::MAX, usize::MAX); 3];
    // The rows around it, for points toward the field's edges, where no triangle holds them.
    for rr in (r - 1).max(0)..=(r + 2).min(rows - 1) {
        let shift = if rr % 2 == 1 { 0.5 } else { 0.0 };
        let c = ((p.x - shift).floor() as i64).clamp(0, columns - 1);
        for cc in (c - 1).max(0)..=(c + 2).min(columns - 1) {
            let i = (rr * columns + cc) as usize;
            let off = spot(rr, cc) - p;
            let d = off.dot(off);
            let mut at = 3;
            for s in (0..3).rev() {
                if d < best[s].0 || (d == best[s].0 && i < best[s].1) {
                    at = s;
                }
            }
            if at < 3 && !best.iter().any(|b| b.1 == i) {
                for s in (at + 1..3).rev() {
                    best[s] = best[s - 1];
                }
                best[at] = (d, i);
            }
        }
    }
    [best[0].1, best[1].1, best[2].1]
}

impl World {
    /// A field `columns` by `rows` whose nodes exist where `present` says, holding `seeds`
    /// (each with a heading); seeds whose host doesn't exist are left out.
    pub fn new(columns: u32, rows: u32, present: impl Fn(Pos) -> bool, seeds: &[Particle]) -> World {
        let n = (columns * rows) as usize;
        let present: Vec<bool> =
            (0..n).map(|i| present(spot((i / columns as usize) as i64, (i % columns as usize) as i64))).collect();
        let mut w = World {
            columns,
            rows,
            bound: vec![Pos::new(0.0, 0.0); n],
            present,
            phase: vec![0; n],
            colors: vec![EMPTY; n],
            mix: vec![0; n],
            rules: Rules::default(),
            start: vec![0; n],
            count: vec![0; n],
            particles: Vec::new(),
            arrivals: Vec::new(),
        };
        for i in 0..n {
            w.bound[i] = w.bound_of(i);
        }
        // Each seed to its host, in node order.
        let mut by_host: Vec<Vec<Particle>> = vec![Vec::new(); n];
        for p in seeds {
            let h = w.home(p.position);
            if w.present[h] {
                by_host[h].push(*p);
            }
        }
        for (i, list) in by_host.into_iter().enumerate() {
            w.start[i] = w.particles.len() as u32;
            w.count[i] = list.len() as u32;
            w.particles.extend(list);
        }
        w
    }

    pub fn nodes(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    pub fn position(&self, i: usize) -> Pos {
        let c = self.columns as usize;
        spot((i / c) as i64, (i % c) as i64)
    }

    /// The node at (r, c), if it's on the lattice.
    fn at(&self, r: i64, c: i64) -> Option<usize> {
        ((0..self.rows as i64).contains(&r) && (0..self.columns as i64).contains(&c))
            .then(|| r as usize * self.columns as usize + c as usize)
    }

    /// A node's existing neighbours, in [`around`]'s order.
    pub fn neighbors(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let c = self.columns as usize;
        around((i / c) as i64, (i % c) as i64).into_iter().filter_map(|(r, c)| self.at(r, c))
    }

    /// The outer-bound field: from the lattice alone. Each missing neighbour (off the lattice or
    /// not existing) adds the direction from it to this node; zero for a node with all six.
    fn bound_of(&self, i: usize) -> Pos {
        if !self.present[i] {
            return Pos::new(0.0, 0.0);
        }
        let c = self.columns as usize;
        let (r, col) = ((i / c) as i64, (i % c) as i64);
        let me = spot(r, col);
        let mut sum = Pos::new(0.0, 0.0);
        for (nr, nc) in around(r, col) {
            if !self.at(nr, nc).is_some_and(|k| self.present[k]) {
                sum = sum + (me - spot(nr, nc));
            }
        }
        let len = sum.length();
        if len > 1e-6 { sum * (1.0 / len) } else { sum }
    }

    /// A point's locale: the three nearest nodes, nearest first (ties by index), on or off the
    /// field. By arithmetic: the two nodes bracketing it in each of the nearby rows (the triangle
    /// holding it is among them, and its corners are its three nearest).
    pub fn locale(&self, p: Pos) -> [usize; 3] {
        nearest3(self.columns, self.rows, p)
    }

    /// The node nearest `p`: its host.
    pub fn home(&self, p: Pos) -> usize {
        self.locale(p)[0]
    }

    /// Check local phases, for a node: it exists and no existing neighbour is behind.
    fn node_ready(&self, i: usize) -> bool {
        self.present[i] && self.neighbors(i).all(|k| !self.present[k] || self.phase[k] >= self.phase[i])
    }

    /// Check local phases, for a particle: every existing local node has caught up to it.
    fn particle_ready(&self, p: &Particle) -> bool {
        self.locale(p.position).iter().all(|&k| !self.present[k] || self.phase[k] >= p.phase)
    }

    /// The particle step: read the local nodes' fields, settle the heading and colour, move. A
    /// particle heading toward other colours turns back off them; one heading out past an outer
    /// bound turns back off it; it never moves to where no node is.
    fn step(&self, mut p: Particle) -> Particle {
        let local = self.locale(p.position);
        if let Some(c) = hue(p.color) {
            let next = (c + 1) % PALETTE.len();
            let (mut toward, mut own, mut takers) = (Pos::new(0.0, 0.0), 0, 0);
            for &k in local.iter().filter(|&&k| self.present[k]) {
                let m = self.mix[k];
                let all: u32 = (0..PALETTE.len()).map(|h| mixed(m, h)).sum();
                toward = toward + (self.position(k) - p.position) * (all - mixed(m, c)) as f32;
                own += mixed(m, c);
                takers += mixed(m, next);
            }
            let g = toward.dot(toward);
            if self.rules.collide && g > 0.0 && p.heading.dot(toward) > 0.0 {
                p.heading = p.heading - toward * (2.0 * p.heading.dot(toward) / g);
            }
            if takers > 0 && (draw(&p) & 0xffff) < self.rules.convert * takers / (takers + own) {
                p.color = PALETTE[next];
            }
        }
        for k in local {
            let n = self.bound[k];
            if self.present[k] && p.heading.dot(n) < 0.0 {
                p.heading = p.heading.reflect(n);
            }
        }
        let next = p.position + p.heading;
        if self.present[self.home(next)] {
            p.position = next;
        }
        p.phase += 1;
        p
    }

    /// Places a particle from outside; it joins its host on the next pass, if that node exists,
    /// at the phase its host reaches then.
    pub fn arrive(&mut self, mut p: Particle) {
        let h = self.home(p.position);
        if self.present[h] {
            p.phase = self.phase[h] + 1;
            self.arrivals.push(p);
        }
    }

    pub fn total(&self) -> usize {
        self.particles.len() + self.arrivals.len()
    }

    /// One pass: every ready particle steps, then every node pulls in the particles now nearest
    /// it (from itself, its neighbours, then any arrivals), and every ready node folds its colour
    /// and advances its phase.
    pub fn pass(&mut self) {
        let n = self.nodes();
        let ready: Vec<bool> = (0..n).map(|i| self.node_ready(i)).collect();
        // Particles.
        let stepped: Vec<Particle> =
            self.particles.iter().map(|p| if self.particle_ready(p) { self.step(*p) } else { *p }).collect();
        self.particles = stepped;
        // Nodes: pull, fold.
        let mut arrivals = std::mem::take(&mut self.arrivals);
        arrivals.sort_by_key(|p| self.home(p.position));
        self.arrivals = arrivals;
        let mut next = Vec::with_capacity(self.total());
        let (mut start, mut count) = (vec![0u32; n], vec![0u32; n]);
        for i in 0..n {
            start[i] = next.len() as u32;
            if !self.present[i] {
                continue;
            }
            let mut best = 0u32;
            let mut winner = EMPTY;
            let mut mix = 0u32;
            // Each source keeps its fixed slot number (0 = itself, then `around`'s order), so a
            // node at the lattice's edge numbers its draws as an inner node does.
            let c = self.columns as usize;
            let slots = around((i / c) as i64, (i % c) as i64).map(|(r, c)| self.at(r, c));
            let sources = std::iter::once(Some(i)).chain(slots).enumerate();
            for (s, k) in sources.filter_map(|(s, k)| k.map(|k| (s, k))) {
                let range = self.start[k] as usize..(self.start[k] + self.count[k]) as usize;
                for (o, p) in self.particles[range].iter().enumerate() {
                    let local = self.locale(p.position);
                    if local[0] == i {
                        next.push(*p);
                    }
                    if ready[i] && local.contains(&i) {
                        if let Some(h) = hue(p.color) {
                            mix = mix_add(mix, h);
                        }
                        let draw = key(i as u32, self.phase[i], s as u32, o as u32);
                        if draw > best {
                            best = draw;
                            winner = p.color;
                        }
                    }
                }
            }
            let a = self.arrivals.partition_point(|p| self.home(p.position) < i);
            let b = self.arrivals.partition_point(|p| self.home(p.position) <= i);
            next.extend_from_slice(&self.arrivals[a..b]);
            count[i] = next.len() as u32 - start[i];
            if ready[i] {
                self.colors[i] = winner;
                self.mix[i] = mix;
                self.phase[i] += 1;
            }
        }
        self.arrivals.clear();
        self.particles = next;
        self.start = start;
        self.count = count;
    }
}
