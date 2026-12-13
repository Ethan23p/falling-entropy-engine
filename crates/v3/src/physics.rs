//! Physics: a set of deterministic, universal rules. How nodes are arranged is one of them; so
//! are the barriers, how far a node reads, and how a particle deflects.

use crate::Pos;

#[derive(Clone, Debug)]
pub struct Physics {
    pub arrangement: Arrangement,
    /// How many nodes make a particle's locale: the nodes closest to its intent.
    pub locale: usize,
    /// How far a particle travels each phase, in node spacings.
    pub speed: f32,
    /// Every barrier, as simple shapes: the one home for barriers, boundaries and outer bounds.
    pub barriers: Vec<Barrier>,
    /// How far a node reads for barriers, in node spacings: about one, so a particle's three
    /// local nodes always cover what lies ahead of it.
    pub read: f32,
}

/// How nodes are arranged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrangement {
    /// A rectangle of `columns` by `rows` nodes one unit apart, every other row offset by half a
    /// unit, like a hexagonal lattice (e.g. 1920 by 1080).
    OffsetRows { columns: u32, rows: u32 },
}

/// Row height of offset rows: each node sits one unit from its six adjacent nodes.
pub const ROW: f32 = 0.866_025_4;

impl Arrangement {
    /// Columns and rows.
    pub fn size(self) -> (usize, usize) {
        match self {
            Arrangement::OffsetRows { columns, rows } => (columns as usize, rows as usize),
        }
    }

    /// The nodes adjacent to node `i` (indices in the arrangement's own order).
    pub fn adjacent(self, i: usize) -> Vec<usize> {
        let (columns, rows) = self.size();
        let (r, c) = ((i / columns) as i64, (i % columns) as i64);
        // Offset rows: odd rows sit half a unit right, so a row's diagonal neighbours lean left
        // from an even row and right from an odd one.
        let lean = if r % 2 == 0 { -1 } else { 0 };
        [(r, c - 1), (r, c + 1), (r - 1, c + lean), (r - 1, c + lean + 1), (r + 1, c + lean), (r + 1, c + lean + 1)]
            .into_iter()
            .filter(|&(r, c)| (0..rows as i64).contains(&r) && (0..columns as i64).contains(&c))
            .map(|(r, c)| r as usize * columns + c as usize)
            .collect()
    }

    /// The nodes near `p`, a window that always holds the few nearest (indices in the
    /// arrangement's own order).
    pub fn near(self, p: Pos) -> Vec<usize> {
        let (columns, rows) = self.size();
        let r0 = ((p.y / ROW).round() as i64).clamp(0, rows as i64 - 1);
        let c0 = (p.x.round() as i64).clamp(0, columns as i64 - 1);
        let mut out = Vec::with_capacity(25);
        for r in (r0 - 2).max(0)..=(r0 + 2).min(rows as i64 - 1) {
            for c in (c0 - 2).max(0)..=(c0 + 2).min(columns as i64 - 1) {
                out.push(r as usize * columns + c as usize);
            }
        }
        out
    }

    /// Node `i`'s position, as [`Arrangement::positions`] places it.
    pub fn position(self, i: usize) -> Pos {
        let (columns, _) = self.size();
        let (r, c) = (i / columns, i % columns);
        let shift = if r % 2 == 1 { 0.5 } else { 0.0 };
        Pos::new(c as f32 + shift, r as f32 * ROW)
    }

    /// The `want` nodes nearest `p`, nearest first (ties by index): a locale, straight from the
    /// arrangement.
    pub fn nearest(self, p: Pos, want: usize) -> Vec<usize> {
        let mut best: Vec<(f32, usize)> = Vec::with_capacity(want + 1);
        for i in self.near(p) {
            let d = self.position(i).distance(p);
            let at = best.partition_point(|&(bd, bi)| bd < d || (bd == d && bi < i));
            if at < want {
                best.insert(at, (d, i));
                best.truncate(want);
            }
        }
        best.into_iter().map(|(_, i)| i).collect()
    }

    /// Each node's position, row by row.
    pub fn positions(self) -> Vec<Pos> {
        match self {
            Arrangement::OffsetRows { columns, rows } => (0..rows)
                .flat_map(|r| {
                    let shift = if r % 2 == 1 { 0.5 } else { 0.0 };
                    (0..columns).map(move |c| Pos::new(c as f32 + shift, r as f32 * ROW))
                })
                .collect(),
        }
    }
}

/// A barrier: a simple shape nodes evaluate when they read what lies ahead of a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Barrier {
    /// Open inside the polygon, solid outside it: an outer boundary.
    Enclosure(Polygon),
    /// Solid inside the polygon, open outside it: an inner boundary.
    Solid(Polygon),
}

/// A convex polygon, its corners in order, and how much of a particle's travel survives
/// deflecting off it: 1 is elastic.
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    pub corners: Vec<Pos>,
    pub restitution: f32,
}

/// One side of a barrier: a segment, and the normal facing open space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub a: Pos,
    pub b: Pos,
    pub normal: Pos,
    pub restitution: f32,
}

impl Polygon {
    /// A regular polygon of `sides` around `center`, its corners `radius` away, the first at
    /// `angle` (radians).
    pub fn regular(center: Pos, radius: f32, sides: usize, angle: f32, restitution: f32) -> Polygon {
        let corners = (0..sides)
            .map(|k| {
                let t = angle + k as f32 * std::f32::consts::TAU / sides as f32;
                Pos::new(center.x + radius * t.cos(), center.y + radius * t.sin())
            })
            .collect();
        Polygon { corners, restitution }
    }
}

impl Barrier {
    /// Outer bounds: an enclosing rectangle.
    pub fn bounds(min: Pos, max: Pos, restitution: f32) -> Barrier {
        let corners = vec![min, Pos::new(max.x, min.y), max, Pos::new(min.x, max.y)];
        Barrier::Enclosure(Polygon { corners, restitution })
    }

    pub fn polygon(&self) -> &Polygon {
        match self {
            Barrier::Enclosure(p) | Barrier::Solid(p) => p,
        }
    }

    /// Its sides, each with its normal facing open space.
    pub fn edges(&self) -> Vec<Edge> {
        let p = self.polygon();
        let n = p.corners.len();
        let center = p.corners.iter().fold(Pos::new(0.0, 0.0), |t, c| t + *c) * (1.0 / n as f32);
        let inward = matches!(self, Barrier::Enclosure(_));
        (0..n)
            .map(|k| {
                let (a, b) = (p.corners[k], p.corners[(k + 1) % n]);
                let d = b - a;
                let mut normal = Pos::new(-d.y, d.x) * (1.0 / d.length().max(1e-9));
                let toward_center = (center - (a + b) * 0.5).dot(normal) > 0.0;
                if toward_center != inward {
                    normal = normal * -1.0;
                }
                Edge { a, b, normal, restitution: p.restitution }
            })
            .collect()
    }

    /// Is `p` on the open side of this barrier?
    pub fn open(&self, p: Pos) -> bool {
        let edges = self.edges();
        match self {
            Barrier::Enclosure(_) => edges.iter().all(|e| (p - e.a).dot(e.normal) >= 0.0),
            Barrier::Solid(_) => edges.iter().any(|e| (p - e.a).dot(e.normal) >= 0.0),
        }
    }

    /// Its sides as whole lines a particle deflects off.
    pub fn surfaces(&self) -> Vec<Contact> {
        self.edges().into_iter().map(|e| Contact { point: e.a, normal: e.normal, restitution: e.restitution }).collect()
    }
}

/// A barrier as a node reports it to a particle: where the particle's path touches it (or comes
/// nearest), the barrier's direction there as a line facing the open side, and how much travel
/// survives deflecting off it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub point: Pos,
    /// Unit normal, pointing away from the barrier into open space.
    pub normal: Pos,
    pub restitution: f32,
}

impl Contact {
    /// How far `p` is on the open side of this barrier's line (negative: past it).
    pub fn side(&self, p: Pos) -> f32 {
        (p - self.point).dot(self.normal)
    }
}

impl Physics {
    /// Node: what lies ahead of a particle's path from `from` to `to`, as a node at `node` sees
    /// it: each side of a barrier the path crosses, where it crosses, if the node reads that far.
    pub fn ahead(&self, node: Pos, from: Pos, to: Pos) -> Vec<Contact> {
        self.ahead_of(&self.edges(), node, from, to)
    }

    /// Every barrier's sides.
    pub fn edges(&self) -> Vec<Edge> {
        self.barriers.iter().flat_map(|b| b.edges()).collect()
    }

    /// [`Physics::ahead`] against sides already listed.
    pub fn ahead_of(&self, edges: &[Edge], node: Pos, from: Pos, to: Pos) -> Vec<Contact> {
        let mut found = Vec::new();
        {
            for &e in edges {
                let (s0, s1) = ((from - e.a).dot(e.normal), (to - e.a).dot(e.normal));
                if s0 < -1e-5 || s1 >= 0.0 {
                    continue;
                }
                let s0 = s0.max(0.0);
                let point = from + (to - from) * (s0 / (s0 - s1));
                let along = e.b - e.a;
                let u = (point - e.a).dot(along) / along.dot(along);
                if (-1e-4..=1.0 + 1e-4).contains(&u) && node.distance(point) <= self.read {
                    found.push(Contact { point, normal: e.normal, restitution: e.restitution });
                }
            }
        }
        found
    }

    /// Is `p` open space: on the open side of every barrier?
    pub fn open(&self, p: Pos) -> bool {
        self.barriers.iter().all(|b| b.open(p))
    }

    /// Particle: travel `by` from `from` against every reported barrier, like a Roomba. At the
    /// earliest contact the move ends: the particle stops there and its heading reflects off the
    /// barrier (scaled by its restitution), until its next phase. So it meets at most one barrier
    /// per phase, and a corner takes two. Returns the path (start, then the contact or the end)
    /// and the heading after.
    pub fn walk(&self, from: Pos, by: Pos, heading: Pos, contacts: &[Contact]) -> (Vec<Pos>, Pos) {
        let hit = contacts
            .iter()
            .filter_map(|c| {
                let (s0, s1) = (c.side(from), c.side(from + by));
                (s0 >= -1e-5 && s1 < 0.0).then(|| ((s0 / (s0 - s1)).max(0.0), c))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match hit {
            None => (vec![from, from + by], heading),
            // Stop a hair short of the contact, on the open side.
            Some((t, c)) => {
                let t = (t - 1e-4 / by.length().max(1e-6)).max(0.0);
                (vec![from, from + by * t], heading.reflect(c.normal) * c.restitution)
            }
        }
    }

    /// A particle's new intention, from where it is: keep its heading.
    pub fn intend(&self, position: Pos, heading: Pos) -> Pos {
        position + heading
    }
}

impl Default for Physics {
    fn default() -> Self {
        Physics {
            arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 },
            locale: 3,
            speed: 0.25,
            barriers: Vec::new(),
            read: 1.0,
        }
    }
}
