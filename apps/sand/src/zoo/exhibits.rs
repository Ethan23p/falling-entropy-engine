//! What the zoo holds: every concept on the v4 board, in its order, and the small universe each one
//! is shown in. The universes are `v4`'s own, run by its own update; an exhibit only chooses where
//! packets start, and which constants are turned on.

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
    Momentum,
    Floorless,
    Slant,
    Regions,
    Value,
    Origin,
    Local,
    Pull,
    Intend,
    Walls,
    Dense,
    ByMass,
    Passing,
    PassingFew,
    Drag,
    Friction,
    Contentment,
    Pit,
    PassingPit,
    VioletPit,
    One,
    ManyColors,
    TwoColors,
    Hypothetical,
    Physics_,
    Lattice_,
    Shape,
    Vacuum,
    Cell,
    CellPosition,
    CellPhase,
    CellFields,
    CellCached,
    CellFeedback,
    CheckPhases,
    Update,
    Modes,
    PositionField,
    Packet_,
    PacketPosition,
    PacketPhase,
    Colour,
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
        Momentum,
        0,
        "Momentum",
        "Momentum, travel and changes in velocity convert into one another. Going down gains momentum, going up gives it back. If something is in the way, momentum converts into a change of direction, and then into movement, or into a change of direction and no movement: that is rest. Height + momentum + spent on travel + spent on changing velocity always adds up to the same, and the blue ends level with the packet. At rest, gravity turns its velocity down and the boundary turns it back up, every phase.",
    ),
    e(
        Floorless,
        1,
        "Resting, then the floor goes",
        "One packet comes to rest on a surface. Even at rest it means to go down, each phase. At 4.5 seconds the surface is gone. Ideal: it falls at once.",
    ),
    e(
        Slant,
        1,
        "A slanted surface",
        "The same formula, off a surface at an angle. The surface refuses only the part of the movement heading into it (red), and turns that part around. The rest is travel along it. Ideal: it hops lower and lower, runs downhill, and comes to rest at the bottom.",
    ),
    e(
        Regions,
        0,
        "Cells and their regions",
        "Each hexagon is a cell's region. A cell holds the packets inside it, and lights up while it does. Each cell reads only its neighbors and itself, and caches the packets that are in its own region.",
    ),
    e(
        Value,
        0,
        "Density: the value",
        "Each cell adds up the mass of the packets in its region. That sum is its density field's value, the number at the top of the cell.",
    ),
    e(
        Origin,
        0,
        "Density: the origin",
        "The field is centered on the packets' center of mass (the cross), so it follows them around inside the region. It is strongest there and fades to 0 one cell separation away.",
    ),
    e(
        Local,
        0,
        "Local density",
        "At any point, take the fields of the three nearest cells and average them. The lines show what each cell says at the outlined packet.",
    ),
    e(
        Pull,
        0,
        "Gravity",
        "One value and one direction, the same in every cell (the small arrows). A packet hears it from three cells and counts it once. Every mass falls the same.",
    ),
    e(
        Intend,
        0,
        "Intention",
        "A packet means to go where its velocity takes it, plus half of what its cells just pushed it with, since that builds up over the way. If nothing is in the way, its momentum converts into that movement. The ring is where it means to be, drawn ten times as far so it shows.",
    ),
    e(
        Walls,
        0,
        "Hard constraint: the boundary",
        "A cell is missing a neighbor on some sides, and each of those sides is a wall. The cell answers with the point where it starts to constrain (the red line) and which way is in. The packet stops there and deflects.",
    ),
    e(
        Dense,
        0,
        "Hard constraint: density",
        "Packets never touch each other. Yellow meets the density field that the pink packets make. Where it gets too dense for yellow (hatched), yellow is truncated there and deflects toward less dense space.",
    ),
    e(
        ByMass,
        0,
        "Too dense depends on mass",
        "The heavier a packet, the denser the space it can move into. On top, yellow (mass 1) deflects off cyan. Below, violet (mass 5) goes straight through the same cyan.",
    ),
    e(
        Passing,
        0,
        "Passing momentum on",
        "A packet bounces off a field and publishes what it left there (red). The field's cell puts that in its feedback to the packets making the field, and they take it up one phase later (green). The heavier a field is, the less it moves when something bounces off it. Ideal: of two alike, one stops and the other goes on. Yellow bounces back off pink and sets it drifting. The field takes in exactly the momentum the packet gave up.",
    ),
    e(
        PassingFew,
        1,
        "Into a few",
        "The same, into a cell with three packets. The cell shares what was left with it by mass, so all three move as one, and the field with them. Ideal: they drift on together, and the first packet bounces back.",
    ),
    e(
        Drag,
        0,
        "Drag",
        "The efficiency of movement. Moving costs a little of a packet's momentum: the lower packet has drag, the upper one doesn't. Stronger here than in the full scenes.",
    ),
    e(
        Friction,
        0,
        "Friction",
        "The efficiency of transfer. Changing a velocity costs momentum, which goes into free-flowing energy, like heat: next to nothing for a small change, the most for turning around. The lower packet pays for it, the upper one doesn't.",
    ),
    e(
        Contentment,
        0,
        "Contentment",
        "A dead zone around standing still. Drag slows both packets, and once one is slow enough, its velocity reverts to zero. The heavier the packet, the wider its dead zone.",
    ),
    e(
        Pit,
        0,
        "All together",
        "Every principle above at once, and nothing else: 25 packets of five masses, let go over a field of cells. Its numbers are my placeholders, listed under Physics. Ideal: like a ball pit which is restless and self-organizes, until every ball is settled.",
    ),
    e(
        PassingPit,
        1,
        "All, passing momentum on",
        "The same start as All together, with fields passing on what bounces off them. Compare the two. Each packet bounces by itself and the field alone, the same however many others do, and the field takes in the sum. No momentum is made or lost on the way. Ideal: it settles, and the masses find their own heights.",
    ),
    e(
        VioletPit,
        1,
        "All together, all violet",
        "The same 25 starting places as All together, with every packet violet, mass 5. With no difference in mass there is nothing to sort: what shows is how packets that are all alike share the space. Ideal: they come to rest spread out, each with room of its own. For now they rest in the bottom two rows, and some end up almost on top of each other.",
    ),
    e(
        One,
        1,
        "One packet",
        "Everything, for one packet in a column. Ideal: it falls, bounces lower each time, and comes to rest on the floor.",
    ),
    e(
        ManyColors,
        1,
        "A column of five colors",
        "Everything, for five masses in a column. Ideal: each finds its place by its mass and has space of its own, and all come to rest.",
    ),
    e(
        TwoColors,
        1,
        "A column of two colors",
        "Everything, for alternating pink (mass 4) and cyan (mass 2). Ideal: pink gathers below and cyan above, spaced out within each group, and all come to rest.",
    ),
    e(
        Hypothetical,
        1,
        "Three cells, four packets",
        "The hypothetical from your notes. Ideal: pink ends in the bottom cell, both cyan in the middle and yellow on top, whichever starts lowest.",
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
    e(
        Shape,
        1,
        "Shape",
        "The play field: every cell there is. Its edge is each side of a cell where a neighbour is missing.",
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
    e(
        CellPosition,
        1,
        "Position",
        "Constant. Where the cell sits on the lattice. It is known when the universe is laid out and drawn; the cell itself never uses it. It measures everything from its own center.",
    ),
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
        "The packets in the cell's region. Every cell reads what its neighbours publish and caches what is in its own region: each packet is always held by exactly one cell.",
    ),
    e(
        CellFeedback,
        1,
        "Published feedback",
        "What the cell tells each packet around it, including those a neighbour caches: what is in its way, and what pulls on it. Packets have no identity: an entry is matched by the state it answers.",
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
        "One update, a step per notch. Update the cached packets and publish them; cache those that are now in the region; publish new feedback, with what bounced off the cell's field; update the fields. Each step reads only what neighbours have published.",
    ),
    e(
        Modes,
        1,
        "Modes",
        "How a field reads at a point. Uniform: the same everywhere. Radial: falls with distance, through 0 and on below. Linear: rises one way. 2d: two values at once. The dots are readings; none of them ends at the edge of the picture.",
    ),
    e(
        PositionField,
        1,
        "Position",
        "2d. Two values say exactly where a point is, relative to the cell. A packet's position is this reading, from the cell caching it, so no cell knows where on the play field anything is.",
    ),
    e(Packet_, 0, "Packet", "The physics bodies. Loose packages of state that move between fields."),
    e(
        PacketPosition,
        1,
        "Position",
        "Anywhere, not just on a cell. It is what the position field of the cell caching it reads there. Its locale is the three cells around it.",
    ),
    e(PacketPhase, 1, "Phase", "A packet is updated by the cell caching it, so its phase follows that cell's."),
    e(
        Colour,
        1,
        "Color",
        "Simple, for telling packets apart. In this zoo yellow has mass 1, cyan 2, green 3, pink 4 and violet 5. No rule reads the color.",
    ),
];

/// Where an experiment comes from in Ethan's own words.
pub fn source(item: Item) -> Option<&'static str> {
    let text = match item {
        Momentum | Floorless | Slant => "your messages here, Dec 27",
        Regions => "board, a cell's live state: cached packets",
        Value => "board, local density: sum of each packets' mass",
        Origin => "board, local density: find center of mass (origin)",
        Local => "your note on density, Dec 22",
        Pull => "your message here, Dec 26",
        Intend => "Logseq, How does packet movement work?",
        Walls => "board, How do hard constraints work?",
        Dense => "Logseq, How does density stand in for collisions?",
        ByMass => "board, local density: its physical limit",
        Drag => "board, constants: burn, drag",
        Friction => "board, constants: burn, friction",
        Contentment => "board, velocity: contentment",
        Passing | PassingFew | PassingPit => "your message here, Dec 27: I just bounced off of you",
        VioletPit => "your message here, Dec 27: a bunch of packets of 5",
        Pit => "board: like a ball pit which is restless and self-organizes",
        Hypothetical => "Logseq, What happens when two packets hit each other?",
        One | ManyColors | TwoColors => "your message here, Dec 27",
        _ => return None,
    };
    Some(text)
}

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

/// Columns of `rows` cells side by side, with set starts, running everything.
fn columns(rows: usize, starts: &[(&'static str, Vec<Packet>)]) -> Stage {
    let physics = Physics::of(Space::column(rows));
    let apart = 1.9;
    let pane = |(k, (caption, packets)): (usize, &(&'static str, Vec<Packet>))| Pane {
        frames: run(physics, packets, PLAYED),
        offset: Pos::new(k as f32 * apart, 0.0),
        caption,
    };
    let panes: Vec<Pane> = starts.iter().enumerate().map(pane).collect();
    let most = Pos::new((starts.len() - 1) as f32 * apart + 0.7, rows as f32 - 0.4);
    let least = Pos::new(-0.7, if starts[0].0.is_empty() { -0.6 } else { -0.75 });
    Stage { panes, notches: vec![""; PLAYED], live: true, opens: 0, least, most, cell: 0 }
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

/// Packets of these masses one above the other, spaced apart, from the top of a column.
fn stacked(masses: &[f32]) -> Vec<Packet> {
    masses.iter().enumerate().map(|(k, &m)| packet(m, 0.0, 0.9 * k as f32)).collect()
}

/// The hypothetical: three cells, one above the other, with one yellow, two cyan and one pink, from
/// two starts side by side.
fn hypothetical() -> Stage {
    let low = [packet(YELLOW, -0.1, 0.2), packet(CYAN, -0.2, 0.9), packet(CYAN, 0.2, 1.0), packet(PINK, 0.05, 2.1)];
    let high = [packet(YELLOW, -0.1, 0.2), packet(CYAN, -0.2, 2.1), packet(CYAN, 0.2, 2.2), packet(PINK, 0.05, 1.0)];
    columns(3, &[("pink starts lowest", low.to_vec()), ("cyan starts lowest", high.to_vec())])
}

/// All five masses, out of order.
const MIXED: [f32; 5] = [PINK, YELLOW, VIOLET, CYAN, GREEN];

/// 25 packets of these masses over a field of cells, in rows, for the whole model to deal with.
fn pit(masses: [f32; 5], transfer: bool) -> Stage {
    let place = |k: usize| {
        let (row, column) = (k / 5, k % 5);
        let lean = 0.13 * (row % 2) as f32;
        packet(masses[(k * 3) % 5], 0.55 + column as f32 + lean, -0.2 + 0.5 * row as f32)
    };
    play(Physics::new(6, 6).with(|c| c.transfer = transfer), &(0..25).map(place).collect::<Vec<_>>())
}

fn stage(physics: Physics, packets: &[Packet], cell: usize) -> Stage {
    let (least, most) = physics.space.extent();
    let pane = Pane { frames: run(physics, packets, PHASES.len()), offset: Pos::default(), caption: "" };
    Stage { panes: vec![pane], notches: PHASES.to_vec(), live: false, opens: 1, least, most, cell }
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

pub fn build(item: Item) -> Stage {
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
        Regions | Value | Origin => {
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
        Pit => pit(MIXED, false),
        PassingPit => pit(MIXED, true),
        VioletPit => pit([VIOLET; 5], false),
        Momentum => {
            // Room for its energy on the right, and its velocity under that.
            let s = columns(4, &[("", stacked(&[CYAN]))]);
            let physics = s.panes[0].frames[0].physics.with(|c| c.contentment = 0.0);
            let packets = [mark(packet(CYAN, 0.0, 0.0))];
            let panes = vec![Pane { frames: run(physics, &packets, PLAYED), offset: Pos::default(), caption: "" }];
            Stage { panes, most: Pos::new(4.7, s.most.y + 1.6), ..s }
        }
        Floorless => {
            let mut s = columns(6, &[("", stacked(&[CYAN]))]);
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
        One => columns(7, &[("", stacked(&[CYAN]))]),
        ManyColors => columns(7, &[("", stacked(&[PINK, YELLOW, VIOLET, CYAN, GREEN]))]),
        TwoColors => columns(7, &[("", stacked(&[PINK, CYAN, PINK, CYAN, PINK, CYAN]))]),
        Hypothetical => hypothetical(),
        Lattice_ => {
            // Drawn from `Lattice` alone: the universe behind it is empty.
            let mut s = stage(still(3, 3), &[], 4);
            let gap = Lattice::Offset.spot(0, 4).x;
            (s.least, s.most) = (Pos::new(-0.7, -0.9), Pos::new(gap + 3.2, 2.7));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        Modes => {
            let mut s = stage(still(3, 3), &[], 4);
            (s.least, s.most) = (Pos::new(-1.5, -1.9), Pos::new(4.3, 4.6));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        CellFields => {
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
        _ => {
            let (p, packets) = everyday();
            stage(p, &packets, middle(&p, 2, 2))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The captions say so.
    #[test]
    fn exhibits_yellow_turns_back_and_violet_passes_through() {
        let stage = build(Item::ByMass);
        let end = |pane: &Pane, k: usize| pane.frames[k].packets().find(is_subject).unwrap();
        assert!((0..PLAYED).all(|k| end(&stage.panes[0], k).position.x < 3.0));
        let passed = end(&stage.panes[1], 300);
        assert!(passed.position.x > 4.0 && passed.velocity().x > 0.0 && passed.velocity().y == 0.0, "{passed:?}");
    }

    #[test]
    fn exhibits_the_packet_rests_until_the_floor_goes_and_falls_at_once() {
        let stage = build(Item::Floorless);
        let y = |k: usize| stage.panes[0].frames[k].packets().next().unwrap().position.y;
        assert!((GOES - 60..=GOES).all(|k| (y(k) - 2.2).abs() < 1e-3), "{}", y(GOES));
        assert!((GOES..GOES + 40).all(|k| y(k + 1) > y(k)) && y(GOES + 40) > 4.0, "{}", y(GOES + 40));
    }

    /// Of two alike, one stops and the other goes on.
    #[test]
    fn exhibits_a_packet_passes_its_motion_on() {
        let stage = build(Item::Passing);
        let now: Vec<Packet> = stage.panes[0].frames[180].packets().collect();
        let speed = |subject: bool| now.iter().find(|p| is_subject(p) == subject).unwrap().velocity().x;
        assert!(speed(true).abs() < 1e-5 && (speed(false) - 0.018).abs() < 1e-5, "{now:?}");
    }

    /// Most of the time some cell holds two, so that the sum and the center of mass show.
    #[test]
    fn exhibits_density_shows_cells_with_more_than_one_packet() {
        let stage = build(Item::Value);
        let shared = stage.panes[0].frames.iter().filter(|u| u.cells.iter().any(|c| c.cached.len() > 1)).count();
        assert!(shared * 3 > PLAYED, "{shared} of {PLAYED}");
    }
}
