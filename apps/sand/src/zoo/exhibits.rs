//! What the zoo holds: every concept on the v4 board, in its order, and the small universe each one
//! is shown in. The universes are `v4`'s own, run by its own update; an exhibit only chooses where
//! packets start, and sometimes a faster pace, so that three phases are enough to see it.

use v4::{Lattice, Packet, Physics, Pos, STEPS, Space, Universe};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    One,
    ManyColors,
    TwoColors,
    Hypothetical,
    Loss,
    Physics_,
    Lattice_,
    Shape,
    Gravity,
    Vacuum,
    Cell,
    CellPosition,
    CellPhase,
    CellFields,
    CellCached,
    CellFeedback,
    CheckPhases,
    Update,
    Field,
    Modes,
    BoundaryField,
    PositionField,
    GravityField,
    DensityField,
    LocalDensity,
    Feedback,
    Packet_,
    PacketPosition,
    PacketPhase,
    Velocity,
    Intention,
    Colour,
    Mass,
}

pub struct Entry {
    pub item: Item,
    /// 0 for an entity or a process, 1 for what belongs to it.
    pub depth: u8,
    pub name: &'static str,
    pub note: &'static str,
}

const fn e(item: Item, depth: u8, name: &'static str, note: &'static str) -> Entry {
    Entry { item, depth, name, note }
}

pub const MENU: &[Entry] = &[
    e(
        One,
        0,
        "One packet",
        "Ideal: it falls straight down, faster and faster, with nothing to slow it. It lands, bounces lower each time, and comes to rest on the floor. Then it stays, perfectly still.",
    ),
    e(
        ManyColors,
        0,
        "A column of five colors",
        "Ideal: they fall together, and sort themselves out as they land. Heavier ones slip down past lighter ones, so it ends with violet (mass 5) lowest and yellow (mass 1) highest. Each finds its own space, and all come to rest.",
    ),
    e(
        TwoColors,
        0,
        "A column of two colors",
        "Ideal: pink (mass 4) and cyan (mass 2) start out alternating. By the end the pink are together below and the cyan together above, evenly spaced within each group, and all come to rest.",
    ),
    e(
        Hypothetical,
        0,
        "Three cells, four packets",
        "Ideal: whichever starts lowest, pink (mass 4) ends in the bottom cell, both cyan (mass 2) in the middle, and yellow (mass 1) on top. On the right pink first rests on the cyan pair, then slips through.",
    ),
    e(
        Loss,
        1,
        "What moves them",
        "One rule. A packet is drawn to the place within one cell separation that has the least loss: the local density there, plus its own mass times the height. The more the loss falls on the way, the harder it is drawn, and it keeps the velocity that gives it. The shade is that loss for the outlined packet, brightest where it is least. Rings are where each is drawn.",
    ),
    e(
        Physics_,
        0,
        "Physics",
        "The controller: space and the constants, the same for every cell, that hold still while everything else moves.",
    ),
    e(
        Lattice_,
        1,
        "Lattice",
        "How cells are arranged. Aligned rows make squares; offset rows make hexagons, where all six neighbours are equally far and three cells meet at every corner. The universe runs on the offset lattice.",
    ),
    e(Shape, 1, "Shape", "The play field: the rectangle packets stay inside."),
    e(
        Gravity,
        1,
        "Gravity",
        "One uniform pull, the same everywhere: a linear field with a single value and a direction. Every cell signals it, and a packet counts it once. With nothing else around, every mass falls the same.",
    ),
    e(
        Vacuum,
        0,
        "Vacuum",
        "Explicitly nothing. Hatched cells cache no packets, and their density field says so: its value is 0.",
    ),
    e(
        Cell,
        0,
        "Cell",
        "The environment. The hexagon is its region, whose packets it caches. The lines go to its neighbours, whose published state it reads.",
    ),
    e(CellPosition, 1, "Position", "Constant. Where the cell sits on the lattice; everything else about it is live."),
    e(CellPhase, 1, "Phase", "How many updates the cell has taken. Every cell counts its own."),
    e(
        CellFields,
        1,
        "Fields",
        "The fields coupled to this cell, as many as physics calls for. Here density follows its packets, gravity and position hold still, and a boundary field grows on each side where a neighbour is missing.",
    ),
    e(
        CellCached,
        1,
        "Cached packets",
        "The packets in the cell's region. When one crosses into the next region, the next cell caches it: each packet is always held by exactly one cell.",
    ),
    e(
        CellFeedback,
        1,
        "Published feedback",
        "What the cell tells each packet around it, including those a neighbour caches: its fields, as they are for that packet. Packets have no identity: an entry is matched by the state it answers.",
    ),
    e(
        CheckPhases,
        0,
        "Check local phases",
        "Is any neighbour behind this cell? If so it sleeps; if not it updates. That is all it takes for cells to update in any order and still agree. Badges read phase.step.",
    ),
    e(
        Update,
        0,
        "Cell update",
        "One update, a step per notch. Update the packets in the region; cache those that ended here; publish new feedback; update the fields. Each step reads only what neighbours have published.",
    ),
    e(
        Field,
        0,
        "Field",
        "The terrain. A gradient: a value at an origin, and how steeply it changes from there. It has no reach of its own. Packets can't perceive the universe; fields can, and cells tell packets what their fields say. A cell can have any number of them.",
    ),
    e(
        Modes,
        1,
        "Modes",
        "How a field reads at a point. Uniform: the same everywhere. Radial: falls with distance, through 0 and on below. Linear: rises one way. 2d: two values at once. The dots are readings; none of them ends at the edge of the picture.",
    ),
    e(
        BoundaryField,
        1,
        "Boundary",
        "Linear. It grows where a neighbour is missing and rises to 1 at the play field's edge. That is a hard constraint: a packet only considers places inside it.",
    ),
    e(PositionField, 1, "Position", "2d. Two values say exactly where a point is, relative to the cell."),
    e(
        GravityField,
        1,
        "Gravity",
        "Linear, rising upward, the same on every cell. A packet counts it once, however many cells signal it.",
    ),
    e(
        DensityField,
        1,
        "Density",
        "Radial. Its value is the sum of the masses in the region; its origin is their center of mass (the cross), which stays within the region. From there it is a plain gradient: the tags read it at growing distances, through 0 and on below.",
    ),
    e(
        LocalDensity,
        0,
        "Local density",
        "At any point, the density fields of the three cells nearest it, averaged. The ring is the point being read; each line is what one cell's field says there. Where a field has fallen below 0 it counts as 0.",
    ),
    e(
        Feedback,
        0,
        "Feedback",
        "A packet navigates the universe but can't perceive it. The cells around it tell it everything it needs, by their fields. The ring is where that sends it.",
    ),
    e(Packet_, 0, "Packet", "The physics bodies. Loose packages of state that move between fields."),
    e(PacketPosition, 1, "Position", "Anywhere, not just on a cell. Its locale is the three cells around it."),
    e(PacketPhase, 1, "Phase", "A packet is updated by the cell caching it, so its phase follows that cell's."),
    e(
        Velocity,
        1,
        "Velocity",
        "A vector: magnitude and directionality. It carries over from phase to phase, and whatever draws the packet adds to it. Drawn twice as long.",
    ),
    e(
        Intention,
        1,
        "Intention",
        "Where the packet is drawn: the place with the least loss, as its cells last told it.",
    ),
    e(
        Colour,
        1,
        "Color",
        "Simple, for telling packets apart. In this zoo yellow has mass 1, cyan 2, green 3, pink 4 and violet 5. No rule reads the color.",
    ),
    e(
        Mass,
        1,
        "Matter: mass",
        "Matter is nothing but mass. A packet's mass is what it adds to its cell's density field, and how much being lower counts for it.",
    ),
];

pub fn entry(item: Item) -> &'static Entry {
    MENU.iter().find(|e| e.item == item).expect("every item is on the menu")
}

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
}

const PHASES: [&str; 3] = ["phase - 1", "phase", "phase + 1"];
/// How fast a play field runs, in phases per second, and how long until it starts over.
pub const RATE: f32 = 60.0;
pub const SECONDS: f32 = 8.0;

pub fn is_subject(p: &Packet) -> bool {
    p.colour & MARK != 0
}

fn packet(mass: f32, x: f32, y: f32) -> Packet {
    let colour = match mass {
        PINK => PINK_INK,
        CYAN => CYAN_INK,
        GREEN => GREEN_INK,
        VIOLET => VIOLET_INK,
        _ => YELLOW_INK,
    };
    Packet::new(mass, Pos::new(x, y), colour)
}

fn subject(mass: f32, x: f32, y: f32) -> Packet {
    let p = packet(mass, x, y);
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

/// Play fields side by side, each a column of `rows` cells: set starts that run for a while.
fn play(rows: usize, starts: &[(&'static str, Vec<Packet>)]) -> Stage {
    let physics = Physics::of(Space::column(rows));
    let n = (RATE * SECONDS) as usize;
    let apart = 1.9;
    let pane = |(k, (caption, packets)): (usize, &(&'static str, Vec<Packet>))| Pane {
        frames: run(physics, packets, n),
        offset: Pos::new(k as f32 * apart, 0.0),
        caption,
    };
    let panes: Vec<Pane> = starts.iter().enumerate().map(pane).collect();
    let most = Pos::new((starts.len() - 1) as f32 * apart + 0.7, rows as f32 - 0.4);
    let least = Pos::new(-0.7, if starts[0].0.is_empty() { -0.6 } else { -0.75 });
    Stage { panes, notches: vec![""; n], live: true, opens: 0, least, most, cell: 1 }
}

/// Packets of these masses one above the other, spaced apart, from the top of a column.
fn stacked(masses: &[f32]) -> Vec<Packet> {
    masses.iter().enumerate().map(|(k, &m)| packet(m, 0.0, 0.9 * k as f32)).collect()
}

/// The hypothetical: three cells, one above the other, with one yellow, two cyan and one pink, from
/// two starts side by side.
fn hypothetical(marked: bool) -> Stage {
    let pink = if marked { subject } else { packet };
    let low = [packet(YELLOW, -0.1, 0.2), packet(CYAN, -0.2, 0.9), packet(CYAN, 0.2, 1.0), pink(PINK, 0.05, 2.1)];
    let high = [packet(YELLOW, -0.1, 0.2), packet(CYAN, -0.2, 2.1), packet(CYAN, 0.2, 2.2), pink(PINK, 0.05, 1.0)];
    play(3, &[("pink starts lowest", low.to_vec()), ("cyan starts lowest", high.to_vec())])
}

fn stage(physics: Physics, packets: &[Packet], cell: usize) -> Stage {
    let (least, most) = physics.space.bounds();
    let pane = Pane { frames: run(physics, packets, PHASES.len()), offset: Pos::default(), caption: "" };
    Stage { panes: vec![pane], notches: PHASES.to_vec(), live: false, opens: 1, least, most, cell }
}

/// A few packets, the subject among them, at a faster pace than ships so that a phase shows.
fn everyday() -> (Physics, Vec<Packet>) {
    let packets = vec![
        subject(PINK, 1.75, 1.45),
        packet(CYAN, 2.3, 2.0),
        packet(YELLOW, 1.65, 2.05),
        packet(PINK, 0.6, 0.5),
        packet(CYAN, 3.2, 0.7),
        packet(YELLOW, 0.7, 2.5),
        packet(CYAN, 3.4, 2.5),
    ];
    (brisk(5, 4), packets)
}

fn brisk(columns: usize, rows: usize) -> Physics {
    Physics { pace: 0.9, ..Physics::new(columns, rows) }
}

pub fn build(item: Item) -> Stage {
    let middle = |p: &Physics, r, c| p.space.at(r, c).expect("on the field");
    match item {
        Hypothetical => hypothetical(false),
        Loss => hypothetical(true),
        One => play(7, &[("", stacked(&[CYAN]))]),
        ManyColors => play(7, &[("", stacked(&[PINK, YELLOW, VIOLET, CYAN, GREEN]))]),
        TwoColors => play(7, &[("", stacked(&[PINK, CYAN, PINK, CYAN, PINK, CYAN]))]),
        Lattice_ => {
            // Drawn from `Lattice` alone: the universe behind it is empty.
            let mut s = stage(brisk(3, 3), &[], 4);
            let gap = Lattice::Offset.spot(0, 4).x;
            (s.least, s.most) = (Pos::new(-0.7, -0.9), Pos::new(gap + 3.2, 2.7));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        Modes => {
            let mut s = stage(brisk(3, 3), &[], 4);
            (s.least, s.most) = (Pos::new(-1.5, -1.9), Pos::new(4.3, 4.6));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        // Far enough apart that no packet is in another's density.
        Gravity => {
            let packets = [packet(YELLOW, 0.8, 0.2), subject(CYAN, 3.8, 0.2), packet(PINK, 6.8, 0.2)];
            stage(brisk(8, 4), &packets, 0)
        }
        CellFields | BoundaryField => {
            let (p, packets) = everyday();
            stage(p, &packets, middle(&p, 1, 0))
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
        DensityField | Field => {
            let p = brisk(5, 4);
            let i = middle(&p, 1, 2);
            let c = p.space.spot(i);
            let packets = [
                subject(PINK, c.x - 0.3, c.y + 0.1),
                packet(CYAN, c.x + 0.25, c.y - 0.2),
                packet(YELLOW, c.x + 0.1, c.y + 0.3),
                packet(YELLOW, c.x - 1.2, c.y + 0.2),
            ];
            stage(p, &packets, i)
        }
        LocalDensity => {
            let p = brisk(5, 4);
            let packets = [
                subject(YELLOW, 1.95, 1.2),
                packet(PINK, 1.4, 0.8),
                packet(CYAN, 1.7, 1.0),
                packet(YELLOW, 2.6, 0.95),
                packet(CYAN, 2.1, 1.85),
            ];
            stage(p, &packets, middle(&p, 1, 1))
        }
        _ => {
            let (p, packets) = everyday();
            stage(p, &packets, middle(&p, 2, 2))
        }
    }
}
