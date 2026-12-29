//! Solids: what no packet gets into, with straight edges at any angle. Each edge is a linear gradient, a
//! boundary field like those at the play field's edge, and reaches 1 where the solid starts. A place is in
//! the solid where all of them are over 1. One edge alone is a straight surface with everything past it.

use crate::cell::{Constraint, Obstruction};
use crate::{Field, Packet, Pos};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub edges: Vec<Field>,
}

/// This far into an edge still counts as on it: what rounding can come to.
const ON_IT: f32 = 1e-4;

impl Solid {
    /// Everything past a straight surface through `point`, with `into` the way into it.
    pub fn past(point: Pos, into: Pos) -> Solid {
        Solid { edges: vec![Field { value: 1.0, origin: point, ..Field::boundary(into.unit()) }] }
    }

    /// The convex shape with these corners, in order around it.
    pub fn with_corners(corners: &[Pos]) -> Solid {
        let middle = corners.iter().fold(Pos::default(), |a, b| a + *b) * (1.0 / corners.len() as f32);
        let edge = |k: usize| {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            let across = Pos::new(a.y - b.y, b.x - a.x);
            let into = if across.dot(middle - a) < 0.0 { across * -1.0 } else { across };
            Solid::past(a, into).edges[0]
        };
        Solid { edges: (0..corners.len()).map(edge).collect() }
    }

    /// A straight slab from one point to another, this thick.
    pub fn slab(from: Pos, to: Pos, thick: f32) -> Solid {
        let along = (to - from).unit();
        let aside = Pos::new(-along.y, along.x) * (thick * 0.5);
        Solid::with_corners(&[from + aside, to + aside, to - aside, from - aside])
    }

    pub(crate) fn shifted(&self, by: Pos) -> Solid {
        Solid { edges: self.edges.iter().map(|f| f.shifted(by)).collect() }
    }

    /// How deep in it `p` is: below 0 outside. Outside it is never farther than this says.
    pub fn depth(&self, p: Pos) -> f32 {
        self.edges.iter().map(|f| f.at(p) - 1.0).fold(f32::INFINITY, f32::min)
    }

    /// Where `leg` runs into it: past the last of the edges it still has to pass, if it hasn't left through
    /// another by then.
    pub(crate) fn stops(&self, leg: &Packet) -> Option<Constraint> {
        let path = leg.intention - leg.position;
        let (mut enters, mut leaves) = (None::<(f32, Pos)>, 1.0f32);
        for f in &self.edges {
            let (from, to) = (f.at(leg.position) - 1.0, f.at(leg.intention) - 1.0);
            if from > ON_IT {
                if to < 0.0 {
                    leaves = leaves.min(from / (from - to));
                }
            } else if to <= 0.0 || to <= from {
                return None;
            } else {
                let along = (-from / (to - from)).max(0.0);
                if enters.is_none_or(|(least, _)| along > least) {
                    enters = Some((along, f.rises));
                }
            }
        }
        let (along, toward) = enters.filter(|(along, _)| *along < leaves)?;
        Some(Constraint { obstruction: Obstruction::Boundary, point: leg.position + path * along, toward, along })
    }

    /// Its sides, for whoever looks from outside: the part of each edge that borders it, between `least` and
    /// `most`.
    pub fn sides(&self, least: Pos, most: Pos) -> Vec<(Pos, Pos)> {
        let side = |k: usize| {
            let f = self.edges[k];
            let way = Pos::new(-f.rises.y, f.rises.x);
            let (mut from, mut to) = (f32::NEG_INFINITY, f32::INFINITY);
            // What is left of the line where each of these is above 0.
            let mut keep = |at: f32, grows: f32| {
                if grows.abs() < 1e-6 {
                    if at < -ON_IT {
                        to = f32::NEG_INFINITY;
                    }
                } else if grows > 0.0 {
                    from = from.max(-at / grows);
                } else {
                    to = to.min(-at / grows);
                }
            };
            for (_, other) in self.edges.iter().enumerate().filter(|(n, _)| *n != k) {
                keep(other.at(f.origin) - 1.0, other.rises.dot(way));
            }
            keep(f.origin.x - least.x, way.x);
            keep(most.x - f.origin.x, -way.x);
            keep(f.origin.y - least.y, way.y);
            keep(most.y - f.origin.y, -way.y);
            (from < to).then(|| (f.origin + way * from, f.origin + way * to))
        };
        (0..self.edges.len()).filter_map(side).collect()
    }
}
