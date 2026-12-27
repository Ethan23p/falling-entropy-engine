//! What the zoo holds: its exhibits, the views each one switches between, and the small universe
//! behind every view. The universes are `v4`'s own, run by its own update; an exhibit only chooses
//! where packets start, and which constants are turned on.

use v4::{Packet, Physics, Pos, STEPS, Space, Universe};

use Item::*;

/// Packets here come in five masses, told apart by colour. They stand for nothing else.
pub const PINK: f32 = 4.0;
pub const CYAN: f32 = 2.0;
pub const YELLOW: f32 = 1.0;
pub const GREEN: f32 = 3.0;
pub const VIOLET: f32 = 5.0;
const PINK_INK: u32 = 0xff7ac0;
const GREEN_INK: u32 = 0x7ed956;
const VIOLET_INK: u32 = 0x9a7cfe;
const YELLOW_INK: u32 = 0xffd23e;
const CYAN_INK: u32 = 0x3cc8e0;
/// The subject's colour is its mass's with this bit set. Packets have no identity, so the zoo
/// tells its subject apart the way anyone would: by colour.
const MARK: u32 = 1;

/// Something to look at: one universe, and what is drawn over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Pool,
    Momentum,
    Floorless,
    Slant,
    Intend,
    Drag,
    Friction,
    Contentment,
    Regions,
    Density,
    Local,
    Pull,
    Walls,
    Dense,
    ByMass,
    Passing,
    PassingFew,
    Update,
    CheckPhases,
    Modes,
}

/// One thing on the menu, under a heading. Its views are variants of it, switched in the details.
pub struct Exhibit {
    pub heading: &'static str,
    pub name: &'static str,
    pub views: &'static [View],
}

pub struct View {
    pub item: Item,
    pub label: &'static str,
    pub note: &'static str,
}

const fn v(item: Item, label: &'static str, note: &'static str) -> View {
    View { item, label, note }
}

const fn e(heading: &'static str, name: &'static str, views: &'static [View]) -> Exhibit {
    Exhibit { heading, name, views }
}

const MANY: &str = "Many packets";
const ONE: &str = "One packet";
const FIELDS: &str = "Cells and fields";
const RUNS: &str = "How it runs";

pub const MENU: &[Exhibit] = &[
    e(
        MANY,
        "Pool",
        &[v(
            Pool,
            "",
            "Every rule at once. What to look for: do they all come to rest, and does each have room of its own? A red ring marks packets that share a spot.",
        )],
    ),
    e(
        ONE,
        "Momentum",
        &[
            v(
                Momentum,
                "level floor",
                "Falling gains momentum and rising gives it back. When something is in the way, momentum converts into a change of direction, with movement (a bounce) or without it (rest). The four colors always add up to the same height, and the blue ends level with the packet.",
            ),
            v(
                Floorless,
                "floor taken away",
                "At rest a packet still means to go down, every phase. So when the floor goes, at 4.5 seconds, it falls at once.",
            ),
            v(
                Slant,
                "slanted floor",
                "A surface refuses only the part of the movement heading into it (red) and turns that part around. The rest is travel along it, so the packet hops and runs downhill.",
            ),
        ],
    ),
    e(
        ONE,
        "Intention",
        &[v(
            Intend,
            "",
            "Where the packet means to be next phase: where its velocity takes it, plus half of gravity's push, since that builds up on the way. The ring shows it, drawn ten times as far.",
        )],
    ),
    e(
        ONE,
        "Slowing down",
        &[
            v(Drag, "drag", "Travel costs a little momentum. The lower packet has drag, the upper one doesn't."),
            v(
                Friction,
                "friction",
                "A change in velocity costs momentum, the most for turning around. The lower packet pays for it, the upper one doesn't.",
            ),
            v(
                Contentment,
                "contentment",
                "Prevents jittering: below a small speed, a packet's velocity goes to zero. The heavier the packet, the sooner.",
            ),
        ],
    ),
    e(
        FIELDS,
        "Cells",
        &[v(
            Regions,
            "",
            "Each hexagon is a cell, lit while there are packets in its region. A cell reads only itself and its neighbors, and writes only itself.",
        )],
    ),
    e(
        FIELDS,
        "Density",
        &[
            v(
                Density,
                "of a cell",
                "A cell's packets make one field together. Its value is their mass added up (the number). Its origin is their center of mass (the cross), and it fades to 0 one cell away from there.",
            ),
            v(
                Local,
                "at a packet",
                "The density at any point is the average of the three nearest cells' fields there. The lines show what each of them reads at the outlined packet.",
            ),
        ],
    ),
    e(
        FIELDS,
        "Gravity",
        &[v(
            Pull,
            "",
            "One value and one direction, the same in every cell. A packet counts it once, and every mass falls the same.",
        )],
    ),
    e(
        FIELDS,
        "Boundary",
        &[v(
            Walls,
            "",
            "Every side of a cell with no neighbor is a wall. The packet stops where it meets one (the red line) and bounces off.",
        )],
    ),
    e(
        FIELDS,
        "Too dense",
        &[
            v(
                Dense,
                "a crowd",
                "Yellow meets the field that four pink packets make. Where that is too dense for yellow (hatched), it can't go farther in and turns away.",
            ),
            v(
                ByMass,
                "by mass",
                "The heavier a packet, the denser the space it can enter. Yellow turns back from the same cyan pair that violet goes straight through.",
            ),
        ],
    ),
    e(
        FIELDS,
        "Passing momentum on",
        &[
            v(
                Passing,
                "into one",
                "A packet leaves momentum with the field it bounces off (red). One phase later that field's cell passes it to the packets making the field (green). Two alike trade places: one stops, the other goes on.",
            ),
            v(
                PassingFew,
                "into three",
                "The cell shares what was left with it by mass, so the three move off together, and the field with them.",
            ),
        ],
    ),
    e(
        RUNS,
        "Cell update",
        &[
            v(
                Update,
                "its steps",
                "One update, a step per notch: update the packets, cache the ones now in the region, publish feedback for them, update the fields. Each step reads only what the neighbors have published.",
            ),
            v(
                CheckPhases,
                "its turn",
                "A cell sleeps while any neighbor is behind it, and updates once none is. So cells can update in any order and agree.",
            ),
        ],
    ),
    e(
        RUNS,
        "Field modes",
        &[v(
            Modes,
            "",
            "How a field reads at a point. Gravity is uniform, density is radial, a boundary is linear, and where a packet is in its cell is 2d. None of them ends at the edge of the picture.",
        )],
    ),
];

/// The exhibit a view belongs to.
pub fn exhibit(item: Item) -> &'static Exhibit {
    MENU.iter().find(|e| e.views.iter().any(|v| v.item == item)).expect("every item is on the menu")
}

pub fn note(item: Item) -> &'static str {
    exhibit(item).views.iter().find(|v| v.item == item).map_or("", |v| v.note)
}

/// What can be changed about the pool, and the options for each.
pub const POOL: [(&str, [&str; 2]); 7] = [
    ("packets", ["five masses", "all mass 5"]),
    ("too dense above", ["0.6 x mass", "0.4 x mass"]),
    ("passing momentum on", ["on", "off"]),
    ("contentment", ["on", "off"]),
    ("start", ["close", "spread out"]),
    ("floor", ["points", "flat"]),
    ("size", ["25 packets", "150 packets"]),
];

/// The option picked for each of those.
pub type Picks = [usize; POOL.len()];

/// One universe over the notches of the slider.
pub struct Pane {
    pub frames: Vec<Universe>,
    /// Where it is drawn.
    pub offset: Pos,
    pub caption: &'static str,
}

/// An exhibit's universes, the slider's notches, and the part of space in view.
pub struct Stage {
    pub panes: Vec<Pane>,
    pub notches: Vec<&'static str>,
    /// A play field: it runs through its frames by itself, and starts over.
    pub live: bool,
    /// The notch it opens on.
    pub opens: usize,
    pub least: Pos,
    pub most: Pos,
    /// The cell the exhibit is about.
    pub cell: usize,
    /// The latest of a universe still being run, a few phases at a time.
    pub ahead: Option<Universe>,
}

impl Stage {
    /// Runs what is still to be run, up to phase `n`.
    pub fn run_to(&mut self, n: usize) {
        let Some(u) = &mut self.ahead else { return };
        let frames = &mut self.panes[0].frames;
        while frames.len() <= n.min(PLAYED - 1) {
            u.advance();
            frames.push(seen(u));
        }
        if frames.len() == PLAYED {
            self.ahead = None;
        }
    }
}

/// A universe to look at and not run on: without what cells publish for one another, which is most of it.
fn seen(u: &Universe) -> Universe {
    let mut u = u.clone();
    for c in &mut u.cells {
        c.feedback = Vec::new();
        c.moved = Vec::new();
    }
    u
}

/// The slider of an exhibit that holds still.
const PHASES: [&str; 3] = ["phase - 1", "phase", "phase + 1"];
/// How fast a play field runs, in phases per second, and how long until it starts over.
pub const RATE: f32 = 60.0;
pub const SECONDS: f32 = 8.0;
const PLAYED: usize = (RATE * SECONDS) as usize;

pub fn is_subject(p: &Packet) -> bool {
    p.colour & MARK != 0
}

fn packet(mass: f32, x: f32, y: f32) -> Packet {
    thrown(mass, x, y, 0.0, 0.0)
}

/// A packet on the move, by cells per phase.
fn thrown(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    let colour = match mass {
        PINK => PINK_INK,
        CYAN => CYAN_INK,
        GREEN => GREEN_INK,
        VIOLET => VIOLET_INK,
        _ => YELLOW_INK,
    };
    Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), colour)
}

/// This packet as the exhibit's subject.
fn mark(p: Packet) -> Packet {
    Packet { colour: p.colour | MARK, ..p }
}

/// The universe over `n` phases.
fn run(physics: Physics, packets: &[Packet], n: usize) -> Vec<Universe> {
    let mut frames = vec![Universe::new(physics, packets)];
    for _ in 1..n {
        let mut next = frames.last().expect("a frame").clone();
        next.advance();
        frames.push(next);
    }
    frames
}

/// A straight surface across a play field: a point on it, and how far it slants, in degrees.
type Surface = (Pos, f32);

/// The same with one packet and a surface laid across the field, gone from phase `until` on.
fn run_on(physics: Physics, start: Packet, (point, slant): Surface, until: usize) -> Vec<Universe> {
    let mut u = Universe::new(physics.with(|c| c.contentment = 0.0), &[mark(start)]);
    let (across, down) = slant.to_radians().sin_cos();
    u.lay(point, Pos::new(-across, down));
    let mut frames = vec![u.clone()];
    for n in 1..PLAYED {
        u.advance();
        if n == until {
            u.lift();
        }
        frames.push(u.clone());
    }
    frames
}

/// The phase in which the floor goes.
pub const GOES: usize = (RATE * 4.5) as usize;

/// One packet at the top of a column of `rows` cells.
fn column(rows: usize) -> Stage {
    let physics = Physics::of(Space::column(rows)).with(|c| c.contentment = 0.0);
    let s = play(physics, &[mark(packet(CYAN, 0.0, 0.0))]);
    Stage { least: Pos::new(-0.7, -0.6), most: Pos::new(0.7, rows as f32 - 0.4), ..s }
}

/// A play field.
fn play(physics: Physics, packets: &[Packet]) -> Stage {
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = run(physics, packets, PLAYED);
    Stage { notches: vec![""; PLAYED], live: true, opens: 0, ..s }
}

/// Two play fields, one above the other.
fn both(a: (&'static str, Physics, &[Packet]), b: (&'static str, Physics, &[Packet])) -> Stage {
    let mut s = play(a.1, a.2);
    let down = Pos::new(0.0, s.most.y - s.least.y + 0.9);
    s.panes[0].caption = a.0;
    s.panes.push(Pane { frames: run(b.1, b.2, PLAYED), offset: down, caption: b.0 });
    Stage { least: s.least - Pos::new(0.0, 0.3), most: s.most + down, ..s }
}

/// Four packets of `mass` at rest around a cell's center.
fn cluster(physics: &Physics, cell: usize, mass: f32) -> Vec<Packet> {
    let c = physics.space.spot(cell);
    [(0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2)].iter().map(|o| packet(mass, c.x + o.0, c.y + o.1)).collect()
}

/// Packets let go over a field of cells, in rows, for the whole model to deal with.
fn pool(picks: Picks) -> Stage {
    let [alike, roomy, alone, restless, spread, flat, large] = picks.map(|p| p == 1);
    let masses = if alike { [VIOLET; 5] } else { [PINK, YELLOW, VIOLET, CYAN, GREEN] };
    let (columns, rows, across, down) = if large { (16, 12, 15, 10) } else { (6, 6, 5, 5) };
    let apart = if spread { 0.85 } else { 0.5 };
    let physics = Physics::new(columns, rows).with(|c| {
        c.transfer = !alone;
        if roomy {
            c.dense = 0.4;
        }
        if restless {
            c.contentment = 0.0;
        }
    });
    let place = |k: usize| {
        let (row, column) = (k / across, k % across);
        let lean = 0.13 * (row % 2) as f32;
        packet(masses[(k * 3 + row * (across / 5 - 1)) % 5], 0.55 + column as f32 + lean, -0.2 + apart * row as f32)
    };
    let mut u = Universe::new(physics, &(0..across * down).map(place).collect::<Vec<_>>());
    if flat {
        // Just above the points that the bottom row of cells ends in.
        let floor = physics.space.extent().1.y - 0.31;
        u.lay(Pos::new(0.0, floor), Pos::new(0.0, 1.0));
    }
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = vec![seen(&u)];
    Stage { notches: vec![""; PLAYED], live: true, opens: 0, ahead: Some(u), ..s }
}

fn stage(physics: Physics, packets: &[Packet], cell: usize) -> Stage {
    let (least, most) = physics.space.extent();
    let pane = Pane { frames: run(physics, packets, PHASES.len()), offset: Pos::default(), caption: "" };
    Stage { panes: vec![pane], notches: PHASES.to_vec(), live: false, opens: 1, least, most, cell, ahead: None }
}

/// Nothing pulls, burns or settles: only what an exhibit is about is turned on.
fn still(columns: usize, rows: usize) -> Physics {
    Physics::new(columns, rows).with(|c| {
        c.gravity = 0.0;
        c.drag = 0.0;
        c.friction = 0.0;
        c.contentment = 0.0;
    })
}

/// A few packets drifting through each other: nothing is too dense for them.
fn drifting() -> (Physics, Vec<Packet>) {
    let packets = vec![
        mark(thrown(PINK, 0.4, 0.5, 0.0055, 0.0045)),
        thrown(CYAN, 2.6, 2.3, -0.0035, -0.0025),
        thrown(YELLOW, 0.5, 2.5, 0.006, -0.004),
        thrown(CYAN, 2.9, 1.0, -0.0045, 0.003),
    ];
    (still(4, 4).with(|c| c.dense = f32::INFINITY), packets)
}

/// The same, fast enough that three phases show it.
fn everyday() -> (Physics, Vec<Packet>) {
    let packets = vec![
        mark(thrown(PINK, 1.75, 1.45, 0.32, 0.12)),
        thrown(CYAN, 2.3, 2.0, -0.1, -0.05),
        thrown(YELLOW, 1.65, 2.05, 0.05, 0.12),
        thrown(PINK, 0.6, 0.5, 0.1, 0.2),
        thrown(CYAN, 3.2, 0.7, -0.2, 0.1),
        thrown(YELLOW, 0.7, 2.5, 0.15, -0.1),
        thrown(CYAN, 3.4, 2.5, -0.12, 0.05),
    ];
    (still(5, 4), packets)
}

pub fn build(item: Item, picks: Picks) -> Stage {
    let middle = |p: &Physics, r, c| p.space.at(r, c).expect("on the field");
    match item {
        Local => {
            // Past three others at rest, so that all three cells have something to say.
            let p = still(4, 4).with(|c| c.dense = f32::INFINITY);
            let packets = [
                mark(thrown(YELLOW, 0.3, 1.25, 0.0062, 0.0)),
                packet(CYAN, 1.1, 1.75),
                packet(GREEN, 1.75, 0.8),
                packet(PINK, 2.5, 1.7),
            ];
            play(p, &packets)
        }
        Pool => pool(picks),
        Regions | Density => {
            let (p, packets) = drifting();
            play(p, &packets)
        }
        Pull => {
            let p = still(4, 4).with(|c| c.gravity = Physics::new(2, 2).constants.gravity * 0.1);
            play(p, &[packet(YELLOW, 0.5, -0.2), packet(PINK, 1.5, -0.2), packet(VIOLET, 2.5, -0.2)])
        }
        Intend => {
            let p = still(5, 4).with(|c| c.gravity = 0.0006);
            play(p, &[mark(thrown(CYAN, 0.5, 2.8, 0.016, -0.055))])
        }
        Walls => play(still(4, 4), &[mark(thrown(CYAN, 1.0, 1.2, 0.045, 0.03))]),
        Dense => {
            let p = still(5, 4);
            let mut packets = cluster(&p, middle(&p, 2, 2), PINK);
            packets.push(mark(thrown(YELLOW, 0.5, 0.2, 0.026, 0.017)));
            play(p, &packets)
        }
        ByMass => {
            let p = still(6, 2);
            let meeting = |mass| {
                let c = p.space.spot(middle(&p, 0, 3));
                vec![
                    packet(CYAN, c.x - 0.15, c.y),
                    packet(CYAN, c.x + 0.15, c.y),
                    mark(thrown(mass, 0.5, c.y, 0.013, 0.0)),
                ]
            };
            both(("yellow, mass 1", p, &meeting(YELLOW)), ("violet, mass 5", p, &meeting(VIOLET)))
        }
        Passing => {
            let p = still(7, 2).with(|c| c.transfer = true);
            let c = p.space.spot(middle(&p, 0, 3));
            let into = |mass, other| [mark(thrown(mass, 0.0, c.y, 0.018, 0.0)), packet(other, c.x, c.y)];
            both(("cyan into cyan", p, &into(CYAN, CYAN)), ("yellow into pink", p, &into(YELLOW, PINK)))
        }
        PassingFew => {
            let p = still(7, 4).with(|c| c.transfer = true);
            let c = p.space.spot(middle(&p, 1, 3));
            let three = [(0.2, 0.05), (-0.12, 0.2), (-0.08, -0.25)];
            let mut packets: Vec<Packet> = three.iter().map(|o| packet(CYAN, c.x + o.0, c.y + o.1)).collect();
            packets.push(mark(thrown(CYAN, 0.2, c.y, 0.018, 0.0)));
            play(p, &packets)
        }
        Drag => {
            let start = [mark(thrown(CYAN, 0.0, 0.0, 0.03, 0.0))];
            both(("no drag", still(6, 2), &start), ("drag", still(6, 2).with(|c| c.drag = 0.012), &start))
        }
        Friction => {
            let start = [mark(thrown(CYAN, 0.0, 0.0, 0.06, 0.0))];
            let rough = still(4, 2).with(|c| c.friction = Physics::new(2, 2).constants.friction);
            both(("no friction", still(4, 2), &start), ("friction", rough, &start))
        }
        Contentment => {
            let p = still(6, 2).with(|c| {
                c.drag = 0.012;
                c.contentment = 0.0016;
            });
            both(
                ("yellow, mass 1", p, &[mark(thrown(YELLOW, 0.0, 0.0, 0.05, 0.0))]),
                ("violet, mass 5", p, &[mark(thrown(VIOLET, 0.0, 0.0, 0.05, 0.0))]),
            )
        }
        Momentum => {
            // Room for its energy on the right, and its velocity under that.
            let s = column(4);
            Stage { most: Pos::new(4.7, s.most.y + 1.6), ..s }
        }
        Floorless => {
            let mut s = column(6);
            let physics = s.panes[0].frames[0].physics;
            s.panes[0].frames = run_on(physics, packet(CYAN, 0.0, 0.0), (Pos::new(0.0, 2.2), 0.0), GOES);
            s
        }
        Slant => {
            let (steep, gentle) = (Physics::new(7, 5), Physics::new(7, 3));
            let mut s = both(("steep", steep, &[]), ("gentle, starting at rest on it", gentle, &[]));
            s.panes[0].frames = run_on(steep, packet(CYAN, 0.3, 0.0), (Pos::new(0.0, 0.7), 30.0), PLAYED);
            s.panes[1].frames = run_on(gentle, packet(CYAN, 0.3, 0.7528), (Pos::new(0.0, 0.7), 10.0), PLAYED);
            s
        }
        Modes => {
            let mut s = stage(still(3, 3), &[], 4);
            (s.least, s.most) = (Pos::new(-1.5, -1.9), Pos::new(4.3, 4.6));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        CheckPhases => {
            let (p, packets) = everyday();
            let i = middle(&p, 1, 2);
            let mut u = Universe::new(p, &packets);
            let around: Vec<usize> = p.space.neighbours(i).collect();
            let mut frames = Vec::new();
            // It takes a step, and now every neighbour is behind.
            u.update(i);
            frames.push(u.clone());
            // All but one catch up; it is still asleep.
            for &n in &around[1..] {
                u.update(n);
            }
            u.update(i);
            frames.push(u.clone());
            // The last one does, and it can go on.
            u.update(around[0]);
            frames.push(u.clone());
            let mut s = stage(p, &[], i);
            s.panes[0].frames = frames;
            s.notches = vec!["just updated", "one behind", "caught up"];
            s
        }
        Update => {
            let (p, packets) = everyday();
            let mut s = stage(p, &packets, middle(&p, 2, 2));
            let mut u = s.panes[0].frames[0].clone();
            let mut frames = vec![u.clone()];
            for _ in STEPS {
                u.step();
                frames.push(u.clone());
            }
            s.panes[0].frames = frames;
            s.notches = vec!["start", "packets", "cache", "feedback", "fields"];
            s.opens = 0;
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The captions say so.
    #[test]
    fn exhibits_yellow_turns_back_and_violet_passes_through() {
        let stage = build(Item::ByMass, Picks::default());
        let end = |pane: &Pane, k: usize| pane.frames[k].packets().find(is_subject).unwrap();
        assert!((0..PLAYED).all(|k| end(&stage.panes[0], k).position.x < 3.0));
        let passed = end(&stage.panes[1], 300);
        assert!(passed.position.x > 4.0 && passed.velocity().x > 0.0 && passed.velocity().y == 0.0, "{passed:?}");
    }

    #[test]
    fn exhibits_the_packet_rests_until_the_floor_goes_and_falls_at_once() {
        let stage = build(Item::Floorless, Picks::default());
        let y = |k: usize| stage.panes[0].frames[k].packets().next().unwrap().position.y;
        assert!((GOES - 60..=GOES).all(|k| (y(k) - 2.2).abs() < 1e-3), "{}", y(GOES));
        assert!((GOES..GOES + 40).all(|k| y(k + 1) > y(k)) && y(GOES + 40) > 4.0, "{}", y(GOES + 40));
    }

    /// Of two alike, one stops and the other goes on.
    #[test]
    fn exhibits_a_packet_passes_its_motion_on() {
        let stage = build(Item::Passing, Picks::default());
        let now: Vec<Packet> = stage.panes[0].frames[180].packets().collect();
        let speed = |subject: bool| now.iter().find(|p| is_subject(p) == subject).unwrap().velocity().x;
        assert!(speed(true).abs() < 1e-5 && (speed(false) - 0.018).abs() < 1e-5, "{now:?}");
    }

    /// Most of the time some cell holds two, so that the sum and the center of mass show.
    #[test]
    fn exhibits_density_shows_cells_with_more_than_one_packet() {
        let stage = build(Item::Density, Picks::default());
        let shared = stage.panes[0].frames.iter().filter(|u| u.cells.iter().any(|c| c.cached.len() > 1)).count();
        assert!(shared * 3 > PLAYED, "{shared} of {PLAYED}");
    }
}
