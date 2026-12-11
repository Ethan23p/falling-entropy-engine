//! Physics: a set of deterministic, universal rules. How nodes are arranged is one of them.

use crate::Pos;

#[derive(Clone, Debug)]
pub struct Physics {
    pub arrangement: Arrangement,
    /// How many nodes make a particle's locale: the nodes closest to its intent.
    pub locale: usize,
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

impl Physics {
    /// How a node resolves one intention into feedback. Physics is deferred: for now the node
    /// proposes the intended position unchanged.
    pub fn resolve(&self, target: Pos) -> Pos {
        target
    }

    /// A particle's new intention, from where it is: keep its heading.
    pub fn intend(&self, position: Pos, heading: Pos) -> Pos {
        Pos::new(position.x + heading.x, position.y + heading.y)
    }
}

impl Default for Physics {
    fn default() -> Self {
        Physics { arrangement: Arrangement::OffsetRows { columns: 2, rows: 2 }, locale: 3 }
    }
}
