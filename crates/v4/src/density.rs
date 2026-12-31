//! One density: how saturated a place is by all the fields that meet there. The cells' density fields, slate,
//! solids and the play field's boundary each add their share, and a packet runs into the place where that comes
//! to 1, whatever it is made of. There is no other check for what is in the way of a packet.

use crate::cell::{Constraint, Obstruction};
use crate::cone::Mask;
use crate::{Constants, Field, Packet, Pos, Solid};

/// What one thing adds to how saturated a place is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Share<'a> {
    /// The density field of the cell this way: a third of the local density, over what is too dense.
    Cell(Pos, Field),
    /// A static packet of slate: 1 where it is, falling to 0 a blur away.
    Slate(Field),
    /// A solid, or a place without a cell, the way there: 1 at its surface, falling to 0 a blur outside it.
    Solid(&'a Solid, Pos, f32),
}

/// A share along a leg: from where to where it is above 0, as parts of the leg.
struct Along<'a, 'b> {
    share: &'a Share<'b>,
    from: f32,
    to: f32,
}

impl Share<'_> {
    /// A cell's density field, as its share of the local density over what is too dense.
    pub(crate) fn of_cell(way: Pos, density: Field, constants: &Constants) -> Share<'static> {
        let part = 1.0 / (3.0 * constants.dense);
        Share::Cell(way, Field { value: density.value * part, slope: density.slope * part, ..density })
    }

    fn of_slate(p: Pos, blur: f32) -> Share<'static> {
        Share::Slate(Field { value: 1.0, slope: 1.0 / blur, origin: p, ..Field::local_density([]) })
    }

    /// The edge of a solid that `p` is least far past: what says how deep in it `p` is.
    fn nearest(solid: &Solid, p: Pos, path: Pos) -> Option<(f32, Pos)> {
        let each = solid.edges.iter().map(|f| (f.at(p) - 1.0, f.rises));
        // Of two just as near, the one that says so a little farther on.
        each.min_by(|a, b| (a.0 + a.1.dot(path) * 1e-4).total_cmp(&(b.0 + b.1.dot(path) * 1e-4)))
    }

    /// What it adds at `p`.
    pub(crate) fn at(&self, p: Pos) -> f32 {
        match self {
            Share::Cell(_, f) | Share::Slate(f) => f.at(p),
            Share::Solid(s, by, blur) => 1.0 + s.depth(p - *by) / blur,
        }
    }

    /// Which way a field grows the most at `p`, and how fast.
    pub(crate) fn steepest(&self, p: Pos) -> Pos {
        match self {
            Share::Cell(_, f) | Share::Slate(f) => (f.origin - p).unit() * f.slope,
            Share::Solid(..) => Pos::default(),
        }
    }

    /// Whether it adds nothing at `p`, nor anywhere within `reach`.
    pub(crate) fn out_of_reach(&self, p: Pos, reach: f32) -> bool {
        self.at(p) + self.slope() * reach <= 0.0
    }

    /// Whether it adds something at `p` and everywhere within `reach`.
    pub(crate) fn all_around(&self, p: Pos, reach: f32) -> bool {
        self.at(p) > self.slope() * reach
    }

    fn slope(&self) -> f32 {
        match self {
            Share::Cell(_, f) | Share::Slate(f) => f.slope,
            Share::Solid(_, _, blur) => 1.0 / blur,
        }
    }

    /// How fast that grows along `path`, and the way it does the most: toward its origin.
    fn grows(&self, p: Pos, path: Pos) -> (f32, Pos) {
        match self {
            Share::Cell(_, f) | Share::Slate(f) => {
                // Right on a field's origin no way leads toward it: what is left there is rounding.
                let there = f.origin - p;
                let toward = if there.length() > 1e-4 { there.unit() } else { Pos::default() };
                (f.slope * toward.dot(path), toward)
            }
            Share::Solid(s, by, blur) => {
                let toward = Self::nearest(s, p - *by, path).map_or(Pos::default(), |(_, rises)| rises);
                (toward.dot(path) / blur, toward)
            }
        }
    }

    /// Where `leg` is in reach of it.
    fn along(&self, leg: &Packet) -> Option<Along<'_, '_>> {
        let path = leg.intention - leg.position;
        let (from, to) = match self {
            Share::Cell(_, f) | Share::Slate(f) => {
                let (far, there) = (path.dot(path), f.origin - leg.position);
                let middle = there.dot(path) / far;
                let reach = if f.slope > 0.0 { f.value / f.slope } else { 0.0 };
                let half = ((reach * reach - there.dot(there)) / far + middle * middle).max(0.0).sqrt();
                (middle - half, middle + half)
            }
            Share::Solid(s, by, blur) => {
                let (mut from, mut to) = (0.0f32, 1.0f32);
                for f in &s.edges {
                    let (is, will) = (f.at(leg.position - *by) - 1.0 + blur, f.at(leg.intention - *by) - 1.0 + blur);
                    if is <= 0.0 && will <= 0.0 {
                        return None;
                    } else if is <= 0.0 {
                        from = from.max(is / (is - will));
                    } else if will <= 0.0 {
                        to = to.min(is / (is - will));
                    }
                }
                (from, to)
            }
        };
        (to > from && to > 0.0 && from < 1.0).then_some(Along { share: self, from, to })
    }
}

/// Everything these masks say adds to the density.
pub(crate) fn shares<'a>(masks: &[&'a Mask], constants: &Constants) -> Vec<Share<'a>> {
    let cells = masks.iter().map(|m| Share::of_cell(m.by, m.density, constants));
    cells.chain(masks.iter().flat_map(|m| still(&m.solids, &m.slate, m.by, constants))).collect()
}

/// What holds still, as the cell `by` away has it.
pub(crate) fn still<'a>(
    solids: &'a [Solid],
    slate: &'a [Pos],
    by: Pos,
    constants: &Constants,
) -> impl Iterator<Item = Share<'a>> + use<'a> {
    let blur = constants.blur.max(1e-3);
    let slate = slate.iter().map(move |p| Share::of_slate(*p + by, blur));
    slate.chain(solids.iter().map(move |s| Share::Solid(s, by, blur)))
}

/// How saturated `p` is: all the shares added up. The solids are pieces of one shape, so where several reach a
/// place it is as saturated as by the nearest.
pub(crate) fn saturation(shares: &[Share], p: Pos) -> f32 {
    let mut solid = 0.0f32;
    let mut all = 0.0;
    for s in shares {
        match s {
            Share::Solid(..) => solid = solid.max(s.at(p)),
            _ => all += s.at(p).max(0.0),
        }
    }
    all + solid
}

/// Where `leg` would first enter, or go deeper into, somewhere saturated. Each share that is part of it there
/// refuses the way toward its own origin; all the slate does so as one. A way that heads in by less than `graze`
/// of its length doesn't count as doing so.
///
/// Along a straight way a share rises and falls as a hill does, never curving upward, and so do several together
/// wherever the same ones are above 0. A tangent to such a hill never runs below it, so going to where the tangent
/// reaches 1 never oversteps, and a few of those come to the exact place.
///
/// From somewhere saturated already the way out is open: any way that heads toward none of what is there.
pub(crate) fn first_saturated(shares: &[Share], leg: &Packet, graze: f32) -> Vec<Constraint> {
    first_reaching(shares, leg, graze, 1.0)
}

/// The same, with the shares adding up to `limit` instead of 1.
pub(crate) fn first_over(shares: &[Share], leg: &Packet, limit: f32) -> Vec<Constraint> {
    first_reaching(shares, leg, 0.0, limit)
}

fn first_reaching(shares: &[Share], leg: &Packet, graze: f32, limit: f32) -> Vec<Constraint> {
    let path = leg.intention - leg.position;
    if path.dot(path) <= 1e-18 {
        return Vec::new();
    }
    let near: Vec<Along> = shares.iter().filter_map(|s| s.along(leg)).collect();
    let is_solid = |a: &&Along| matches!(a.share, Share::Solid(..));
    let rest: Vec<&Along> = near.iter().filter(|a| !is_solid(a)).collect();
    let mut all = Vec::new();
    // The solids are pieces of one shape: with each of them by itself, whichever is met first.
    for solid in near.iter().filter(is_solid) {
        all.extend(first_of(&[&rest[..], &[solid]].concat(), leg, path, graze, limit));
    }
    if all.is_empty() {
        all = first_of(&rest, leg, path, graze, limit);
    }
    all
}

fn first_of(near: &[&Along], leg: &Packet, path: Pos, graze: f32, limit: f32) -> Vec<Constraint> {
    let long = path.length();
    let mut from: Vec<f32> = near.iter().flat_map(|a| [a.from, a.to]).filter(|t| *t > 0.0 && *t < 1.0).collect();
    from.push(0.0);
    from.sort_by(f32::total_cmp);
    for (k, &start) in from.iter().enumerate() {
        let end = from.get(k + 1).copied().unwrap_or(1.0);
        let between = (start + end) * 0.5;
        let here = || near.iter().filter(|a| a.from < between && between < a.to).map(|a| a.share);
        let (mut t, mut full) = (start, limit);
        for _ in 0..32 {
            let at = leg.position + path * t;
            let (mut density, mut grows) = (0.0, 0.0);
            for s in here() {
                density += s.at(at);
                grows += s.grows(at, path).0;
            }
            let left = full - density;
            if left >= 0.0 && grows <= 0.0 {
                break;
            }
            let next = t + left / grows.max(1e-9);
            if left < 0.0 || next - t < 1e-6 {
                let refuse = |obstruction, toward: Pos| {
                    (toward.dot(path) > graze * long).then_some(Constraint { obstruction, point: at, toward, along: t })
                };
                let packets: f32 = here().filter(|s| matches!(s, Share::Cell(..))).map(|s| s.at(at)).sum();
                let (mut refused, mut slate) = (Vec::new(), Pos::default());
                for s in here() {
                    let toward = s.grows(at, path).1;
                    match s {
                        // On its way out of something solid's blur the way is open, unless packets make it too dense.
                        Share::Cell(..) if grows <= 0.0 && packets < limit => {}
                        Share::Cell(way, _) => refused.extend(refuse(Obstruction::Density(*way), toward)),
                        Share::Solid(..) => refused.extend(refuse(Obstruction::Boundary, toward)),
                        Share::Slate(_) => slate += toward,
                    }
                }
                refused.extend(refuse(Obstruction::Boundary, slate.unit()));
                if !refused.is_empty() {
                    return refused;
                }
                if grows <= 0.0 {
                    break;
                }
                // It only grazes what is there: on it goes, a hair deeper, up to where it does head in.
                full = density + 1e-3;
                continue;
            }
            if next >= end {
                break;
            }
            t = next;
        }
    }
    Vec::new()
}
