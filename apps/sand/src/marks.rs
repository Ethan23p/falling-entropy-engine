//! Marks: what the zoo draws over a lattice to point at cells. An exhibit says which cells, and how
//! to paint them (outline a set, put a dot on one, link two, label one); `draw` turns that into
//! shapes for whatever the lattice is drawn as (hexagons or bricks). Weights and sizes are fractions
//! of a cell's size, so a mark reads the same on any lattice at any scale.

use std::f32::consts::TAU;

use engine::glam::Vec2;
use engine::{Shapes, rgb, rgba};
use sim::kinetic::Velocity;
use sim::{Dir, Material};

use crate::demo::{self, INK};
use crate::view::Fit;

/// A cell, by column and row. It may lie past the lattice's edge.
pub type At = (i32, i32);

/// The highlight color.
pub const GOLD: u32 = 0xffd23f;
/// The second highlight color, and proposals.
pub const CYAN: u32 = 0x5ad1ff;
/// What a highlight's pulse turns to.
pub const ORANGE: u32 = 0xff8a2a;
/// A highlighted outline or dot: back and forth between yellow and orange.
pub const HIGHLIGHT: Paint = Paint::Pulse { a: GOLD, b: ORANGE, period: 1.4 };

/// How a mark is colored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(u32),
    /// A color at an opacity.
    Faded(u32, f32),
    /// Back and forth between two colors, once every `period` seconds.
    Pulse {
        a: u32,
        b: u32,
        period: f32,
    },
}

impl Paint {
    pub fn color(self, time: f32) -> [f32; 4] {
        match self {
            Paint::Solid(c) => rgb(c),
            Paint::Faded(c, a) => rgba(c, a),
            Paint::Pulse { a, b, period } => {
                let t = 0.5 + 0.5 * (time * TAU / period).sin();
                let (a, b) = (rgb(a), rgb(b));
                [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
            }
        }
    }
}

/// One thing drawn over the lattice.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// The boundary of a set of cells: every stretch of a cell's edge with no other cell of the set
    /// across it.
    Outline { cells: Vec<At>, paint: Paint, weight: f32 },
    /// A dot on a cell's center.
    Dot { at: At, paint: Paint, radius: f32 },
    /// A stroke between two cells' centers. With `head`, a dot just short of `to` shows the way.
    Link { from: At, to: At, paint: Paint, weight: f32, head: bool },
    /// A direction out of a cell, in turns clockwise from up: an arrow, and a thin line on past it
    /// `reach` cells long (none at 0).
    Heading { at: At, turn: f32, paint: Paint, reach: f32 },
    /// A velocity's arrow, colored by its momentum; dimmed when not `lit`.
    Arrow { at: At, velocity: Velocity, lit: bool },
    /// Lines of text stacked on a cell, sized to fit it unless `size` is given.
    Text { at: At, lines: Vec<String>, paint: Paint, size: Option<f32> },
    /// Coordinates along the lattice's edges, like a spreadsheet's: a letter beside each row, a
    /// number above each column (see `name`).
    Axes { cols: i32, rows: i32 },
}

/// A cell's name by its coordinates: its row's letter and its column's number, A1 at the top left.
pub fn name((x, y): At) -> String {
    format!("{}{}", (b'A' + y as u8) as char, x + 1)
}

/// The color a material is drawn in.
pub fn material_color(m: Material) -> u32 {
    crate::options::TOOLS.iter().find(|t| t.1 == m).map_or(0x5a2a86, |t| t.2)
}

pub fn outline(cells: impl IntoIterator<Item = At>, paint: Paint) -> Mark {
    Mark::Outline { cells: cells.into_iter().collect(), paint, weight: 0.08 }
}

pub fn dot(at: At, paint: Paint) -> Mark {
    Mark::Dot { at, paint, radius: 0.15 }
}

pub fn link(from: At, to: At, paint: Paint) -> Mark {
    Mark::Link { from, to, paint, weight: 0.05, head: false }
}

pub fn text(at: At, lines: Vec<String>) -> Mark {
    Mark::Text { at, lines, paint: Paint::Solid(INK), size: None }
}

/// A cell and each of its neighbors.
pub fn neighborhood(at: At) -> Vec<At> {
    std::iter::once(at).chain(Dir::ALL.map(|d| sim::neighbor(at.0, at.1, d))).collect()
}

/// An origin and the two cells a direction (in turns clockwise from up) points most directly to:
/// the two neighbors whose directions bracket it, counterclockwise one first.
pub fn tripling(at: At, turn: f32) -> [At; 3] {
    let k = (turn.rem_euclid(1.0) * 6.0) as usize % 6;
    let near = |d: Dir| sim::neighbor(at.0, at.1, d);
    [at, near(Dir::ALL[k]), near(Dir::ALL[(k + 1) % 6])]
}

/// Draws `marks` in order over the lattice `fit` places.
pub fn draw(shapes: &mut Shapes, fit: &Fit, marks: &[Mark], time: f32) {
    let hex = fit.scale();
    for mark in marks {
        match mark {
            Mark::Outline { cells, paint, weight } => draw_outline(shapes, fit, cells, hex * weight, paint.color(time)),
            Mark::Dot { at, paint, radius } => {
                shapes.circle(center(fit, *at), hex * radius, paint.color(time));
            }
            Mark::Link { from, to, paint, weight, head } => {
                let (a, b) = (center(fit, *from), center(fit, *to));
                let color = paint.color(time);
                stroke(shapes, a, b, hex * weight, color);
                if *head {
                    shapes.circle(b - (b - a) * 0.18, hex * weight * 1.45, color);
                }
            }
            Mark::Heading { at, turn, paint, reach } => {
                let (c, color) = (center(fit, *at), paint.color(time));
                let a = turn * TAU;
                let dir = Vec2::new(a.sin(), -a.cos());
                if *reach > 0.0 {
                    stroke(shapes, c, c + dir * hex * reach, hex * 0.025, rgba(INK, 0.45));
                }
                let (tip, thick) = (c + dir * hex * 1.15, hex * 0.08);
                stroke(shapes, c, tip, thick, color);
                for side in [-1.0f32, 1.0] {
                    stroke(shapes, tip, tip + Vec2::from_angle(side * 2.6).rotate(dir) * hex * 0.3, thick, color);
                }
            }
            Mark::Arrow { at, velocity, lit } => {
                demo::arrow(shapes, center(fit, *at), hex, velocity.heading, velocity.momentum, *lit);
            }
            Mark::Axes { cols, rows } => {
                let size = hex * 0.42;
                let paint = rgba(INK, 0.6);
                let top = (0..*cols).flat_map(|x| corners(fit, (x, 0))).map(|p| p.y).fold(f32::MAX, f32::min);
                for x in 0..*cols {
                    let at = Vec2::new(center(fit, (x, 0)).x, top - size * 0.9);
                    shapes.text(at, size, &(x + 1).to_string(), paint);
                }
                let left = (0..*rows).flat_map(|y| corners(fit, (0, y))).map(|p| p.x).fold(f32::MAX, f32::min);
                for y in 0..*rows {
                    let at = Vec2::new(left - size * 0.9, center(fit, (0, y)).y);
                    shapes.text(at, size, &((b'A' + y as u8) as char).to_string(), paint);
                }
            }
            Mark::Text { at, lines, paint, size } => {
                let widest = lines.iter().map(|l| l.len()).max().unwrap_or(1).max(3) as f32;
                let size = size.map_or((hex * 0.42).min(hex * 1.5 / widest * 1.6), |s| hex * s);
                let (c, n) = (center(fit, *at), lines.len() as f32);
                for (i, l) in lines.iter().enumerate() {
                    let at = c + Vec2::new(0.0, (i as f32 - (n - 1.0) * 0.5) * size * 1.1);
                    shapes.text(at + Vec2::splat(size * 0.06), size, l, rgba(0x000000, 0.8));
                    shapes.text(at, size, l, paint.color(time));
                }
            }
        }
    }
}

/// A cell's center as drawn, hexagon or brick.
pub fn center(fit: &Fit, (x, y): At) -> Vec2 {
    if fit.bricks {
        let s = fit.size;
        return fit.origin
            + fit.texel * Vec2::new(2.0 * s * x as f32 + s, 2.0 * s * (y as f32 + 0.5 * (x & 1) as f32) + s);
    }
    demo::center(fit, x, y)
}

/// A cell's corners as drawn, clockwise on screen: a flat-topped hexagon, or a brick.
fn corners(fit: &Fit, at: At) -> Vec<Vec2> {
    let c = center(fit, at);
    let r = fit.scale();
    if fit.bricks {
        return [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| c + Vec2::new(a, b) * r).to_vec();
    }
    (0..6).map(|k| c + Vec2::from_angle(k as f32 * TAU / 6.0) * r).collect()
}

fn inside(poly: &[Vec2], p: Vec2) -> bool {
    (0..poly.len()).all(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        (b - a).perp_dot(p - a) >= 0.0
    })
}

/// Each edge is tested in a few pieces, so an edge half shared (bricks in offset columns) draws
/// only its open half.
fn draw_outline(shapes: &mut Shapes, fit: &Fit, cells: &[At], thick: f32, color: [f32; 4]) {
    const PIECES: usize = 4;
    let polys: Vec<Vec<Vec2>> = cells.iter().map(|&at| corners(fit, at)).collect();
    let eps = fit.scale() * 0.08;
    for (n, poly) in polys.iter().enumerate() {
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let out = -(b - a).perp().normalize();
            for k in 0..PIECES {
                let p0 = a + (b - a) * (k as f32 / PIECES as f32);
                let p1 = a + (b - a) * ((k + 1) as f32 / PIECES as f32);
                let probe = (p0 + p1) * 0.5 + out * eps;
                if !polys.iter().enumerate().any(|(m, q)| m != n && inside(q, probe)) {
                    stroke(shapes, p0, p1, thick, color);
                }
            }
        }
    }
}

/// A round-capped stroke from `a` to `b`.
pub fn stroke(shapes: &mut Shapes, a: Vec2, b: Vec2, thick: f32, color: [f32; 4]) {
    let d = b - a;
    shapes.rounded_rect(a + d * 0.5, Vec2::new(d.length() + thick, thick), thick * 0.5, color).rotate(d.y.atan2(d.x));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_neighborhood_is_seven_distinct_cells() {
        let n = neighborhood((1, 1));
        assert_eq!(n.len(), 7);
        assert!(n.iter().all(|a| n.iter().filter(|b| a == *b).count() == 1));
    }

    #[test]
    fn marks_tripling_takes_the_two_neighbors_bracketing_the_direction() {
        let near = |d: Dir| sim::neighbor(1, 1, d);
        assert_eq!(tripling((1, 1), 0.53), [(1, 1), near(Dir::Down), near(Dir::DownLeft)]);
        assert_eq!(tripling((1, 1), 0.04), [(1, 1), near(Dir::Up), near(Dir::UpRight)]);
        assert_eq!(tripling((1, 1), 0.99), [(1, 1), near(Dir::UpLeft), near(Dir::Up)]);
    }

    #[test]
    fn marks_name_cells_like_a_spreadsheet() {
        assert_eq!(name((0, 0)), "A1");
        assert_eq!(name((2, 0)), "A3");
        assert_eq!(name((0, 2)), "C1");
    }

    #[test]
    fn marks_pulse_reaches_both_colors() {
        let p = Paint::Pulse { a: 0xff0000, b: 0x0000ff, period: 1.0 };
        let (hi, lo) = (p.color(0.25), p.color(0.75));
        assert!(hi[2] > 0.99 && lo[0] > 0.99);
    }
}
