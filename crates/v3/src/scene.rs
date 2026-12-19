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
//! - **Pour:** sand poured onto the floor, a packet every other phase: it piles.
//! - **Sand into pool:** sand poured onto a pool of water: the water carries the momentum of
//!   each landing away, and the heavier sand works its way down.
//! - **Billiards:** water packets flying about a box with no gravity and no losses (no drag,
//!   burn, turning cost or scatter): billiard balls in space. With pure redirection their motion
//!   keeps up.
//! - **Silo:** a slate silo full of sand, held up in the middle of the field, with a leak in its
//!   bottom: the sand drains through it and piles on the floor.
//! - **Straw:** sand poured down a long slate straw into a slate pipe of water along the floor, open
//!   at both ends: a controlled look at where the sand's push goes in the water.

use crate::Pos;

/// Five colours that tell packets apart where a scene wants them told apart.
pub const PALETTE: [u32; 5] = [0xe8a23a, 0xa5c45a, 0x4fb3a9, 0x8f7ad8, 0xd9546a];
use crate::grid::{Grid, Packet, Physics, RADIUS, SAND, SLATE, SLATE_SPACING, WATER, is_static};
use crate::lattice::{ROW, splitmix};

/// The colour of sand.
pub const SAND_COLOUR: u32 = 0xe0a030;
/// The colour of water.
pub const WATER_COLOUR: u32 = 0x3a8ee6;
/// The colour of slate.
pub const SLATE_COLOUR: u32 = 0x5b6472;
/// The colour of air.
pub const AIR_COLOUR: u32 = 0xc8d4e0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Falling,
    Deflection,
    Collision,
    Pour,
    Pool,
    Silo,
    Billiards,
    Straw,
    /// A clump of sand of the given mass fired down into a wide pool of water.
    Drop(u16),
}

impl Scene {
    pub const ALL: [Scene; 11] = [
        Scene::Falling,
        Scene::Deflection,
        Scene::Collision,
        Scene::Pour,
        Scene::Pool,
        Scene::Silo,
        Scene::Billiards,
        Scene::Straw,
        Scene::Drop(2),
        Scene::Drop(10),
        Scene::Drop(50),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scene::Falling => "Falling sand",
            Scene::Deflection => "Deflection",
            Scene::Collision => "Collision",
            Scene::Pour => "Pour",
            Scene::Pool => "Sand into pool",
            Scene::Silo => "Silo",
            Scene::Billiards => "Billiards",
            Scene::Straw => "Straw",
            Scene::Drop(2) => "Drop, mass 2",
            Scene::Drop(10) => "Drop, mass 10",
            Scene::Drop(50) => "Drop, mass 50",
            Scene::Drop(_) => "Drop",
        }
    }

    /// The scene's lattice, columns by rows.
    pub fn size(self) -> (u32, u32) {
        match self {
            Scene::Falling => (48, 14),
            Scene::Deflection => (30, 12),
            Scene::Collision => (24, 10),
            Scene::Pour => (32, 12),
            Scene::Pool => (12, 18),
            Scene::Silo => (32, 14),
            Scene::Billiards => (16, 10),
            Scene::Straw => STRAW_SIZE,
            Scene::Drop(_) => (24, 16),
        }
    }

    /// How many phases the scene runs before it starts over (none: it runs on).
    pub fn rerun(self) -> Option<u32> {
        match self {
            Scene::Falling => Some(300),
            Scene::Deflection => Some(90),
            Scene::Collision => Some(60),
            Scene::Pour | Scene::Pool | Scene::Silo | Scene::Billiards | Scene::Straw => Some(450),
            Scene::Drop(_) => Some(200),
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
            Scene::Pour => Vec::new(),
            // A loose grid of water packets, each flying off in its own direction.
            Scene::Billiards => {
                let mut out = Vec::new();
                for r in 0..5 {
                    for c in 0..8 {
                        let k = (r * 8 + c) as u64;
                        let h = splitmix(0xb111_0000 + k);
                        let a = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
                        let speed = 0.3 + ((h >> 16) & 0xffff) as f32 / 65536.0 * 0.4;
                        let at = Pos::new(1.5 + c as f32 * 1.7, 1.0 + r as f32 * 1.5);
                        out.push(Packet::new(WATER, at, Pos::new(a.cos(), a.sin()) * speed, water_shade(h >> 32)));
                    }
                }
                out
            }
            // Slate walls (closer than touching, so no gaps), a leak in the bottom's middle, and
            // sand packed inside where there's room.
            Scene::Silo => {
                let mut g = Grid::new(self.physics());
                let (left, right, top, bottom) = SILO;
                let mid = (left + right) / 2.0;
                let mut out = Vec::new();
                let mut wall = |g: &mut Grid, at: Pos| {
                    let p = Packet::new(SLATE, at, Pos::new(0.0, 0.0), SLATE_COLOUR);
                    g.stamp(p);
                    out.push(p);
                };
                let mut y = top;
                while y <= bottom {
                    wall(&mut g, Pos::new(left, y));
                    wall(&mut g, Pos::new(right, y));
                    y += SLATE_SPACING;
                }
                let mut x = left + SLATE_SPACING;
                while x < right - 0.1 {
                    if (x - mid).abs() > SILO_LEAK / 2.0 + RADIUS {
                        wall(&mut g, Pos::new(x, bottom));
                    }
                    x += SLATE_SPACING;
                }
                let mut k = 0u64;
                let mut y = bottom - 2.0 * RADIUS;
                while y > top + RADIUS {
                    let mut x = left + 2.0 * RADIUS;
                    while x < right - 2.0 * RADIUS + 1e-3 {
                        let at = Pos::new(x, y);
                        if g.room(at) {
                            let p = Packet::new(SAND, at, Pos::new(0.0, 0.0), sand_shade(splitmix(0x5110_0000 + k)));
                            g.stamp(p);
                            out.push(p);
                        }
                        x += 0.55;
                        k += 1;
                    }
                    y -= 0.5;
                }
                out
            }
            // The straw's and the pipe's slate, then water filling the floor to the pipe's ceiling,
            // inside the pipe and out, where there's room.
            Scene::Straw => {
                let mut g = Grid::new(self.physics());
                let (lo, hi) = g.physics.boundary;
                let s = straw(&g);
                let mut out = Vec::new();
                let mut wall = |g: &mut Grid, at: Pos| {
                    let p = Packet::new(SLATE, at, Pos::new(0.0, 0.0), SLATE_COLOUR);
                    g.stamp(p);
                    out.push(p);
                };
                let mut y = STRAW_TOP;
                while y <= s.ceiling {
                    wall(&mut g, Pos::new(s.mid - STRAW_HALF, y));
                    wall(&mut g, Pos::new(s.mid + STRAW_HALF, y));
                    y += SLATE_SPACING;
                }
                let mut x = s.left;
                while x <= s.right + 1e-3 {
                    if (x - s.mid).abs() > STRAW_HALF + 0.1 {
                        wall(&mut g, Pos::new(x, s.ceiling));
                    }
                    x += SLATE_SPACING;
                }
                let mut r = 0;
                loop {
                    let y = hi.y - 0.3 - r as f32 * 0.5;
                    if y < s.ceiling + RADIUS + 0.05 {
                        break;
                    }
                    let mut x = lo.x + 0.3 + if r % 2 == 1 { 0.27 } else { 0.0 };
                    let mut k = 0u64;
                    while x < hi.x - 0.3 {
                        let at = Pos::new(x, y);
                        if g.room(at) {
                            let h = splitmix(0x5715_0000 + ((r as u64) << 16) + k);
                            let p = Packet::new(WATER, at, Pos::new(0.0, 0.0), water_shade(h));
                            g.stamp(p);
                            out.push(p);
                        }
                        x += 0.55;
                        k += 1;
                    }
                    r += 1;
                }
                out
            }
            // A narrow, deep pool of water, ten packets deep across the floor, packed where there's room;
            // the drop's pool is wide and eight deep.
            Scene::Pool | Scene::Drop(_) => {
                let depth = if self == Scene::Pool { POOL_DEPTH } else { DROP_DEPTH };
                let mut g = Grid::new(self.physics());
                let (lo, hi) = g.physics.boundary;
                let mut out = Vec::new();
                for r in 0..depth {
                    let y = hi.y - 0.3 - r as f32 * 0.5;
                    let mut x = lo.x + 0.3 + if r % 2 == 1 { 0.27 } else { 0.0 };
                    let mut k = 0u64;
                    while x < hi.x - 0.3 {
                        let at = Pos::new(x, y);
                        if g.room(at) {
                            let h = splitmix(0x9001_0000 + ((r as u64) << 16) + k);
                            let p = Packet::new(WATER, at, Pos::new(0.0, 0.0), water_shade(h));
                            g.stamp(p);
                            out.push(p);
                        }
                        x += 0.55;
                        k += 1;
                    }
                }
                out
            }
        }
    }

    /// What the scene pours in at this phase, wherever there's room (a scene's own brush).
    pub fn feed(self, g: &mut Grid, phase: u32) {
        if let Scene::Drop(mass) = self {
            // At phase 60 (the pool has settled), a clump of seven fired straight down from the top middle.
            if phase == 60 {
                let centre = Pos::new(g.physics.columns as f32 / 2.0, 1.0);
                let mut at = vec![centre];
                for k in 0..6 {
                    let a = k as f32 * std::f32::consts::PI / 3.0;
                    at.push(centre + Pos::new(a.cos(), a.sin()) * (2.0 * RADIUS + 0.02));
                }
                for (k, p) in at.into_iter().enumerate() {
                    let h = splitmix(0xd509_0000 + k as u64);
                    g.stamp(Packet::new(mass as f32, p, Pos::new(0.0, DROP_SPEED), sand_shade(h)));
                }
            }
            return;
        }
        let (from, to) = match self {
            Scene::Pour => (0, 240),
            Scene::Pool => (20, 200),
            Scene::Straw => (20, 320),
            _ => return,
        };
        if phase < from || phase >= to || !phase.is_multiple_of(3) {
            return;
        }
        let h = splitmix(0x7007_0000 + phase as u64);
        let jitter = ((h & 0xffff) as f32 / 65536.0 - 0.5) * 0.6;
        let (x, jitter) = match self {
            Scene::Straw => (straw(g).mid, jitter * 0.5),
            _ => (g.physics.columns as f32 / 2.0, jitter),
        };
        let at = Pos::new(x + jitter, 0.2);
        if g.room(at) {
            let speed = match self {
                Scene::Pool => POUR_SPEED,
                Scene::Straw => STRAW_SPEED,
                _ => 0.0,
            };
            g.stamp(Packet::new(SAND, at, Pos::new(0.0, speed), sand_shade(h >> 16)));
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
        if self == Scene::Billiards {
            // Space: no gravity and no losses.
            physics.gravity = 0.0;
            physics.burn = 0.0;
            physics.scatter = 0.0;
            physics.disperse = 0.0;
            physics.still = 0.0;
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
            Scene::Drop(_) => {
                "Drop: a wide pool of water eight packets deep; at phase 60, once it has settled, a clump of seven sand packets of this \
                 scene's mass is fired straight down into it from the top middle at 6 cells per phase."
            }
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
            Scene::Billiards => {
                "Billiards: forty water packets flying about a box in their own directions, no gravity and no \
                 losses (no drag, burn, turning cost or scatter): billiard balls in space."
            }
            Scene::Silo => {
                "Silo: a slate silo full of sand, held up in the middle of the field, with a leak in the middle of \
                 its bottom; vacuum all around."
            }
            Scene::Pour => {
                "Pour: sand poured from the top middle onto the floor, a packet every third phase for 240 phases."
            }
            Scene::Straw => {
                "Straw: a long slate straw down the middle into a slate pipe along the floor, open at both ends, with water \
                 filling the floor to the pipe's ceiling, inside and out; from phase 20 sand is fired down the straw at 2 cells per phase, \
                 a packet every third phase."
            }
            Scene::Pool => {
                "Sand into pool: a narrow pool of water ten packets deep; from phase 20 sand is poured onto it from the \
                 top middle, a packet every third phase."
            }
        }
    }

    /// What good looks like.
    pub fn expect(self) -> &'static [&'static str] {
        match self {
            Scene::Drop(_) => &[
                "the heavy sand bears down on the water and hands it nearly all of its momentum",
                "watch what the water does with it: spreads it evenly, channels it, or sends out a wavefront",
                "no packet crosses a boundary",
            ],
            Scene::Falling => &[
                "sand speeds up as it falls, until drag burns what gravity grants each phase",
                "no packet crosses a boundary",
                "every packet comes down onto the floor or onto other sand and rests there, pressing down: what it spends into what holds it comes back, and balances gravity",
            ],
            Scene::Deflection => &[
                "what each packet spends into the floor comes back pointing away from it: steep launches bounce, shallow ones slide",
                "along the floor, movement goes ahead the way it was going",
                "no packet crosses a boundary",
            ],
            Scene::Billiards => &[
                "pure redirection: packets bounce off each other and the walls and keep moving",
                "the motion (kinetic energy) holds steady",
            ],
            Scene::Silo => &[
                "the slate holds still and holds the sand: none passes through a wall",
                "sand drains through the leak in a stream and piles on the floor below",
            ],
            Scene::Pour => &[
                "the sand piles under the pour into a cone (heavy packets are content with small nudges)",
                "the pile holds still once the pour stops",
            ],
            Scene::Straw => &[
                "the sand comes down the straw and bears on the water in the pipe",
                "watch where its push goes: out the pipe's ends (the water outside rises), back up the straw, or nowhere",
                "the slate holds: nothing passes through a wall",
            ],
            Scene::Pool => &[
                "each landing's momentum spreads through the water: the surface moves",
                "the heavier sand works its way down under the water",
                "no packet crosses a boundary",
            ],
            Scene::Collision => &[
                "what a packet presses into another propagates to it: the thrown one stops, the struck one goes on",
                "glancing, only the part along the line between them passes over",
                "momentum is conserved: the books close",
            ],
        }
    }

    /// The phases the strip shows.
    pub fn times(self) -> &'static [u32] {
        match self {
            Scene::Drop(_) => &[0, 60, 62, 64, 66, 68, 72, 78, 86, 100, 130, 199],
            Scene::Falling => &[0, 4, 8, 12, 16, 40, 400, 800],
            Scene::Deflection => &[0, 2, 4, 6, 8, 12, 20, 40],
            Scene::Collision => &[0, 2, 4, 5, 6, 8, 12, 20, 40],
            Scene::Pour => &[0, 20, 60, 120, 180, 240, 300, 440],
            Scene::Silo => &[0, 10, 30, 60, 120, 240, 440],
            Scene::Billiards => &[0, 5, 10, 20, 40, 80, 160, 320, 440],
            Scene::Pool => &[0, 20, 40, 60, 100, 160, 260, 340, 440],
            Scene::Straw => &[0, 20, 40, 60, 100, 160, 240, 320, 440],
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
        // Mean height of the packets of one mass (0 with none).
        let of = |mass: f32| {
            let hs: Vec<f32> = ps.iter().filter(|p| p.mass == mass).map(|p| floor - p.position.y).collect();
            if hs.is_empty() { 0.0 } else { hs.iter().sum::<f32>() / hs.len() as f32 }
        };
        let mut out = vec![
            ("placed", g.stamped as f32),
            ("packets", ps.len() as f32),
            ("destroyed", g.destroyed as f32),
            ("past", past(g) as f32),
            ("height", height),
            ("down", on_floor),
            ("fastest", speed),
            ("momentum", ps.iter().filter(|p| !is_static(p.mass)).map(|p| p.mass * p.velocity.x).sum()),
            ("absorbed", g.absorbed()),
            ("drift", g.ledger.drift.length()),
            ("redirected", g.ledger.redirected_last),
            ("overlap", spacing(g).0),
            ("spacing", spacing(g).1),
            // At rest: the share of moving matter that's content, and the mean speed it holds.
            ("content", {
                let m: Vec<&Packet> = ps.iter().filter(|p| !is_static(p.mass)).collect();
                m.iter().filter(|p| g.content(p)).count() as f32 / m.len().max(1) as f32
            }),
            ("held", {
                let m: Vec<&Packet> = ps.iter().filter(|p| !is_static(p.mass)).collect();
                m.iter().map(|p| p.velocity.length()).sum::<f32>() / m.len().max(1) as f32
            }),
        ];
        if self == Scene::Billiards {
            let moving = || ps.iter().filter(|p| !is_static(p.mass));
            out.push(("motion", moving().map(|p| 0.5 * p.mass * p.velocity.dot(p.velocity)).sum()));
        }
        if self == Scene::Silo {
            let (left, right, _, bottom) = SILO;
            let moving = || ps.iter().filter(|p| !is_static(p.mass));
            out.push(("out", moving().filter(|p| p.position.y > bottom + RADIUS).count() as f32));
            out.push((
                "through",
                moving().filter(|p| p.position.y < bottom && (p.position.x < left || p.position.x > right)).count()
                    as f32,
            ));
        }
        if let Scene::Drop(mass) = self {
            out.push(("sand", of(mass as f32)));
            let water = || ps.iter().filter(|p| p.mass == WATER);
            out.push(("stirred", water().map(|p| 0.5 * p.mass * p.velocity.dot(p.velocity)).sum()));
            out.push(("water", of(WATER)));
        }
        if self == Scene::Straw {
            let s = straw(g);
            let outside = |p: &&Packet| p.position.x < s.left || p.position.x > s.right;
            let in_straw = |p: &&Packet| (p.position.x - s.mid).abs() < STRAW_HALF;
            let sand = || ps.iter().filter(|p| p.mass == SAND);
            let water = || ps.iter().filter(|p| p.mass == WATER);
            out.push(("sand", of(SAND)));
            // Sand that has reached the pipe (below its ceiling).
            out.push(("in pipe", sand().filter(|p| p.position.y > s.ceiling).count() as f32));
            // The water outside the pipe: its mean height, which rises if the pipe pushes water out.
            let level: Vec<f32> = water().filter(outside).map(|p| floor - p.position.y).collect();
            out.push(("outside", level.iter().sum::<f32>() / level.len().max(1) as f32));
            // Displacement in the pipe: the water left in it, and the sand's mean height there less the
            // water's (below zero: the sand lies under the water).
            let in_pipe = |p: &&Packet| p.position.x > s.left && p.position.x < s.right && p.position.y > s.ceiling;
            out.push(("water in pipe", water().filter(in_pipe).count() as f32));
            let mean = |h: Vec<f32>| if h.is_empty() { 0.0 } else { h.iter().sum::<f32>() / h.len() as f32 };
            let sand_h = mean(sand().filter(in_pipe).map(|p| floor - p.position.y).collect());
            let water_h = mean(water().filter(in_pipe).map(|p| floor - p.position.y).collect());
            out.push(("sand over water", if sand().filter(in_pipe).count() > 0 { sand_h - water_h } else { 0.0 }));
            // Water pushed up the straw, above the pipe's ceiling.
            out.push(("up straw", water().filter(in_straw).filter(|p| p.position.y < s.ceiling).count() as f32));
            // Sand on the wrong side of the straw's walls, above the pipe (the straw runs to the top).
            out.push((
                "through",
                ps.iter()
                    .filter(|p| {
                        !is_static(p.mass) && p.mass == SAND && !in_straw(p) && p.position.y < s.ceiling - RADIUS
                    })
                    .count() as f32,
            ));
        }
        if self == Scene::Pool {
            out.push(("sand", of(SAND)));
            // How far the sand has got into the water: the share of sand below the water's mean
            // height.
            let surface = of(WATER) + 2.0 * RADIUS;
            let sand: Vec<f32> = ps.iter().filter(|p| p.mass == SAND).map(|p| floor - p.position.y).collect();
            let under = sand.iter().filter(|&&h| h < surface - 2.0 * RADIUS).count() as f32;
            out.push(("under", if sand.is_empty() { 0.0 } else { under / sand.len() as f32 }));
            out.push(("water", of(WATER)));
        }
        out
    }

    /// Quick checks over the snapshots (a signal, not the verdict: look at the strip).
    pub fn checks(self, series: &[(u32, Vec<(&'static str, f32)>)]) -> Vec<(bool, String)> {
        let get = |m: &Vec<(&'static str, f32)>, k: &str| m.iter().find(|(n, _)| *n == k).map_or(0.0, |(_, v)| *v);
        let placed = self.packets().len() as f32;
        let mut out = vec![
            (
                series.iter().all(|(_, m)| get(m, "packets") + get(m, "destroyed") == placed + get(m, "placed")),
                format!("every packet is alive or counted destroyed ({placed} placed)"),
            ),
            (series.iter().all(|(_, m)| get(m, "past") == 0.0), "no packet is past a hard surface".to_string()),
        ];
        match self {
            Scene::Drop(_) => {}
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
                // Struck packets coast on and reach the walls later.
                out.push((
                    series.iter().filter(|(t, _)| *t <= 8).all(|(_, m)| get(m, "absorbed") == 0.0),
                    "momentum passes between packets alone: none reaches a wall by phase 8".to_string(),
                ));
            }
            Scene::Pour => {
                let n = series.len();
                let (h0, h1) = (get(&series[n - 2].1, "height"), get(&series[n - 1].1, "height"));
                out.push(((h1 - h0).abs() < 0.02, format!("settled after the pour: mean height {h0:.3} then {h1:.3}")));
            }
            Scene::Billiards => {
                let start = get(&series[0].1, "motion");
                let end = get(&series[series.len() - 1].1, "motion");
                out.push((
                    (end - start).abs() < 0.05 * start,
                    format!("the motion holds: {start:.3} at the start, {end:.3} at the end"),
                ));
            }
            Scene::Silo => {
                let last = &series[series.len() - 1].1;
                let out_n = get(last, "out");
                out.push((
                    series.iter().all(|(_, m)| get(m, "through") == 0.0),
                    "no sand passes through a wall".to_string(),
                ));
                out.push((out_n > 0.0, format!("sand drains through the leak: {out_n} out below the silo")));
            }
            Scene::Straw => {
                let last = &series[series.len() - 1].1;
                let start = get(&series[0].1, "outside");
                out.push((
                    series.iter().all(|(_, m)| get(m, "through") == 0.0),
                    "no sand passes through the straw's walls".to_string(),
                ));
                out.push((
                    get(last, "in pipe") > 0.0,
                    format!(
                        "sand reaches the pipe: {} in it; the water outside went from {start:.2} to {:.2} high, {} up the straw",
                        get(last, "in pipe"),
                        get(last, "outside"),
                        get(last, "up straw")
                    ),
                ));
            }
            Scene::Pool => {
                let last = &series[series.len() - 1].1;
                let (sand, water) = (get(last, "sand"), get(last, "water"));
                out.push((sand < water, format!("sand works down: sand's mean height {sand:.2}, water's {water:.2}")));
            }
            Scene::Deflection => {
                for d in deflections() {
                    out.push((
                        d.leave.is_some_and(|l| l.x >= 0.0 || d.wall),
                        format!(
                            "launched {:>4.1}°: arrives at {:.2} per phase into the floor, leaves {}",
                            d.launch,
                            d.into,
                            d.leave.map_or("never".to_string(), |l| if d.wall {
                                format!("off the side wall too, at {:.2}, {:.2}", l.x, l.y)
                            } else if l.y < 0.0 {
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
        let through = series.iter().map(|(_, m)| get(m, "absorbed")).fold(1.0, f32::max);
        out.push((
            worst < 1e-5 * through + 1e-3,
            format!("the momentum books close (drift at most {worst:.4}, of {through:.0} through them)"),
        ));
        out
    }
}

/// How many packets are past the hard surface of the cell whose region holds them.
/// How tightly moving packets sit: the share of them whose nearest moving neighbour is closer than
/// 80% of touching (overlapping), and the median distance to that neighbour (touching is 0.5).
pub fn spacing(g: &Grid) -> (f32, f32) {
    let mut near = Vec::new();
    for (i, c) in g.cells.iter().enumerate() {
        let around = g.within(i, 1);
        for p in c.cached.iter().filter(|p| !is_static(p.mass)) {
            let d = around
                .iter()
                .flat_map(|&j| g.cells[j].cached.iter())
                .filter(|q| !is_static(q.mass) && !(q.position == p.position && q.velocity == p.velocity))
                .map(|q| q.position.distance(p.position))
                .fold(f32::INFINITY, f32::min);
            if d.is_finite() {
                near.push(d);
            }
        }
    }
    if near.is_empty() {
        return (0.0, 0.0);
    }
    let over = near.iter().filter(|&&d| d < 1.6 * RADIUS).count() as f32 / near.len() as f32;
    near.sort_by(f32::total_cmp);
    (over, near[near.len() / 2])
}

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
    /// Whether it met the side wall too (a corner, or the wall before the floor), which sends it
    /// back the way it came.
    pub wall: bool,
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
                if g.absorbed() > 0.0 {
                    let a = g.packets()[0];
                    let wall = a.position.x < 1.0 || a.position.x > columns as f32 - 2.0;
                    return Deflected { launch: degrees, into: before.velocity.y, leave: Some(a.velocity), wall };
                }
                before = g.packets()[0];
            }
            Deflected { launch: degrees, into: before.velocity.y, leave: None, wall: false }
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
/// How fast sand is fired into the pool, in cell spacings per phase (past max speed, it holds the
/// rest as momentum).
const POUR_SPEED: f32 = 8.0;

/// How many packets deep the pool is.
const POOL_DEPTH: u32 = 10;

/// The drop's pool depth, and how fast its clump is fired down (cell spacings per phase; past max
/// speed it holds the rest as momentum).
const DROP_DEPTH: u32 = 8;
const DROP_SPEED: f32 = 6.0;

/// The silo: its left and right walls, top and bottom (positions in cell spacings).
const SILO: (f32, f32, f32, f32) = (12.0, 20.0, 1.0, 7.0);
/// How wide the leak in the silo's bottom is (a sand packet is 0.5 across).
const SILO_LEAK: f32 = 0.8;

/// The straw scene's lattice, its straw's top and half width (inside, from the middle to a wall's
/// centre: room for two sand packets side by side), and how far its pipe's ends sit from the field's sides.
const STRAW_SIZE: (u32, u32) = (28, 16);
const STRAW_TOP: f32 = 0.0;
const STRAW_HALF: f32 = 0.75;
const PIPE_INSET: f32 = 7.0;
/// How fast sand is fired down the straw (cell spacings per phase).
const STRAW_SPEED: f32 = 2.0;
/// How high the pipe's ceiling sits above the floor.
const PIPE_HIGH: f32 = 2.6;

/// Where the straw scene's straw and pipe are.
struct Straw {
    mid: f32,
    left: f32,
    right: f32,
    ceiling: f32,
}

fn straw(g: &Grid) -> Straw {
    let (lo, hi) = g.physics.boundary;
    Straw { mid: (lo.x + hi.x) / 2.0, left: lo.x + PIPE_INSET, right: hi.x - PIPE_INSET, ceiling: hi.y - PIPE_HIGH }
}

/// A shade of water.
fn water_shade(h: u64) -> u32 {
    [WATER_COLOUR, 0x3482d8, 0x4398ee, 0x2f7acc, 0x4ba0f0][(h % 5) as usize]
}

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
            g.absorbed()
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
            assert!(leave.x >= 0.0 || d.wall, "launch {}: keeps going the way it went along the floor", d.launch);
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

    #[test]
    fn measure_silo_drains_through_its_leak_and_holds_its_walls() {
        let scene = Scene::Silo;
        let mut g = scene.grid();
        let slate: Vec<Pos> = g.packets().iter().filter(|p| is_static(p.mass)).map(|p| p.position).collect();
        let mut series = Vec::new();
        for phase in 0..=240 {
            if [0, 60, 240].contains(&phase) {
                series.push((phase, scene.measure(&g)));
            }
            g.pass(0);
        }
        let now: Vec<Pos> = g.packets().iter().filter(|p| is_static(p.mass)).map(|p| p.position).collect();
        assert_eq!(slate.len(), now.len());
        assert!(slate.iter().all(|p| now.contains(p)), "the slate holds still");
        let checks = scene.checks(&series);
        for (ok, line) in &checks {
            println!("{} {line}", if *ok { "PASS" } else { "FAIL" });
        }
        assert!(checks.iter().all(|c| c.0));
    }
}
