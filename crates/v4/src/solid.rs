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

    /// A straight stroke from one point to another with round ends, this wide. From a point to itself it is a dot.
    pub fn stroke(from: Pos, to: Pos, wide: f32) -> Solid {
        let along = if from.distance(to) > 1e-4 { (to - from).unit() } else { Pos::new(1.0, 0.0) };
        let aside = Pos::new(-along.y, along.x);
        let round = |k: usize| {
            let (sin, cos) = ((k % 7) as f32 * std::f32::consts::FRAC_PI_6).sin_cos();
            // Around one end from side to side, then around the other.
            let (end, turned) = if k < 7 { (to, 1.0) } else { (from, -1.0) };
            end + (along * sin + aside * cos) * (turned * wide * 0.5)
        };
        let mut corners: Vec<Pos> = (0..14).map(round).collect();
        // A dot's two halves share their ends.
        corners.dedup_by(|a, b| a.distance(*b) < 1e-5);
        if corners[0].distance(corners[corners.len() - 1]) < 1e-5 {
            corners.pop();
        }
        Solid::with_corners(&corners)
    }

    /// A stroke through all of these points, bending at each: one solid for each straight part.
    pub fn strokes(through: &[Pos], wide: f32) -> Vec<Solid> {
        through.windows(2).map(|p| Solid::stroke(p[0], p[1], wide)).collect()
    }

    /// Its corners, if it has an end every way.
    pub fn corners(&self) -> Vec<Pos> {
        let far = Pos::new(1e4, 1e4);
        self.sides(far * -1.0, far).into_iter().flat_map(|(a, b)| [a, b]).collect()
    }

    /// Whether all of `other` is in it.
    pub fn covers(&self, other: &Solid) -> bool {
        self.edges.len() > 1 && other.corners().iter().all(|p| self.depth(*p) >= -ON_IT)
    }

    /// What is left of it with the convex shape `cut` taken out: up to one solid for each edge of the cut. They
    /// reach into each other a little, so that no way leads in between them.
    pub fn without(&self, cut: &Solid) -> Vec<Solid> {
        const OVERLAP: f32 = 1e-3;
        let beyond = |f: &Field, by: f32| Solid::past(f.origin - f.rises * by, f.rises).edges[0];
        let outside = cut.edges.iter().any(|f| self.corners().iter().all(|p| f.at(*p) <= 1.0));
        if outside {
            return vec![self.clone()];
        }
        let piece = |k: usize| {
            let mut edges = self.edges.clone();
            edges.extend(cut.edges[..k].iter().map(|f| beyond(f, OVERLAP)));
            let f = &cut.edges[k];
            edges.push(Solid::past(f.origin, f.rises * -1.0).edges[0]);
            Solid { edges }.trimmed()
        };
        (0..cut.edges.len()).filter_map(piece).collect()
    }

    /// The same solid with only the edges that border it, or nothing if there is next to nothing of it.
    fn trimmed(self) -> Option<Solid> {
        let far = Pos::new(1e4, 1e4);
        let borders = |f: &Field| {
            let others = self.edges.iter().filter(|o| *o != f).copied();
            let alone = Solid { edges: std::iter::once(*f).chain(others).collect() };
            alone.side(0, far * -1.0, far).is_some_and(|(a, b)| a.distance(b) > 1e-4)
        };
        let edges: Vec<Field> = self.edges.iter().filter(|f| borders(f)).copied().collect();
        let solid = Solid { edges };
        let corners = solid.corners();
        let middle = corners.iter().fold(Pos::default(), |a, b| a + *b) * (1.0 / corners.len().max(1) as f32);
        // A sliver no thicker than what the pieces overlap by is not a piece.
        (solid.edges.len() > 2 && solid.depth(middle) > 2e-3).then_some(solid)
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
        if self.edges.iter().all(|f| f.at(leg.position) - 1.0 > ON_IT) {
            // A hair into it, by rounding or a glancing slide: it is on the side nearest, and gets no farther in.
            let nearest = self.edges.iter().min_by(|a, b| a.at(leg.position).total_cmp(&b.at(leg.position)))?;
            let deeper = nearest.at(leg.intention) > nearest.at(leg.position);
            let (point, toward) = (leg.position, nearest.rises);
            return deeper.then_some(Constraint { obstruction: Obstruction::Boundary, point, toward, along: 0.0 });
        }
        let (along, toward) = enters.filter(|(along, _)| *along < leaves)?;
        Some(Constraint { obstruction: Obstruction::Boundary, point: leg.position + path * along, toward, along })
    }

    /// Its sides, for whoever looks from outside: the part of each edge that borders it, between `least` and
    /// `most`.
    pub fn sides(&self, least: Pos, most: Pos) -> Vec<(Pos, Pos)> {
        (0..self.edges.len()).filter_map(|k| self.side(k, least, most)).collect()
    }

    /// The part of its edge number `k` that borders it.
    fn side(&self, k: usize, least: Pos, most: Pos) -> Option<(Pos, Pos)> {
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
        for (n, other) in self.edges.iter().enumerate() {
            if n == k {
                continue;
            }
            keep(other.at(f.origin) - 1.0, other.rises.dot(way));
        }
        keep(f.origin.x - least.x, way.x);
        keep(most.x - f.origin.x, -way.x);
        keep(f.origin.y - least.y, way.y);
        keep(most.y - f.origin.y, -way.y);
        (from < to).then(|| (f.origin + way * from, f.origin + way * to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points all over a square around the origin.
    fn all_over(half: f32) -> impl Iterator<Item = Pos> {
        let at = move |k: i32, by: f32| ((k as f32 * by).fract() * 2.0 - 1.0) * half;
        (1..4000).map(move |k| Pos::new(at(k, 0.618_034), at(k, 0.754_877_7)))
    }

    #[test]
    fn cutting_a_shape_out_leaves_the_rest_and_nothing_else() {
        let cell = Solid::with_corners(&std::array::from_fn::<_, 6, _>(|k| {
            let (sin, cos) = ((k as f32 + 0.5) * std::f32::consts::FRAC_PI_3).sin_cos();
            Pos::new(cos, sin) * 0.577_35
        }));
        for k in 0..60 {
            let (sin, cos) = (k as f32 * 0.7).sin_cos();
            let middle = Pos::new(sin, cos) * (k as f32 * 0.025);
            let way = Pos::new(cos, -sin) * (k % 4) as f32 * 0.4;
            let whole = Solid::stroke(middle - way, middle + way, 0.8);
            let left = whole.without(&cell);
            for p in all_over(3.0) {
                let (was, cut) = (whole.depth(p), cell.depth(p));
                let deepest = left.iter().map(|s| s.depth(p)).fold(f32::MIN, f32::max);
                if was > 5e-3 && cut < -5e-3 {
                    assert!(deepest > 0.0, "{k}: a hole at {p:?}");
                } else if was < -2e-3 || cut > 2e-3 {
                    assert!(deepest < 0.0, "{k}: left over at {p:?}");
                }
            }
        }
    }

    #[test]
    fn a_stroke_is_as_wide_as_it_says_all_around() {
        for to in [Pos::new(1.0, 0.7), Pos::default()] {
            let s = Solid::stroke(Pos::default(), to, 1.0);
            for p in all_over(2.5) {
                let t = (p.dot(to) / to.dot(to).max(1e-9)).clamp(0.0, 1.0);
                let far = p.distance(to * t);
                assert!(if s.depth(p) > 0.0 { far < 0.501 } else { far > 0.48 }, "{p:?} is {far} from the middle");
            }
        }
    }
}
