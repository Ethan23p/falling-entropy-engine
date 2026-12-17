//! Scenes: little toy cases of the grid model, each showing one feature straightforwardly, and the
//! measurements taken from them.
//!
//! - **Falling sand:** a wide, short field with sand at the top: sand falls under gravity and
//!   comes to rest on the floor, never crossing a boundary.
//! - **Deflection:** sand packets at rest, launched by a godlike impulse toward the floor at
//!   different angles, side by side: each deflects off the boundary at the angle it arrived at.

use crate::Pos;
use crate::colour::PALETTE;
use crate::grid::{Grid, Packet, Physics, SAND};
use crate::packet::splitmix;
use crate::physics::ROW;

/// The colour of sand.
pub const SAND_COLOUR: u32 = 0xe0a030;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Falling,
    Deflection,
}

impl Scene {
    pub const ALL: [Scene; 2] = [Scene::Falling, Scene::Deflection];

    pub fn name(self) -> &'static str {
        match self {
            Scene::Falling => "Falling sand",
            Scene::Deflection => "Deflection",
        }
    }

    /// The scene's lattice, columns by rows.
    pub fn size(self) -> (u32, u32) {
        match self {
            Scene::Falling => (48, 14),
            Scene::Deflection => (30, 12),
        }
    }

    /// How many phases the scene runs before it starts over (none: it runs on).
    pub fn rerun(self) -> Option<u32> {
        match self {
            Scene::Falling => None,
            Scene::Deflection => Some(150),
        }
    }

    /// The scene's packets at the start.
    pub fn packets(self) -> Vec<Packet> {
        let (columns, _) = self.size();
        match self {
            Scene::Falling => (0..columns * 6)
                .map(|k| {
                    let h = splitmix(0x5a4d_0000 + k as u64);
                    let (a, b) = ((h & 0xffff) as f32 / 65536.0, ((h >> 16) & 0xffff) as f32 / 65536.0);
                    let at = Pos::new(0.5 + a * (columns as f32 - 2.0), 0.3 + b * 2.0 * ROW);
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
                    at.launched(Pos::new(a.sin(), a.cos()) * (LAUNCH_SPEED * SAND as f32))
                })
                .collect(),
        }
    }

    /// The scene's physics, as shipped.
    pub fn physics(self) -> Physics {
        let (columns, rows) = self.size();
        Physics::new(columns, rows)
    }

    /// The scene at its start: the lattice with its packets cached.
    pub fn grid(self) -> Grid {
        self.grid_in(self.physics())
    }

    /// The scene at its start under the given physics (e.g. another gravity).
    pub fn grid_in(self, physics: Physics) -> Grid {
        let mut grid = Grid::new(physics);
        grid.destroyed += grid.cache(&self.packets()).len();
        grid.give_feedback();
        grid
    }
}

impl Scene {
    /// What the scene is for, in a sentence or two: the header of its strip.
    pub fn intent(self) -> &'static str {
        match self {
            Scene::Falling => {
                "Falling sand: a wide, short field with sand scattered over its top two rows, at rest. \
                 Gravity pulls every packet down alike; the floor's boundary stops them."
            }
            Scene::Deflection => {
                "Deflection: sand packets at rest a little above the floor, each launched by a godlike \
                 impulse toward the floor at a different angle (0 to 88 degrees from straight down)."
            }
        }
    }

    /// What good looks like.
    pub fn expect(self) -> &'static [&'static str] {
        match self {
            Scene::Falling => &[
                "sand falls, faster as it goes",
                "no packet crosses a boundary",
                "every packet comes to the floor's row and rests there, pressing down, handing the floor nothing more",
            ],
            Scene::Deflection => &[
                "each packet leaves the floor at the angle it arrived at (steeper: restitution, and the normal force cancels one phase of pull)",
                "along the surface, velocity is kept",
                "no packet crosses a boundary; the energy lost goes to the floor's cells",
            ],
        }
    }

    /// The phases the strip shows.
    pub fn times(self) -> &'static [u32] {
        match self {
            Scene::Falling => &[0, 4, 8, 12, 20, 40, 80],
            Scene::Deflection => &[0, 1, 2, 3, 5, 8, 14],
        }
    }

    /// The scene's numbers for one snapshot: packets alive and destroyed, how many are past a hard
    /// surface, their mean height above the floor's row, how many are on the floor's row, the fastest
    /// speed, kinetic energy, and the cells' energy.
    pub fn measure(self, g: &Grid) -> Vec<(&'static str, f32)> {
        let ps = g.packets();
        let floor = (g.physics.rows - 1) as f32 * ROW;
        let n = ps.len().max(1) as f32;
        let height = ps.iter().map(|p| floor - p.position.y).sum::<f32>() / n;
        let on_floor = ps.iter().filter(|p| floor - p.position.y < 0.5).count() as f32;
        let speed = ps.iter().map(|p| p.velocity.length()).fold(0.0, f32::max);
        let kinetic: f32 = ps.iter().map(|p| 0.5 * p.mass as f32 * p.velocity.dot(p.velocity)).sum();
        vec![
            ("packets", ps.len() as f32),
            ("destroyed", g.destroyed as f32),
            ("past", past(g) as f32),
            ("height", height),
            ("floor", on_floor),
            ("fastest", speed),
            ("kinetic", kinetic),
            ("energy", g.energy()),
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
                let h: Vec<f32> = series.iter().map(|(_, m)| get(m, "height")).collect();
                let drops: Vec<f32> = h.windows(2).map(|w| w[0] - w[1]).collect();
                out.push((
                    drops.len() > 2 && drops[1] > drops[0],
                    format!("sand speeds up as it falls (first drops {:.2}, {:.2})", drops[0], drops[1]),
                ));
                let last = series.last().map(|(_, m)| (get(m, "floor"), get(m, "packets")));
                let (floor, alive) = last.unwrap_or_default();
                out.push((floor == alive, format!("{floor} of {alive} on the floor's row at the end")));
            }
            Scene::Deflection => {
                for d in deflections() {
                    let ok = d.leave.is_some_and(|l| (l - d.expected).abs() < 0.1);
                    out.push((
                        ok,
                        format!(
                            "launched {:>4.1}°: arrives {:>4.1}°, leaves {} (expected {:.1}°)",
                            d.launch,
                            d.arrive,
                            d.leave.map_or("never".to_string(), |l| format!("{l:.1}°")),
                            d.expected
                        ),
                    ));
                }
            }
        }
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
/// own lattice): its angle from straight down, the angle it arrived at the floor and left at (from
/// the floor's normal), and the angle the normal force predicts.
pub struct Deflected {
    pub launch: f32,
    pub arrive: f32,
    pub leave: Option<f32>,
    pub expected: f32,
}

/// Follow every Deflection launch to its first bounce off the floor.
pub fn deflections() -> Vec<Deflected> {
    let (columns, rows) = Scene::Deflection.size();
    let angle = |v: Pos| v.x.atan2(v.y.abs()).to_degrees();
    Scene::Deflection
        .packets()
        .into_iter()
        .zip(LAUNCHES)
        .map(|(launch, degrees)| {
            let mut g = Grid::new(Physics::new(columns, rows));
            g.cache(&[launch]);
            let (e, gravity) = (g.physics.restitution, g.physics.gravity);
            let mut before = launch;
            for _ in 0..60 {
                g.pass(0);
                let a = g.packets()[0];
                if before.velocity.y > 0.0 && a.velocity.y < 0.0 {
                    let v = before.velocity;
                    // The normal force cancels one phase of gravity's pull into the floor and turns
                    // the rest back by the restitution; then gravity pulls, as every phase.
                    let back = Pos::new(v.x, -(v.y - gravity) * e + gravity);
                    return Deflected {
                        launch: degrees,
                        arrive: angle(v),
                        leave: Some(angle(a.velocity)),
                        expected: angle(back),
                    };
                }
                before = a;
            }
            Deflected { launch: degrees, arrive: angle(before.velocity), leave: None, expected: f32::NAN }
        })
        .collect()
}

/// The Deflection scene's launches, close above the floor, side by side: how high (in cell
/// spacings), each one's direction in degrees from straight down (toward the right), and the speed
/// each leaves at, in cell spacings per phase.
pub const LAUNCH_HEIGHT: f32 = 1.2;
pub const LAUNCHES: [f32; 7] = [0.0, 20.0, 40.0, 55.0, 70.0, 80.0, 88.0];
pub const LAUNCH_SPEED: f32 = 0.8;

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
            let low = g.packets().iter().all(|p| g.cells[g.region(p.position)].row == floor);
            if low && landed.is_none() {
                landed = Some(t);
            }
        }
        let speed = g.packets().iter().map(|p| p.velocity.x.abs()).fold(0.0, f32::max);
        println!(
            "falling sand: {start} packets, all on the floor's row by phase {landed:?}; destroyed {}; cells' energy {:.2}; fastest sideways {speed:.3}",
            g.destroyed,
            g.energy()
        );
        assert!(landed.is_some(), "the sand came down to the floor");
    }

    #[test]
    fn measure_settled_sand_hands_the_floor_nothing_more() {
        // Once sand rests, the floor's normal force holds it in equilibrium: no work, so the
        // cells' energy stops growing.
        let mut g = Scene::Falling.grid();
        let mut at = Vec::new();
        for t in 1..=2000 {
            g.pass(0);
            if t == 500 || t == 2000 {
                at.push(g.energy());
            }
        }
        println!("cells' energy: phase 500 {:.2}, phase 2000 {:.2}", at[0], at[1]);
        assert!(at[1] - at[0] < 0.01 * at[0].max(1.0), "{at:?}");
    }

    #[test]
    fn measure_deflection_leaves_at_the_angle_it_arrived() {
        let mut g = Scene::Deflection.grid();
        for t in 1..=60 {
            g.pass(0);
            assert!(inside(&g), "a packet crossed a boundary at phase {t}");
        }
        for d in deflections() {
            println!(
                "launched {:>4.1}°: arrives {:>4.1}° from the normal, leaves {:?} (a reflection predicts {:.1}°)",
                d.launch, d.arrive, d.leave, d.expected
            );
            let leave = d.leave.expect("every launch reaches the floor and comes back up");
            assert!((leave - d.expected).abs() < 0.1, "launch {}", d.launch);
        }
    }
}
