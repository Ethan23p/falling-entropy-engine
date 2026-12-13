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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Barrier {
    /// Outer bounds: open inside the rectangle, solid outside.
    Bounds(Bounds),
}

impl Barrier {
    /// Its surfaces near a point, each as a line facing open space.
    pub fn surfaces(&self) -> Vec<Contact> {
        match self {
            Barrier::Bounds(b) => b.walls().to_vec(),
        }
    }
}

/// A rectangular barrier enclosing the sim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Pos,
    pub max: Pos,
    /// How much of a particle's travel survives a deflection off the bounds: 1 is elastic.
    pub restitution: f32,
}

impl Bounds {
    /// Its four walls, each as a line through a point, facing inward.
    pub fn walls(&self) -> [Contact; 4] {
        let r = self.restitution;
        [
            Contact { point: self.min, normal: Pos::new(1.0, 0.0), restitution: r },
            Contact { point: self.min, normal: Pos::new(0.0, 1.0), restitution: r },
            Contact { point: self.max, normal: Pos::new(-1.0, 0.0), restitution: r },
            Contact { point: self.max, normal: Pos::new(0.0, -1.0), restitution: r },
        ]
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
    /// it. Each barrier the node reads that the path could reach is reported with the point the
    /// path crosses it, or else the point on it nearest the path's end.
    pub fn ahead(&self, node: Pos, from: Pos, to: Pos) -> Vec<Contact> {
        let reach = (to - from).length().max(1e-6);
        self.barriers
            .iter()
            .flat_map(|b| b.surfaces())
            .filter(|w| w.side(node) <= self.read && w.side(to) <= reach)
            .map(|w| {
                let (s0, s1) = (w.side(from), w.side(to));
                let point =
                    if s0 >= 0.0 && s1 < 0.0 { from + (to - from) * (s0 / (s0 - s1)) } else { to - w.normal * s1 };
                Contact { point, ..w }
            })
            .collect()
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
            Some((t, c)) => (vec![from, from + by * t], heading.reflect(c.normal) * c.restitution),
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
