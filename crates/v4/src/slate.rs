//! Slate: dense, static matter. It is packets that nothing moves, all alike, so each is only a point; the cells
//! blur them into one mask (`Constants::blur`). This lays them out for whoever paints or programs some.

use crate::Pos;

/// Slate along these points, this wide: rows of static packets that run along the way, as near each other as
/// `apart`. Rows that follow the way make its sides smooth at any angle.
pub fn strokes(through: &[Pos], wide: f32, apart: f32) -> Vec<Pos> {
    let mut out = Vec::new();
    let ways: Vec<Pos> = through.windows(2).map(|p| (p[1] - p[0]).unit()).collect();
    for (k, p) in through.windows(2).enumerate() {
        let steps = (p[0].distance(p[1]) / apart).ceil().max(1.0) as usize;
        let last = k + 2 == through.len();
        for n in (if k == 0 { 0 } else { 1 })..=(if last { steps } else { steps - 1 }) {
            out.extend(row(p[0] + (p[1] - p[0]) * (n as f32 / steps as f32), ways[k], wide, apart));
        }
        if let Some(next) = ways.get(k + 1) {
            // Around the bend, close enough together that its outer side has no gap.
            let turned = (ways[k].x * next.y - ways[k].y * next.x).atan2(ways[k].dot(*next));
            let rows = (turned.abs() * wide * 0.5 / apart).ceil().max(1.0) as usize;
            for n in 0..=rows {
                let (sin, cos) = (turned * n as f32 / rows as f32).sin_cos();
                let way = Pos::new(ways[k].x * cos - ways[k].y * sin, ways[k].x * sin + ways[k].y * cos);
                out.extend(row(p[1], way, wide, apart));
            }
        }
    }
    out
}

/// A round dot of slate, this wide: rings of static packets.
pub fn dot(at: Pos, wide: f32, apart: f32) -> Vec<Pos> {
    let rings = (wide * 0.5 / apart).ceil() as usize;
    let ring = |r: usize| {
        let far = wide * 0.5 * r as f32 / rings.max(1) as f32;
        let count = ((std::f32::consts::TAU * far / apart).ceil() as usize).max(1);
        (0..count).map(move |k| {
            let (sin, cos) = (k as f32 / count as f32 * std::f32::consts::TAU).sin_cos();
            at + Pos::new(cos, sin) * far
        })
    };
    (0..=rings).flat_map(ring).collect()
}

/// One row of packets across the way.
fn row(at: Pos, way: Pos, wide: f32, apart: f32) -> impl Iterator<Item = Pos> {
    let aside = Pos::new(-way.y, way.x);
    let count = (wide / apart).ceil().max(1.0) as usize;
    (0..=count).map(move |k| at + aside * (wide * (k as f32 / count as f32 - 0.5)))
}
