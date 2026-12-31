//! Scenes: starts for the play field and for the harness's strips, one thing to watch in each. A scene is
//! drawn as a map, a character for each cell, with what it is for and what good looks like. [`Run`] runs
//! one, and keeps the books on where its energy went.

use std::collections::VecDeque;

use v4::{Constants, Packet, Physics, Pos, Solid, Universe, overlaps};

use crate::ledger::Ledger;
use crate::matter::{self, VIOLET, YELLOW};

/// What a scene is measured by: each number with its name.
pub type Numbers = Vec<(String, f32)>;

/// A play field to run: its walls, the packets it starts with, and what pours in.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub name: String,
    pub physics: Physics,
    /// The cells that are missing.
    pub walls: Vec<usize>,
    pub solids: Vec<Solid>,
    /// Its static packets of slate.
    pub slate: Vec<Pos>,
    pub packets: Vec<Packet>,
    pub sources: Vec<Source>,
}

/// Where packets drop in from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The mass poured, or 0 for each of the five in turn.
    pub mass: f32,
    pub at: Pos,
    /// Phases from one packet to the next, and before the first.
    pub every: u32,
    pub after: u32,
    /// How many there will be.
    pub most: u32,
    /// How fast they come, downward, in cells per phase.
    pub speed: f32,
}

pub struct Scene {
    pub name: &'static str,
    /// What it is for, and what good looks like: the header of its strip.
    pub intent: &'static str,
    pub expect: &'static [&'static str],
    /// `#` is a wall, a digit is packets of that mass (two to a cell of the light ones), `v` is a source.
    pub map: &'static [&'static str],
    /// What it has with straight edges.
    pub solids: fn() -> Vec<Solid>,
    /// Its slate, static packets that the cells blur into one mask: `v4::strokes` lays them along a line.
    pub slate: fn() -> Vec<Pos>,
    pub pours: Option<Source>,
    pub tune: fn(&mut Constants),
    /// Phases for the packets to come to rest in before the scene starts.
    pub settle: u32,
    /// The phases its strip shows. It loops at the last one.
    pub times: &'static [u32],
    /// Part of the map to count packets in: what it is called, its rows and its columns.
    pub watch: Option<Watch>,
    /// What its numbers should come to by the end of the strip.
    pub checks: &'static [Check],
}

pub struct Watch {
    pub name: &'static str,
    pub rows: std::ops::Range<i64>,
    pub columns: std::ops::Range<i64>,
}

/// One number at the end of the strip, against a number or against another one of its numbers.
pub enum Check {
    AtLeast(&'static str, f32),
    AtMost(&'static str, f32),
    Below(&'static str, &'static str),
}

/// The constants a play field starts with. Light packets carry momentum on, and heavy ones eat it.
pub fn physics(columns: usize, rows: usize) -> Physics {
    Physics::new(columns, rows).with(|c| {
        c.transfer = true;
        (c.dense, c.drag, c.friction, c.mass_effect) = (3.0, 0.0002, 0.006, 2.0);
        (c.easing, c.standing) = (1.0, true);
    })
}

/// The burn while a scene comes to rest before it starts.
const SETTLING: f32 = 25.0;

/// The sandbox: an empty field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sandbox {
    pub columns: usize,
    pub rows: usize,
    /// Which of [`OUTLINES`].
    pub outline: usize,
}

pub const SANDBOX: Sandbox = Sandbox { columns: 28, rows: 24, outline: RECTANGLE };

/// The shapes a sandbox can have. The first two are as large as its columns and rows, the others have as much
/// room in all.
pub const OUTLINES: &[&str] =
    &["Along the cells", "Rectangle", "Landscape, 4:3", "Portrait, 3:4", "Square", "Hexagon", "Bolt"];
const RECTANGLE: usize = 1;
const SQUARE: usize = 4;
const HEXAGON: usize = 5;
pub const BOLT: usize = 6;

pub fn sandbox() -> Start {
    sandbox_of(SANDBOX)
}

pub fn sandbox_of(of: Sandbox) -> Start {
    let (space, solids) = of.lay_out();
    Start {
        name: "Sandbox".into(),
        physics: physics(space.0, space.1),
        walls: Vec::new(),
        solids,
        slate: Vec::new(),
        packets: Vec::new(),
        sources: Vec::new(),
    }
}

/// Everything outside the convex shape with these corners.
fn around(corners: &[Pos]) -> Vec<Solid> {
    let past = |f: &v4::Field| Solid::past(f.origin, f.rises * -1.0);
    Solid::with_corners(corners).edges.iter().map(past).collect()
}

/// The corners of a rectangle this wide and high.
fn rectangle(middle: Pos, wide: f32, high: f32) -> [Pos; 4] {
    let corner = |x: f32, y: f32| middle + Pos::new(x * wide * 0.5, y * high * 0.5);
    [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)]
}

/// The largest rectangle that has cells all over it.
fn straight(columns: usize, rows: usize) -> [Pos; 4] {
    // Where the zigzag of the rows of cells is farthest in.
    let tip = 0.5 / 3f32.sqrt();
    let (wide, high) = (columns as f32 - 0.5, (rows - 1) as f32 * v4::ROW);
    rectangle(Pos::new(wide * 0.5, high * 0.5), wide, high + 2.0 * tip)
}

impl Sandbox {
    /// Its columns and rows of cells, and the straight edges over them.
    fn lay_out(&self) -> ((usize, usize), Vec<Solid>) {
        let own = (self.columns, self.rows);
        if self.outline == 0 {
            return (own, Vec::new());
        }
        if self.outline == RECTANGLE {
            return (own, around(&straight(own.0, own.1)));
        }
        // As wide for its height as its shape is, with as much room as the columns and rows have.
        let hexagon = self.outline >= HEXAGON;
        let ratio = match self.outline {
            SQUARE => 1.0,
            2 => 4.0 / 3.0,
            3 => 0.75,
            _ => 2.0 / 3f32.sqrt(),
        };
        let wide = (own.0 as f32 * own.1 as f32 * v4::ROW * ratio).sqrt().max(3.0);
        let high = wide / ratio;
        let cells = |long: f32| (long.ceil() as usize + 1).clamp(3, 400);
        let (columns, rows) = (cells(wide), cells(high / v4::ROW));
        let all = straight(columns, rows);
        let middle = (all[0] + all[2]) * 0.5;
        let solids = if hexagon {
            let corner = |k: usize| {
                let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                middle + Pos::new(cos, sin) * (wide * 0.5)
            };
            let mut all = around(&std::array::from_fn::<_, 6, _>(corner));
            if self.outline == BOLT {
                all.push(Solid::with_corners(&rectangle(middle, wide * 0.3, wide * 0.3)));
            }
            all
        } else {
            around(&rectangle(middle, wide, high))
        };
        ((columns, rows), solids)
    }
}

/// A field with straight sides and a slab at a slant in its middle, for the zoo.
pub fn tilted_slab(columns: usize, rows: usize) -> Vec<Solid> {
    let all = straight(columns, rows);
    let (middle, way) = ((all[0] + all[2]) * 0.5, Pos::new(1.3, 0.75));
    let mut solids = around(&all);
    solids.push(Solid::slab(middle - way, middle + way, 1.0));
    solids
}

/// No straight edges: a scene of cells and walls alone.
const AS_CELLS: fn() -> Vec<Solid> = Vec::new;
const NO_SLATE: fn() -> Vec<Pos> = Vec::new;
/// How far apart static packets of slate are laid, in cells: half as far as each is blurred.
pub const GRAIN: f32 = 0.125;

const fn pour(mass: f32, every: u32, most: u32, speed: f32) -> Option<Source> {
    Some(Source { mass, at: Pos::new(0.0, 0.0), every, after: 0, most, speed })
}

const AS_IS: fn(&mut Constants) = |_| {};

pub const ALL: &[Scene] = &[
    Scene {
        name: "Pour",
        intent: "Pour: packets of five masses dropped one after another from the top middle onto the floor.",
        expect: &[
            "they pile up and spread out, each with room of its own",
            "the pile comes to rest once the pour stops",
        ],
        map: &[
            "............v...........",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: pour(0.0, 12, 80, 0.05),
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 200, 400, 700, 960, 1200, 1500, 2400],
        watch: None,
        checks: &[Check::AtMost("fastest", 0.1)],
    },
    Scene {
        name: "Heavy into a pool",
        intent: "Heavy into a pool: packets of mass 5 poured into a narrow pool of mass 1.",
        expect: &[
            "each landing's momentum spreads through the pool: its surface moves",
            "the light ones find their way up the sides, and the heavy ones work their way down",
        ],
        map: &[
            "......v.....",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
            "111111111111",
            "111111111111",
            "111111111111",
            "111111111111",
            "111111111111",
            "111111111111",
            "111111111111",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: pour(VIOLET, 12, 40, 0.05),
        tune: AS_IS,
        settle: 240,
        times: &[0, 60, 150, 300, 480, 700, 960, 1300],
        watch: None,
        checks: &[Check::Below("height of 5", "height of 1")],
    },
    Scene {
        name: "Drop",
        intent: "Drop: a clump of mass 5 comes down all at once into the middle of a wide pool of mass 1.",
        expect: &[
            "the clump hands the pool nearly all of its momentum",
            "watch what the pool does with it: spreads it evenly, channels it, or sends out a wavefront",
        ],
        map: &[
            "........................",
            "..........555...........",
            "..........555...........",
            "..........555...........",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "111111111111111111111111",
            "111111111111111111111111",
            "111111111111111111111111",
            "111111111111111111111111",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 80, 100, 130, 170, 240, 400, 700, 1000],
        watch: None,
        checks: &[],
    },
    Scene {
        name: "Silo",
        intent: "Silo: walls full of mass 4, held up in the middle of the field, with a leak in the bottom.",
        expect: &["it drains through the leak in a stream and piles up on the floor", "nothing passes through a wall"],
        map: &[
            "........................",
            ".......#44444444#.......",
            ".......#44444444#.......",
            ".......#44444444#.......",
            ".......#44444444#.......",
            ".......#44444444#.......",
            ".......#44444444#.......",
            ".......####..####.......",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "out", rows: 8..16, columns: 0..24 }),
        checks: &[Check::AtLeast("out", 20.0)],
    },
    Scene {
        name: "Silo, a hole in its side",
        intent: "Silo, a hole in its side: the silo full of mass 2, with the leak low in its right wall.",
        expect: &[
            "what is above presses it out sideways through the hole",
            "it drains down to the hole and no farther",
        ],
        map: &[
            "........................",
            "...#22222222#...........",
            "...#22222222#...........",
            "...#22222222#...........",
            "...#22222222#...........",
            "...#22222222............",
            "...#22222222............",
            "...##########...........",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "out", rows: 8..16, columns: 0..24 }),
        checks: &[Check::AtLeast("out", 30.0)],
    },
    Scene {
        name: "Pit",
        intent: "Pit: a block of mixed packets drops into a narrow pit, far too many at once for the cells down there.",
        expect: &[
            "packets in the over-dense cells at the bottom find their way to where it is less dense",
            "in the end hardly any place is too dense, unlike with `easing` at 0",
        ],
        map: &[
            "................",
            "....53142531....",
            "....21534215....",
            "....45213453....",
            "....13452134....",
            "....52341521....",
            "................",
            "................",
            "................",
            "#####......#####",
            "#####......#####",
            "#####......#####",
            "#####......#####",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 40, 70, 100, 150, 240, 400, 700, 1200, 2000],
        watch: Some(Watch { name: "in the pit", rows: 9..13, columns: 5..11 }),
        checks: &[Check::AtMost("fastest", 0.1)],
    },
    Scene {
        name: "Basin",
        intent: "Basin: mass 1 poured at the top of a ramp, which leads down into a basin.",
        expect: &["it runs down the ramp and over its end", "the basin fills up evenly and keeps what comes in"],
        map: &[
            "..v.....................",
            "........................",
            "........................",
            "........................",
            "##......................",
            "####....................",
            "..####..................",
            "....####................",
            "......####..............",
            "........####............",
            "..........##............",
            "..........#............#",
            "..........#............#",
            "..........#............#",
            "..........#............#",
            "..........##############",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: pour(YELLOW, 10, 120, 0.05),
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1600, 2400],
        watch: Some(Watch { name: "in the basin", rows: 10..15, columns: 11..23 }),
        checks: &[Check::AtLeast("in the basin", 100.0)],
    },
    Scene {
        name: "Dam",
        intent: "Dam: a column of mass 1 against the left side, let go.",
        expect: &["it collapses, runs along the floor to the far side and comes back", "it ends level"],
        map: &[
            "........................",
            "........................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
            "1111111.................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 30, 60, 100, 150, 240, 400, 700, 1000],
        watch: Some(Watch { name: "far half", rows: 0..12, columns: 12..24 }),
        checks: &[Check::AtLeast("far half", 40.0)],
    },
    Scene {
        name: "Funnel",
        intent: "Funnel: masses 1 and 5, one above the other, in a funnel with a narrow neck.",
        expect: &[
            "it runs through the neck without jamming for good",
            "watch the heavy ones and the light ones trade places",
        ],
        map: &[
            "#5555555555555555555555#",
            "##55555555555555555555##",
            "##11111111111111111111##",
            ".##111111111111111111##.",
            "..##1111111111111111##..",
            "...##11111111111111##...",
            "....##............##....",
            ".....##..........##.....",
            "......##........##......",
            ".......##......##.......",
            "........##....##........",
            ".........##..##.........",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
            "........................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "through", rows: 12..18, columns: 0..24 }),
        checks: &[Check::AtLeast("through", 60.0)],
    },
    Scene {
        name: "Straw",
        intent: "Straw: mass 5 dropped down a long straw into a pipe full of mass 1, open at both ends.",
        expect: &[
            "what comes down the straw bears on what is in the pipe",
            "watch where its push goes: out at the pipe's ends, back up the straw, or nowhere",
        ],
        map: &[
            "...........#.v#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "...........#..#...........",
            "......######..######......",
            "11111111111111111111111111",
            "11111111111111111111111111",
            "11111111111111111111111111",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: pour(VIOLET, 15, 40, 0.1),
        tune: AS_IS,
        settle: 240,
        times: &[0, 60, 150, 300, 450, 600, 900, 1200],
        watch: Some(Watch { name: "in the pipe", rows: 11..14, columns: 6..20 }),
        checks: &[],
    },
    Scene {
        name: "Billiards",
        intent: "Billiards: packets of mass 1 flying about with no gravity and no costs: billiard balls in space.",
        expect: &["they bounce off each other and off the sides and keep moving", "the momentum there is holds steady"],
        map: &[
            "................",
            ".*..*..*..*..*..",
            "................",
            "..*..*..*..*..*.",
            "................",
            ".*..*..*..*..*..",
            "................",
            "..*..*..*..*..*.",
            "................",
            ".*..*..*..*..*..",
            "................",
        ],
        solids: AS_CELLS,
        slate: NO_SLATE,
        pours: None,
        tune: |c| (c.gravity, c.drag, c.friction, c.mass_effect) = (0.0, 0.0, 0.0, 0.0),
        settle: 0,
        times: &[0, 20, 40, 80, 160, 320, 640, 960],
        watch: None,
        checks: &[],
    },
    Scene {
        name: "Slopes",
        intent: "Slopes: five masses poured onto straight slabs of slate at three slants, over a flat floor.",
        expect: &[
            "they slide down each slab in a straight line, faster the steeper it is",
            "nothing gets into a slab, and what rests on the floor lies level",
        ],
        map: &[
            "..........................",
            ".....v....................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
        ],
        solids: || {
            let mut all = around(&straight(26, 20));
            all.push(Solid::slab(Pos::new(2.0, 3.5), Pos::new(12.0, 7.0), 1.0));
            all.push(Solid::slab(Pos::new(23.5, 6.0), Pos::new(14.5, 11.5), 1.0));
            all.push(Solid::slab(Pos::new(4.0, 9.5), Pos::new(12.5, 12.5), 1.0));
            all
        },
        slate: NO_SLATE,
        pours: pour(0.0, 10, 90, 0.05),
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "on the floor", rows: 16..20, columns: 0..26 }),
        checks: &[Check::AtLeast("on the floor", 60.0)],
    },
    Scene {
        name: "Bowl",
        intent: "Bowl: five masses poured into a smooth, round bowl of slate, which is static packets blurred together.",
        expect: &[
            "they roll down its sides and rock back and forth, with nothing to catch on",
            "the pile comes to rest in the middle, and nothing gets through",
        ],
        map: &[
            "..........................",
            "............v.............",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
        ],
        solids: || around(&straight(26, 20)),
        slate: || {
            let round = |k: usize| {
                let (sin, cos) = (k as f32 / 24.0 * std::f32::consts::PI).sin_cos();
                Pos::new(12.7 + 10.0 * cos, 4.0 + 10.0 * sin)
            };
            // Its sides go up to the top, so that the only way out would be through it.
            let mut through: Vec<Pos> = (0..25).map(round).collect();
            through.insert(0, Pos::new(22.7, -1.0));
            through.push(Pos::new(2.7, -1.0));
            v4::strokes(&through, 1.0, GRAIN)
        },
        pours: pour(0.0, 8, 100, 0.05),
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "below the bowl", rows: 18..20, columns: 0..26 }),
        checks: &[Check::AtMost("below the bowl", 0.0)],
    },
    Scene {
        name: "Bolt",
        intent: "Bolt: a play field with a hexagon around it and a square in its middle, both with straight sides.",
        expect: &[
            "what lands on the square spills over both of its edges",
            "it runs down the slanted sides and comes to rest on the flat one",
        ],
        map: &[
            "..........................",
            "............v.............",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
            "..........................",
        ],
        solids: || Sandbox { columns: 23, rows: 27, outline: BOLT }.lay_out().1,
        slate: NO_SLATE,
        pours: pour(0.0, 6, 200, 0.05),
        tune: AS_IS,
        settle: 0,
        times: &[0, 60, 150, 300, 600, 900, 1200, 1500],
        watch: Some(Watch { name: "below the square", rows: 18..26, columns: 0..26 }),
        checks: &[Check::AtLeast("below the square", 80.0)],
    },
];

impl Scene {
    pub fn start(&self) -> Start {
        let (columns, rows) = (self.map[0].len(), self.map.len());
        let physics = physics(columns, rows).with(self.tune);
        let mut start = Start {
            name: self.name.into(),
            physics,
            walls: Vec::new(),
            solids: (self.solids)(),
            slate: (self.slate)(),
            packets: Vec::new(),
            sources: Vec::new(),
        };
        for (i, c) in self.map.iter().flat_map(|row| row.bytes()).enumerate() {
            let at = physics.space.spot(i);
            match c {
                b'#' => start.walls.push(i),
                b'v' => start.sources.extend(self.pours.map(|s| Source { at, after: s.after, ..s })),
                // One on the move, its own way.
                b'*' => {
                    let (sin, cos) = (i as f32 * 2.4).sin_cos();
                    start.packets.push(matter::packet(YELLOW, at, Pos::new(cos, sin) * 0.08));
                }
                b'1'..=b'5' => {
                    let mass = (c - b'0') as f32;
                    let spots: &[Pos] =
                        if mass < 3.0 { &[Pos::new(-0.2, 0.05), Pos::new(0.2, -0.05)] } else { &[Pos::new(0.0, 0.0)] };
                    start.packets.extend(spots.iter().map(|&by| matter::packet(mass, at + by, Pos::default())));
                }
                _ => {}
            }
        }
        start
    }

    /// When a loop starts over.
    pub fn ends(&self) -> u32 {
        self.times.last().copied().unwrap_or(960)
    }

    /// Runs the scene from its start, once it has settled.
    pub fn run(&self, physics: impl FnOnce(&mut Constants)) -> Run {
        let mut start = self.start();
        physics(&mut start.physics.constants);
        let mut run = Run::new(&start);
        run.settle(self.settle);
        run
    }

    /// Its numbers now: where its packets are, how fast, and where the energy went.
    pub fn measure(&self, run: &Run) -> Numbers {
        let mut out = run.measure();
        if let Some(w) = &self.watch {
            let space = run.universe.physics.space;
            let there = |i: &usize| {
                let (r, c) = space.place(*i);
                w.rows.contains(&r) && w.columns.contains(&c)
            };
            let n: usize = (0..space.len()).filter(there).map(|i| run.universe.cells[i].cached.len()).sum();
            out.push((w.name.into(), n as f32));
        }
        out
    }
}

/// How many phases a play field's ledger shows: half a second.
const LATELY: usize = 30;

/// A play field running.
#[derive(Clone)]
pub struct Run {
    pub universe: Universe,
    pub sources: Vec<Source>,
    /// How many each source has poured.
    poured: Vec<u32>,
    pub phase: u32,
    /// All its energy so far, and the same after each of the last phases, oldest first.
    pub ledger: Ledger,
    lately: VecDeque<Ledger>,
}

impl Run {
    pub fn new(start: &Start) -> Run {
        let mut universe = Universe::new(start.physics, &[]);
        universe.set_walls(start.walls.iter().map(|&i| (i, true)));
        universe.set_solids(start.solids.clone());
        universe.lay_slate(&start.slate);
        let mut run = Run {
            universe,
            sources: start.sources.clone(),
            poured: vec![0; start.sources.len()],
            phase: 0,
            ledger: Ledger::default(),
            lately: VecDeque::new(),
        };
        start.packets.iter().for_each(|p| run.pour(p));
        run
    }

    /// Lets it come to rest before anything is poured, sooner than it would by itself: with more resistance
    /// overall, and everything else as it is.
    pub fn settle(&mut self, phases: u32) {
        let constants = self.universe.physics.constants;
        self.universe.tune(Constants { burn: SETTLING, ..constants });
        (0..phases).for_each(|_| self.universe.advance());
        self.universe.tune(constants);
        self.ledger = Ledger { supernatural: self.still(), ..Ledger::default() };
        self.lately.clear();
    }

    /// How far over too dense it is where a packet is, by the others, as a share of that: the average of all of them.
    fn squeezed(&self) -> f32 {
        let map = self.universe.map();
        let dense = self.universe.physics.constants.dense;
        let over = |p: &Packet| (map.density_met(p, p.position) / dense - 1.0).max(0.0);
        map.packets().map(over).sum::<f32>() / map.packets().count().max(1) as f32
    }

    /// One more packet, from outside.
    pub fn pour(&mut self, p: &Packet) {
        self.ledger.supernatural += p.held() as f64;
        self.universe.pour(p);
    }

    /// Takes away the packets, the walls and the slate of these cells, and cuts them out of any solid.
    pub fn erase(&mut self, cells: &[usize]) {
        let gone = cells.iter().flat_map(|&i| &self.universe.cells[i].cached);
        self.ledger.supernatural -= gone.map(|p| p.held() as f64).sum::<f64>();
        self.universe.empty(cells.iter().copied());
        self.universe.set_walls(cells.iter().map(|&i| (i, false)));
        self.universe.clear_slate(cells.iter().copied());
        let space = self.universe.physics.space;
        let mut solids = self.universe.solids().to_vec();
        for &i in cells {
            let spot = space.spot(i);
            let edge = |way: &Pos| Solid::past(spot + *way * 0.5, *way * -1.0).edges[0];
            let cell = Solid { edges: space.lattice.ways().iter().map(edge).collect() };
            // What bounds the field has one edge, and stays.
            let cut = |s: &Solid| if s.edges.len() > 1 { s.without(&cell) } else { vec![s.clone()] };
            if solids.iter().any(|s| s.edges.len() > 1 && s.depth(spot) > -1.0) {
                solids = solids.iter().flat_map(cut).collect();
            }
        }
        self.universe.set_solids(solids);
    }

    /// Whether there is a cell at `at`, and room there for one more packet.
    pub fn room(&self, at: Pos) -> bool {
        let u = &self.universe;
        let i = u.physics.space.region(at);
        !u.is_wall(i)
            && !u.is_solid(at)
            && u.physics.space.holds(i, at)
            && u.local_density(at) <= u.physics.constants.dense
    }

    pub fn advance(&mut self) {
        if self.lately.len() == LATELY {
            self.lately.pop_front();
        }
        self.lately.push_back(self.ledger);
        for k in 0..self.sources.len() {
            let (s, n) = (self.sources[k], self.poured[k]);
            // One at a time, a little to either side of the last, waiting while the spot is taken.
            let at = s.at + Pos::new([0.0, 0.1, -0.1, 0.05, -0.05][n as usize % 5], 0.0);
            if n < s.most && self.phase >= s.after + n * s.every && self.room(at) {
                let mass = if s.mass > 0.0 { s.mass } else { [4.0, 1.0, 5.0, 2.0, 3.0][n as usize % 5] };
                self.pour(&matter::packet(mass, at, Pos::new(0.0, s.speed)));
                self.poured[k] += 1;
            }
        }
        self.universe.advance();
        self.phase += 1;
        self.universe.cells.iter().flat_map(|c| &c.cached).for_each(|p| self.ledger.add(&p.outcome));
    }

    /// All the momentum there is, as an amount.
    fn held(&self) -> f64 {
        self.universe.cells.iter().flat_map(|c| &c.cached).map(|p| p.held() as f64).sum()
    }

    /// The momentum there still is. What was left with a field in the last phase is on its way to the packets
    /// making it.
    pub fn still(&self) -> f64 {
        let published = self.universe.cells.iter().flat_map(|c| &c.moved);
        let on_its_way: f64 = published.flat_map(|p| p.bounces).map(|b| b.left.energy as f64).sum();
        self.held() + on_its_way
    }

    /// What nothing explains: near 0, or the model is broken.
    pub fn unexplained(&self) -> f64 {
        let l = &self.ledger;
        l.gravity + l.supernatural - l.burn - l.climbed - self.still()
    }

    /// The energy of the last half a second.
    pub fn recent(&self) -> Ledger {
        self.ledger.since(self.lately.front().unwrap_or(&Ledger::default()))
    }

    pub fn measure(&self) -> Numbers {
        let u = &self.universe;
        let floor = u.physics.space.extent().1.y;
        let all: Vec<Packet> = u.packets().collect();
        let fastest = all.iter().map(|p| p.velocity().length()).fold(0.0, f32::max);
        let outside = |i: usize| {
            let spot = u.physics.space.spot(i);
            let out = |p: &&Packet| {
                let at = p.position + spot;
                u.is_wall(i)
                    || !u.physics.space.holds(i, at)
                    || u.slate_at(at) > 1.02
                    || u.solids().iter().any(|s| s.depth(at) > 1e-3)
            };
            u.cells[i].cached.iter().filter(out).count()
        };
        let mut out = vec![
            ("packets".into(), all.len() as f32),
            ("poured".into(), self.poured.iter().sum::<u32>() as f32),
            ("outside".into(), (0..u.cells.len()).map(outside).sum::<usize>() as f32),
            ("overlaps".into(), overlaps(all.iter().copied(), 0.05).len() as f32),
            ("fastest".into(), fastest),
            ("squeezed".into(), self.squeezed()),
        ];
        for (mass, ..) in matter::MATTER {
            let of: Vec<f32> = all.iter().filter(|p| p.mass == mass).map(|p| floor - p.position.y).collect();
            if !of.is_empty() {
                out.push((format!("height of {mass}"), of.iter().sum::<f32>() / of.len() as f32));
            }
        }
        let l = &self.ledger;
        for (name, v) in [
            ("momentum", self.held()),
            ("from gravity", l.gravity),
            ("supernatural", l.supernatural),
            ("burned", l.burn),
            ("climbed", l.climbed),
            ("unexplained", self.unexplained()),
        ] {
            out.push((name.into(), v as f32));
        }
        out
    }
}

/// Quick checks over a strip's numbers. They are a signal, not the verdict: look at the strip.
pub fn checks(scene: &Scene, series: &[(u32, Numbers)]) -> Vec<(bool, String)> {
    let get = |m: &Numbers, k: &str| m.iter().find(|(n, _)| n == k).map_or(f32::NAN, |(_, v)| *v);
    let Some((_, last)) = series.last() else { return Vec::new() };
    let placed = scene.start().packets.len() as f32;
    let all = |ok: &dyn Fn(&Numbers) -> bool| series.iter().all(|(_, m)| ok(m));
    let most = series.iter().map(|(_, m)| get(m, "unexplained").abs()).fold(0.0, f32::max);
    let through = get(last, "from gravity").abs() + get(last, "momentum");
    let mut out = vec![
        (all(&|m| get(m, "packets") == placed + get(m, "poured")), "no packet is lost or added".to_string()),
        (all(&|m| get(m, "outside") == 0.0), "no packet is in a wall or past the edge".to_string()),
        (most <= 1e-3 * (1.0 + through), format!("the energy adds up (at most {most:.5} unexplained)")),
    ];
    for check in scene.checks {
        out.push(match check {
            Check::AtLeast(k, v) => (get(last, k) >= *v, format!("{k} is {:.2}, at least {v}", get(last, k))),
            Check::AtMost(k, v) => (get(last, k) <= *v, format!("{k} is {:.3}, at most {v}", get(last, k))),
            Check::Below(a, b) => {
                let (x, y) = (get(last, a), get(last, b));
                (x < y, format!("{a} is {x:.2}, below {b}, {y:.2}"))
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever is spawned is sunk or still momentum, and across and down add up to the whole.
    #[test]
    fn the_ledger_explains_all_the_energy() {
        for scene in ALL.iter().filter(|s| ["Pour", "Dam", "Billiards"].contains(&s.name)) {
            let mut run = Run::new(&scene.start());
            for _ in 0..240 {
                run.advance();
                for o in run.universe.cells.iter().flat_map(|c| &c.cached).map(|p| p.outcome) {
                    let came = o.brought + o.entered.max(0.0);
                    let went = o.movement.x + o.movement.y + o.change.x + o.change.y + o.burned;
                    assert!((came - went).abs() <= 1e-5 * (1e-3 + came), "{}: {o:?}", scene.name);
                }
            }
            let l = &run.ledger;
            assert!(run.unexplained().abs() < 1e-3 * (l.gravity + l.supernatural), "{}: {l:?}", scene.name);
        }
    }

    #[test]
    fn every_outline_has_cells_all_over_it() {
        for (outline, name) in OUTLINES.iter().enumerate() {
            for (columns, rows) in [(28, 24), (3, 3), (9, 40)] {
                let run = Run::new(&sandbox_of(Sandbox { columns, rows, outline }));
                let space = run.universe.physics.space;
                let (least, most) = space.extent();
                let mut open = 0;
                for k in 0..4000 {
                    let (x, y) = ((k as f32 * 0.618_034).fract(), (k as f32 * 0.754_877_7).fract());
                    let far = most - least + Pos::new(2.0, 2.0);
                    let p = least - Pos::new(1.0, 1.0) + Pos::new(far.x * x, far.y * y);
                    if outline > 0 && !run.universe.is_solid(p) {
                        assert!(space.holds(space.region(p), p), "{} {columns} {rows}: {p:?}", name);
                        open += 1;
                    }
                }
                assert!(outline == 0 || open > 400, "{} {columns} {rows}: {open}", name);
            }
        }
    }

    #[test]
    fn scenes_run_and_their_energy_adds_up() {
        for scene in ALL {
            assert!(scene.map.iter().all(|row| row.len() == scene.map[0].len()), "{}", scene.name);
            let mut run = scene.run(|_| {});
            if scene.name == "Bolt" {
                let ((columns, rows), _) = Sandbox { columns: 23, rows: 27, outline: BOLT }.lay_out();
                assert_eq!((scene.map[0].len(), scene.map.len()), (columns, rows), "its map and its outline");
            }
            for _ in 0..120 {
                run.advance();
            }
            let failed: Vec<String> = checks(scene, &[(120, scene.measure(&run))])
                .into_iter()
                .take(3)
                .filter(|c| !c.0)
                .map(|c| c.1)
                .collect();
            assert!(failed.is_empty(), "{}: {failed:?}", scene.name);
        }
    }
}
