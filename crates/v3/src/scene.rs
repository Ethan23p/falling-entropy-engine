//! Scenes: little toy cases of the grid model, each showing one feature straightforwardly, and the
//! measurements taken from them.
//!
//! - **Falling sand:** a wide, short field with sand at the top: sand falls under gravity and
//!   comes to rest on the floor, never crossing a boundary.
//! - **Deflection:** sand packets launched by a godlike impulse toward the floor at different
//!   angles, side by side, from six cells above it: what each spends into the floor comes back deflected by
//!   the floor's normal, and movement along the floor goes ahead.
//! - **Collision:** sand packets pressed against sand packets with gravity off: head on, one
//!   into one at rest, glancing, and one into a resting row: what a packet spends into another is
//!   transferred to it, so momentum passes along, conserved.

use crate::Pos;
use crate::colour::PALETTE;
use crate::grid::{Grid, Packet, Physics, RADIUS, SAND};
use crate::packet::splitmix;
use crate::physics::ROW;

/// The colour of sand.
pub const SAND_COLOUR: u32 = 0xe0a030;
/// The colour of water.
pub const WATER_COLOUR: u32 = 0x3a8ee6;
/// The colour of air.
pub const AIR_COLOUR: u32 = 0xc8d4e0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Falling,
    Deflection,
    Collision,
}

impl Scene {
    pub const ALL: [Scene; 3] = [Scene::Falling, Scene::Deflection, Scene::Collision];

    pub fn name(self) -> &'static str {
        match self {
            Scene::Falling => "Falling sand",
            Scene::Deflection => "Deflection",
            Scene::Collision => "Collision",
        }
    }

    /// The scene's lattice, columns by rows.
    pub fn size(self) -> (u32, u32) {
        match self {
            Scene::Falling => (48, 14),
            Scene::Deflection => (30, 12),
            Scene::Collision => (24, 10),
        }
    }

    /// How many phases the scene runs before it starts over (none: it runs on).
    pub fn rerun(self) -> Option<u32> {
        match self {
            Scene::Falling => Some(300),
            Scene::Deflection => Some(90),
            Scene::Collision => Some(60),
        }
    }

    /// The scene's packets at the start.
    pub fn packets(self) -> Vec<Packet> {
        let (columns, _) = self.size();
        match self {
            // Four staggered rows near the top, a packet's width or more apart (packets touch
            // now, so none starts inside another), each shaken a little off its place.
            Scene::Falling => (0..columns * 6)
                .map(|k| {
                    let h = splitmix(0x5a4d_0000 + k as u64);
                    let (a, b) = ((h & 0xffff) as f32 / 65536.0, ((h >> 16) & 0xffff) as f32 / 65536.0);
                    let per_row = columns * 6 / 4;
                    let (r, c) = ((k / per_row) as f32, (k % per_row) as f32);
                    let spacing = (columns as f32 - 2.0) / per_row as f32;
                    let x = 0.6 + (c + 0.5 * (r % 2.0)) * spacing + (a - 0.5) * (spacing - 2.0 * RADIUS);
                    let at = Pos::new(x, 0.3 + r * 2.0 * RADIUS + (b - 0.5) * 0.02);
                    Packet::new(SAND, at, Pos::new(0.0, 0.0), sand_shade(h >> 32))
                })
                .collect(),
            Scene::Deflection => LAUNCHES
                .iter()
                .enumerate()
                .map(|(k, &degrees)| {
                    let a = degrees.to_radians();
                    let (_, rows) = self.size();
                    let from = Pos::new(2.0 + 2.6 * k as f32, (rows - 1) as f32 * ROW - LAUNCH_HEIGHT);
                    let at = Packet::new(SAND, from, Pos::new(0.0, 0.0), PALETTE[k % PALETTE.len()]);
                    at.launched(Pos::new(a.sin(), a.cos()) * (LAUNCH_SPEED * SAND))
                })
                .collect(),
            Scene::Collision => {
                let sand = |x: f32, y: f32, vx: f32, k: usize| {
                    Packet::new(SAND, Pos::new(x, y), Pos::new(0.0, 0.0), PALETTE[k % PALETTE.len()])
                        .launched(Pos::new(vx * SAND, 0.0))
                };
                let row = |r: f32| 1.2 + r * 2.0 * ROW;
                let touch = 2.0 * RADIUS;
                // Thrown from four cells off: past max speed, a packet keeps what it couldn't spend,
                // so it arrives still holding most of its throw.
                let glance = 0.5 * RADIUS;
                let off = 4.0;
                vec![
                    // Head on.
                    sand(10.0 - off, row(0.0), THROW, 0),
                    sand(10.0 + touch + off, row(0.0), -THROW, 1),
                    // Into one at rest.
                    sand(10.0 - off, row(1.0), THROW, 2),
                    sand(10.0 + touch, row(1.0), 0.0, 3),
                    // Glancing: half a radius off the line of the throw.
                    sand(10.0 - off, row(2.0) - glance, THROW, 4),
                    sand(10.0 + (touch * touch - glance * glance).sqrt(), row(2.0), 0.0, 0),
                    // Into a resting row.
                    sand(10.0 - off, row(3.0), THROW, 1),
                    sand(10.0 + touch, row(3.0), 0.0, 2),
                    sand(10.0 + 2.0 * touch, row(3.0), 0.0, 3),
                    sand(10.0 + 3.0 * touch, row(3.0), 0.0, 4),
                ]
            }
        }
    }

    /// The scene's physics, as shipped.
    pub fn physics(self) -> Physics {
        let (columns, rows) = self.size();
        let mut physics = Physics::new(columns, rows);
        if self == Scene::Collision {
            // Gravity off, so contact alone moves momentum around.
            physics.gravity = 0.0;
        }
        physics
    }

    /// The scene at its start: the lattice with its packets cached.
    pub fn grid(self) -> Grid {
        self.grid_in(self.physics())
    }

    /// The scene at its start under the given physics (e.g. another gravity).
    pub fn grid_in(self, physics: Physics) -> Grid {
        let mut grid = Grid::new(physics);
        grid.destroyed += grid.cache(&self.packets()).len();
        grid.book_start();
        grid.give_feedback();
        grid
    }
}

impl Scene {
    /// What the scene is for, in a sentence or two: the header of its strip.
    pub fn intent(self) -> &'static str {
        match self {
            Scene::Falling => {
                "Falling sand: a wide, short field with sand in four staggered rows near the top, at rest. \
                 Gravity pulls every packet down alike; the floor's boundary stops them."
            }
            Scene::Deflection => {
                "Deflection: sand packets six cells above the floor, each launched by a godlike impulse toward \
                 the floor at a different angle (0 to 75 degrees from straight down)."
            }
            Scene::Collision => {
                "Collision: sand packets thrown into sand packets they touch, gravity off. Rows, top to \
                 bottom: head on; one into one at rest; glancing; one into a resting row of three."
            }
        }
    }

    /// What good looks like.
    pub fn expect(self) -> &'static [&'static str] {
        match self {
            Scene::Falling => &[
                "sand falls at a steady pace (it spends what gravity grants it on moving)",
                "no packet crosses a boundary",
                "every packet comes down onto the floor or onto other sand and rests there, pressing down: what it spends into what holds it comes back, and balances gravity",
            ],
            Scene::Deflection => &[
                "what each packet spends into the floor comes back pointing away from it: steep launches bounce, shallow ones slide",
                "along the floor, movement goes ahead the way it was going",
                "no packet crosses a boundary",
            ],
            Scene::Collision => &[
                "what a packet spends into another is transferred to it: the thrown one stops, the struck one goes on",
                "glancing, only the part along the line between them passes over",
                "momentum is conserved: the books close",
            ],
        }
    }

    /// The phases the strip shows.
    pub fn times(self) -> &'static [u32] {
        match self {
            Scene::Falling => &[0, 4, 8, 12, 16, 40, 400, 800],
            Scene::Deflection => &[0, 2, 4, 6, 8, 12, 20, 40],
            Scene::Collision => &[0, 2, 4, 5, 6, 8, 12, 20, 40],
        }
    }

    /// The scene's numbers for one snapshot: packets alive and destroyed, how many are past a hard
    /// surface, their mean height above the floor's row, how many have come down (within a few packets of the floor), the fastest
    /// momentum held, sideways momentum, what the surfaces have taken, and what the momentum books
    /// don't explain (drift).
    pub fn measure(self, g: &Grid) -> Vec<(&'static str, f32)> {
        let ps = g.packets();
        let floor = (g.physics.rows - 1) as f32 * ROW;
        let n = ps.len().max(1) as f32;
        let height = ps.iter().map(|p| floor - p.position.y).sum::<f32>() / n;
        let on_floor = ps.iter().filter(|p| floor - p.position.y < 1.5).count() as f32;
        let speed = ps.iter().map(|p| p.velocity.length()).fold(0.0, f32::max);
        vec![
            ("packets", ps.len() as f32),
            ("destroyed", g.destroyed as f32),
            ("past", past(g) as f32),
            ("height", height),
            ("down", on_floor),
            ("fastest", speed),
            ("momentum", ps.iter().map(|p| p.mass * p.velocity.x).sum()),
            ("taken", g.taken()),
            ("drift", g.ledger.drift.length()),
        ]
    }

    /// Quick checks over the snapshots (a signal, not the verdict: look at the strip).
    pub fn checks(self, series: &[(u32, Vec<(&'static str, f32)>)]) -> Vec<(bool, String)> {
        let get = |m: &Vec<(&'static str, f32)>, k: &str| m.iter().find(|(n, _)| *n == k).map_or(0.0, |(_, v)| *v);
        let placed = self.packets().len() as f32;
        let mut out = vec![
            (
                series.iter().all(|(_, m)| get(m, "packets") + get(m, "destroyed") == placed),
                format!("every packet is alive or counted destroyed ({placed} placed)"),
            ),
            (series.iter().all(|(_, m)| get(m, "past") == 0.0), "no packet is past a hard surface".to_string()),
        ];
        match self {
            Scene::Falling => {
                let last = series.last().map(|(_, m)| (get(m, "down"), get(m, "packets")));
                let (down, alive) = last.unwrap_or_default();
                out.push((down == alive, format!("{down} of {alive} came down to the floor or onto sand")));
                let n = series.len();
                let (h0, h1) = (get(&series[n - 2].1, "height"), get(&series[n - 1].1, "height"));
                out.push((
                    (h1 - h0).abs() < 0.01,
                    format!("settled: the pile holds still (mean height {h0:.3} then {h1:.3})"),
                ));
            }
            Scene::Collision => {
                let last = &series[series.len() - 1].1;
                let _ = last;
                out.push((
                    series.iter().all(|(_, m)| get(m, "taken") == 0.0),
                    "momentum passes between packets alone: none reaches a wall".to_string(),
                ));
            }
            Scene::Deflection => {
                for d in deflections() {
                    out.push((
                        d.leave.is_some_and(|l| l.x >= 0.0),
                        format!(
                            "launched {:>4.1}°: arrives at {:.2} per phase into the floor, leaves {}",
                            d.launch,
                            d.into,
                            d.leave.map_or("never".to_string(), |l| if l.y < 0.0 {
                                format!("bouncing at {:.1}° from the normal", l.x.atan2(-l.y).to_degrees())
                            } else {
                                format!("sliding at {:.2} along the floor", l.x)
                            })
                        ),
                    ));
                }
            }
        }
        // Summing in f32 leaves rounding of about a millionth of what passes through the books.
        let worst = series.iter().map(|(_, m)| get(m, "drift")).fold(0.0, f32::max);
        let through = series.iter().map(|(_, m)| get(m, "taken")).fold(1.0, f32::max);
        out.push((
            worst < 1e-5 * through + 1e-3,
            format!("the momentum books close (drift at most {worst:.4}, of {through:.0} through them)"),
        ));
        out
    }
}

/// How many packets are past the hard surface of the cell whose region holds them.
pub fn past(g: &Grid) -> usize {
    g.packets()
        .iter()
        .filter(|p| {
            let i = g.nearest(p.position)[0];
            g.cells[i].boundary.is_some_and(|s| s.depth(p.position) < -1e-4)
        })
        .count()
}

/// One Deflection launch, followed alone (packets have no identity, so the observer gives each its
/// own lattice): its angle from straight down, how fast it spent into the floor, and the momentum
/// it held as it left (`None`: it never reached the floor).
pub struct Deflected {
    pub launch: f32,
    pub into: f32,
    pub leave: Option<Pos>,
}

/// Follow every Deflection launch to its first phase against the floor.
pub fn deflections() -> Vec<Deflected> {
    let (columns, rows) = Scene::Deflection.size();
    Scene::Deflection
        .packets()
        .into_iter()
        .zip(LAUNCHES)
        .map(|(launch, degrees)| {
            let mut g = Grid::new(Physics::new(columns, rows));
            g.cache(&[launch]);
            let mut before = launch;
            for _ in 0..40 {
                g.pass(0);
                if g.taken() > 0.0 {
                    let a = g.packets()[0];
                    return Deflected { launch: degrees, into: before.velocity.y, leave: Some(a.velocity) };
                }
                before = g.packets()[0];
            }
            Deflected { launch: degrees, into: before.velocity.y, leave: None }
        })
        .collect()
}

/// The Deflection scene's launches, six cells above the floor, side by side: how high above the bottom
/// row's centres (in cell spacings; the floor's surface is half a spacing below them), each one's
/// direction in degrees from straight down (toward the right), and the speed each leaves at, in
/// cell spacings per phase.
pub const LAUNCH_HEIGHT: f32 = 6.0;
pub const LAUNCHES: [f32; 6] = [0.0, 15.0, 30.0, 45.0, 60.0, 75.0];
pub const LAUNCH_SPEED: f32 = 9.0;

/// The Collision scene's throws, in cell spacings per phase.
pub const THROW: f32 = 6.0;

/// A sand colour, a little lighter or darker by `h`.
fn sand_shade(h: u64) -> u32 {
    let d = (h % 5) as i32 * 10 - 20;
    let [_, r, g, b] = SAND_COLOUR.to_be_bytes();
    let c = |x: u8| (x as i32 + d).clamp(0, 255) as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No packet is past the hard surface of the cell whose region holds it.
    fn inside(g: &Grid) -> bool {
        g.packets().iter().all(|p| g.cells[g.region(p.position)].boundary.is_none_or(|s| s.depth(p.position) > -1e-4))
    }

    #[test]
    fn measure_falling_sand_comes_to_the_floor() {
        let mut g = Scene::Falling.grid();
        let start = g.packets().len();
        let floor = g.physics.rows as i64 - 1;
        let mut landed = None;
        for t in 1..=200 {
            g.pass(0);
            assert!(inside(&g), "a packet crossed a boundary at phase {t}");
            assert_eq!(g.packets().len() + g.destroyed, start, "packets are kept or destroyed loudly");
            let low = g.packets().iter().all(|p| g.cells[g.region(p.position)].row >= floor - 1);
            if low && landed.is_none() {
                landed = Some(t);
            }
        }
        let speed = g.packets().iter().map(|p| p.velocity.x.abs()).fold(0.0, f32::max);
        println!(
            "falling sand: {start} packets, all within the floor's two rows by phase {landed:?}; destroyed {}; surfaces took {:.2}; fastest sideways {speed:.3}",
            g.destroyed,
            g.taken()
        );
        assert!(landed.is_some(), "the sand came down to the floor");
    }

    #[test]
    fn measure_settled_sand_holds_still_and_the_books_close() {
        let mut g = Scene::Falling.grid();
        let mut at = Vec::new();
        for t in 1..=1000 {
            g.pass(0);
            if t == 500 || t == 1000 {
                at.push(g.packets().iter().map(|p| p.position.y).sum::<f32>());
            }
        }
        println!("sum of heights: phase 500 {:.3}, phase 1000 {:.3}; books {:?}", at[0], at[1], g.ledger);
        assert!((at[1] - at[0]).abs() < 2.0, "{at:?}");
        assert!(g.ledger.drift.length() < 1e-5 * g.ledger.surfaces.length() + 1e-3, "{:?}", g.ledger);
    }

    #[test]
    fn measure_deflection_comes_back_off_the_floor() {
        let mut g = Scene::Deflection.grid();
        for t in 1..=60 {
            g.pass(0);
            assert!(inside(&g), "a packet crossed a boundary at phase {t}");
        }
        for d in deflections() {
            println!("launched {:>4.1}°: into the floor at {:.3}, leaves holding {:?}", d.launch, d.into, d.leave);
            let leave = d.leave.expect("every launch reaches the floor");
            assert!(leave.x >= 0.0, "launch {}: keeps going the way it went along the floor", d.launch);
        }
        // Straight down lands on the floor and stays there (a throw past max speed meets the
        // floor with its own unspent momentum, which takes up what the floor sends back).
        assert!(deflections()[0].leave.unwrap().x.abs() < 1e-4);
    }

    #[test]
    fn measure_collision_passes_momentum_on() {
        let mut g = Scene::Collision.grid();
        for _ in 0..30 {
            g.pass(0);
        }
        // Momentum is only spent on movement or handed over: the books close.
        println!("collision books {:?}", g.ledger);
        assert!(g.ledger.drift.length() < 1e-3, "{:?}", g.ledger);
        assert!(g.balance().length() < 1e-3);
    }
}
