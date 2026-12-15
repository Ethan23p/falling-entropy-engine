//! The node lattice by arithmetic: where a node sits, its six neighbours, and the three nodes
//! nearest a point.

use crate::Pos;
use crate::physics::ROW;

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
