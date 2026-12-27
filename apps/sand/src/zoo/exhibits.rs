//! What the zoo holds: every concept on the v4 board, in its order, and the small universe each one
//! is shown in. The universes are `v4`'s own, run by its own update; an exhibit only chooses where
//! packets start, and sometimes a stronger constant, so that three phases are enough to see it.

use v4::{Lattice, Packet, Physics, Pos, STEPS, Universe};

use Item::*;

pub const SAND: f32 = 2.0;
pub const WATER: f32 = 1.0;
const AMBER: u32 = 0xe0a040;
const BLUE: u32 = 0x4a90e0;
/// The subject's colour is its matter's with this bit set. Packets have no identity, so the zoo
/// tells its subject apart the way anyone would: by colour.
const MARK: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Physics_,
    Lattice_,
    Shape,
    Gravity,
    Burn,
    Drag,
    Friction,
    Capacity,
    Size,
    Contentment,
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
    HardConstraint,
    Limit,
    Impulses,
    Easing,
    Pressed,
    Movement,
    Packet_,
    PacketPosition,
    PacketPhase,
    Velocity,
    Momentum,
    Intention,
    Energy,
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
        Physics_,
        0,
        "Physics",
        "The controller. Space and a handful of constants, the same for every cell, that hold still while everything else moves.",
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
        "Every packet is granted the same change of velocity each phase, whatever its mass, so sand and water fall side by side. Shown stronger than it ships.",
    ),
    e(
        Burn,
        1,
        "Burn",
        "Overall resistance. What a packet burns leaves its momentum and becomes its own free-flowing energy. Drag and friction are the two ways to burn. Shown stronger than it ships.",
    ),
    e(
        Drag,
        1,
        "Drag",
        "Burning by moving: a share of the velocity goes for the distance travelled. Same launch, without drag and with it. Shown stronger than it ships.",
    ),
    e(
        Friction,
        1,
        "Friction",
        "Burning by transfer: what comes back from an exchange is less than what went in, and heavier matter keeps less. Same bounce, without friction and with it.",
    ),
    e(
        Capacity,
        1,
        "Cell capacity",
        "The most packets a cell can cache. Past it, the extra packets are destroyed and counted, loudly. This cell holds 4 and 6 arrive.",
    ),
    e(
        Size,
        1,
        "Packet physical size",
        "How wide a packet is, in cell separations. It sets how many make a cell full: 4 at half a separation, 9 at a third.",
    ),
    e(
        Contentment,
        1,
        "Contentment level",
        "The dead zone in the middle of the joystick. A packet slower than this comes to rest, and its last momentum becomes a little energy. It grows with mass.",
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
        "The environment. The hexagon is its region, whose packets it caches. The circle is how far its fields are heard: one cell separation, so three cells reach every point.",
    ),
    e(CellPosition, 1, "Position", "Constant. Where the cell sits on the lattice; everything else about it is live."),
    e(CellPhase, 1, "Phase", "How many updates the cell has taken. Every cell counts its own."),
    e(
        CellFields,
        1,
        "Fields",
        "The fields coupled to this cell. Density follows its packets, gravity and position hold still, and a boundary field grows on each side where a neighbour is missing.",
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
        "One entry for each packet in the cell's field, including those a neighbour caches. Packets have no identity: an entry is matched by the state it answers.",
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
    e(Field, 0, "Field", "The terrain. A value, how steeply it changes, and the origin it spreads from."),
    e(
        Modes,
        1,
        "Modes",
        "How a field reads at a point. Uniform: the same everywhere. Radial: falls with distance, past 0 beyond its end. Linear: rises one way. 2d: two values at once. The dots are readings.",
    ),
    e(
        BoundaryField,
        1,
        "Boundary",
        "Linear. It grows where a neighbour is missing and rises to 1 at the play field's edge, where it starts to constrain.",
    ),
    e(PositionField, 1, "Position", "2d. Two values say exactly where a point is, relative to the cell."),
    e(GravityField, 1, "Gravity", "Linear, rising upward, the same on every cell. Packets are pulled down its slope."),
    e(
        DensityField,
        1,
        "Density",
        "Radial. Its value is the sum of the masses in the region; its origin is their center of mass (the cross). It ends one cell separation from there. An average of places in a region never leaves it, so neither does the origin.",
    ),
    e(
        LocalDensity,
        0,
        "Local density",
        "At any point, the density fields of the three cells nearest it, averaged. The ring is the point being read; each line is one cell's share.",
    ),
    e(
        Feedback,
        0,
        "Feedback",
        "The three cells around a packet each tell it two things: the first hard constraint on its trajectory, and the impulses their own fields impose.",
    ),
    e(
        HardConstraint,
        1,
        "Hard constraint",
        "Packets never hit packets. They meet a density field where it gets too dense for them (hatched). Each cell reports that point, and the direction from it toward the field's origin. The packet stops there, and deflects.",
    ),
    e(
        Limit,
        1,
        "Physical limit",
        "How dense is too dense depends on mass: the density of three cells packed full of the packet's own kind. Water can't climb into sand. Sand finds no limit in water, so it goes through.",
    ),
    e(
        Impulses,
        1,
        "Impulses",
        "Each cell imposes only what its own fields impose, so the packet can simply add them up. Gravity comes as three equal thirds. Shown stronger than it ships.",
    ),
    e(
        Easing,
        1,
        "Redistribution",
        "A packet already past its limit isn't stuck: it can always go down the gradient, and each density field eases it that way, gently. This is the soft side of a collision.",
    ),
    e(
        Pressed,
        1,
        "Passing it on",
        "What a packet presses into a density field isn't lost. The field's cell hands it, by mass, to the packets the field stands for. Momentum is conserved.",
    ),
    e(
        Movement,
        0,
        "Movement",
        "A packet's own part, a step per notch. It has its intention; it gathers feedback; it moves as far as the constraints allow; it takes up the rest as its next velocity and intention.",
    ),
    e(Packet_, 0, "Packet", "The physics bodies. Loose packages of state that move between fields."),
    e(PacketPosition, 1, "Position", "Anywhere, not just on a cell. Its locale is the three cells around it."),
    e(PacketPhase, 1, "Phase", "A packet is updated by the cell caching it, so its phase follows that cell's."),
    e(
        Velocity,
        1,
        "Velocity",
        "A vector, like a joystick: how far it is pushed is the magnitude, and which way is the directionality. The small disc in the middle is the dead zone of contentment.",
    ),
    e(
        Momentum,
        1,
        "Momentum",
        "Coupled to velocity by mass. At the same velocity, sand carries twice the momentum of water.",
    ),
    e(
        Intention,
        1,
        "Intention",
        "Where the packet means to be next phase, by all of its velocity. Cells answer it before the packet makes the move. A step ends in this cell's region or a neighbour's, never beyond.",
    ),
    e(
        Energy,
        1,
        "Energy",
        "Free-flowing, like heat. It is what the packet has burned; nothing uses it yet. Shown with a stronger burn than it ships.",
    ),
    e(Colour, 1, "Color", "Simple, for telling packets apart. No rule reads it."),
    e(Mass, 1, "Matter: mass", "Matter is nothing but mass. The same impulse moves water twice as fast as sand."),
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
    /// The notch it opens on.
    pub opens: usize,
    pub least: Pos,
    pub most: Pos,
    /// The cell the exhibit is about.
    pub cell: usize,
}

const PHASES: [&str; 3] = ["phase - 1", "phase", "phase + 1"];

pub fn is_subject(p: &Packet) -> bool {
    p.colour & MARK != 0
}

fn matter(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    let colour = if mass > 1.5 { AMBER } else { BLUE };
    Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), colour)
}

fn subject(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    let p = matter(mass, x, y, vx, vy);
    Packet { colour: p.colour | MARK, ..p }
}

/// `n` packets at rest, spread evenly around a cell's center.
fn packed(c: Pos, mass: f32, n: usize, reach: f32) -> impl Iterator<Item = Packet> {
    (0..n).map(move |k| {
        let a = (k as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
        matter(mass, c.x + a.cos() * reach, c.y + a.sin() * reach, 0.0, 0.0)
    })
}

fn run(physics: Physics, packets: &[Packet]) -> Vec<Universe> {
    let mut frames = vec![Universe::new(physics, packets)];
    for _ in 1..PHASES.len() {
        let mut next = frames.last().expect("a frame").clone();
        next.advance();
        frames.push(next);
    }
    frames
}

fn stage(physics: Physics, packets: &[Packet], cell: usize) -> Stage {
    let (least, most) = physics.space.bounds();
    let pane = Pane { frames: run(physics, packets), offset: Pos::default(), caption: "" };
    Stage { panes: vec![pane], notches: PHASES.to_vec(), opens: 1, least, most, cell }
}

/// The same packets under two physics, one above the other.
fn compare(a: (&'static str, Physics, &[Packet]), b: (&'static str, Physics, &[Packet])) -> Stage {
    let (least, most) = a.1.space.bounds();
    let down = Pos::new(0.0, most.y - least.y + 1.0);
    let first = Pane { frames: run(a.1, a.2), offset: Pos::default(), caption: a.0 };
    let second = Pane { frames: run(b.1, b.2), offset: down, caption: b.0 };
    Stage { panes: vec![first, second], notches: PHASES.to_vec(), opens: 1, least, most: most + down, cell: 0 }
}

/// A universe of `columns` by `rows` where nothing pulls or burns.
fn still(columns: usize, rows: usize) -> Physics {
    Physics { gravity: 0.0, burn: 0.0, ..Physics::new(columns, rows) }
}

/// A few packets of water and sand on the move, the subject among them.
fn everyday() -> (Physics, Vec<Packet>) {
    let packets = vec![
        subject(SAND, 1.75, 1.45, 0.32, 0.12),
        matter(WATER, 2.3, 2.0, -0.1, -0.05),
        matter(WATER, 1.65, 2.05, 0.05, 0.12),
        matter(SAND, 0.6, 0.5, 0.1, 0.2),
        matter(WATER, 3.2, 0.7, -0.2, 0.1),
        matter(WATER, 0.7, 2.5, 0.15, -0.1),
        matter(SAND, 3.4, 2.5, -0.12, 0.05),
    ];
    (Physics::new(5, 4), packets)
}

/// A packet of `mass`, `from` the left edge, heading into cells packed full of `into`.
fn meeting(from: f32, mass: f32, into: f32) -> (Physics, Vec<Packet>) {
    let physics = still(6, 3);
    let mut packets = vec![subject(mass, from, 0.95, 0.5, 0.0)];
    for i in 0..physics.space.len() {
        let c = physics.space.spot(i);
        if c.x > 2.6 && c.x < 5.2 {
            packets.extend(packed(c, into, 4, 0.25));
        }
    }
    (physics, packets)
}

pub fn build(item: Item) -> Stage {
    let middle = |p: &Physics, r, c| p.space.at(r, c).expect("on the field");
    match item {
        Lattice_ => {
            // Drawn from `Lattice` alone: the universe behind it is empty.
            let mut s = stage(still(3, 3), &[], 4);
            let gap = Lattice::Offset.spot(0, 4).x;
            (s.least, s.most) = (Pos::new(-0.7, -0.9), Pos::new(gap + 3.2, 2.7));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        Gravity => {
            let p = Physics { gravity: 0.25, burn: 0.0, ..Physics::new(4, 4) };
            stage(p, &[subject(SAND, 1.2, 0.3, 0.0, 0.0), matter(WATER, 2.3, 0.3, 0.0, 0.0)], 0)
        }
        Burn | Energy => {
            let p = Physics { burn: 0.6, drag: 1.0, ..still(4, 2) };
            stage(p, &[subject(SAND, 0.7, 0.45, 0.55, 0.0)], 0)
        }
        Drag => {
            let packets = [subject(SAND, 0.7, 0.45, 0.55, 0.0)];
            compare(
                ("no drag", still(4, 2), &packets),
                ("drag", Physics { burn: 0.6, drag: 1.0, ..still(4, 2) }, &packets),
            )
        }
        Friction => {
            let packets = [subject(SAND, 3.1, 0.45, 0.55, 0.0)];
            let rough = Physics { burn: Physics::new(4, 2).burn, drag: 0.0, ..still(4, 2) };
            compare(("no friction", still(4, 2), &packets), ("friction", rough, &packets))
        }
        Capacity => {
            let p = Physics { capacity: 4, ..still(4, 3) };
            let i = middle(&p, 1, 1);
            let c = p.space.spot(i);
            // Six on their way in at once, slower than density could stop.
            let packets: Vec<Packet> = packed(c, WATER, 6, 0.75)
                .map(|m| {
                    let v = (c - m.position) * 0.5;
                    matter(WATER, m.position.x, m.position.y, v.x, v.y)
                })
                .collect();
            stage(p, &packets, i)
        }
        Size => {
            let small = Physics { size: 1.0 / 3.0, ..still(3, 2) };
            let c = small.space.spot(1);
            let four: Vec<Packet> = packed(c, WATER, 4, 0.33).collect();
            let nine: Vec<Packet> = packed(c, WATER, 6, 0.38).chain(packed(c, WATER, 3, 0.17)).collect();
            let mut s =
                compare(("size 0.5: 4 fill a cell", still(3, 2), &four), ("size 0.33: 9 fill a cell", small, &nine));
            s.cell = 1;
            s
        }
        Contentment => {
            let p = Physics { contentment: 0.08, ..still(4, 2) };
            let (slow, fast) = ([subject(SAND, 1.4, 0.45, 0.13, 0.0)], [subject(SAND, 1.4, 0.45, 0.3, 0.0)]);
            compare(("inside the dead zone", p, &slow), ("outside it", p, &fast))
        }
        Vacuum => {
            let p = still(5, 4);
            stage(p, &[subject(SAND, 1.2, 1.7, 0.5, 0.0), matter(WATER, 3.4, 0.6, 0.0, 0.3)], 0)
        }
        CellFields | BoundaryField => {
            let (p, packets) = everyday();
            stage(p, &packets, middle(&p, 1, 0))
        }
        CheckPhases => {
            let p = still(5, 4);
            let i = middle(&p, 1, 2);
            let mut u = Universe::new(p, &everyday().1);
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
        Modes => {
            let mut s = stage(still(3, 3), &[], 4);
            (s.least, s.most) = (Pos::new(-1.5, -1.9), Pos::new(4.3, 4.6));
            s.notches.truncate(1);
            s.opens = 0;
            s
        }
        DensityField | Field => {
            let p = still(5, 4);
            let i = middle(&p, 1, 2);
            let c = p.space.spot(i);
            let packets = [
                subject(SAND, c.x - 0.3, c.y + 0.1, 0.1, -0.1),
                matter(WATER, c.x + 0.25, c.y - 0.2, 0.0, 0.12),
                matter(WATER, c.x + 0.1, c.y + 0.3, 0.3, 0.05),
                matter(WATER, c.x - 1.2, c.y + 0.2, 0.35, 0.0),
            ];
            stage(p, &packets, i)
        }
        LocalDensity => {
            let p = still(5, 4);
            let packets = [
                subject(WATER, 1.95, 1.2, 0.2, 0.05),
                matter(SAND, 1.4, 0.8, 0.0, 0.0),
                matter(WATER, 1.7, 1.0, 0.0, 0.05),
                matter(WATER, 2.6, 0.95, 0.0, 0.0),
                matter(SAND, 2.1, 1.85, 0.05, 0.0),
            ];
            stage(p, &packets, middle(&p, 1, 1))
        }
        HardConstraint => {
            let (p, packets) = meeting(2.1, WATER, SAND);
            stage(p, &packets, 0)
        }
        Feedback => {
            let (p, packets) = meeting(2.1, WATER, SAND);
            stage(Physics { gravity: 0.1, ..p }, &packets, 0)
        }
        Pressed => {
            // It is stopped on the way to the middle notch, where the field passes its push on.
            let (p, packets) = meeting(2.6, WATER, SAND);
            stage(p, &packets, 0)
        }
        Limit => {
            let (p, a) = meeting(2.1, WATER, SAND);
            let (_, b) = meeting(2.1, SAND, WATER);
            compare(("water into sand", p, &a), ("sand into water", p, &b))
        }
        Impulses => {
            let p = Physics { gravity: 0.2, burn: 0.0, ..Physics::new(4, 4) };
            stage(p, &[subject(SAND, 1.6, 1.0, 0.15, 0.0)], 0)
        }
        Easing => {
            let p = Physics { easing: 1.0, ..still(5, 4) };
            let i = middle(&p, 1, 2);
            let c = p.space.spot(i);
            let mut packets = vec![subject(WATER, c.x + 0.16, c.y - 0.05, 0.0, 0.0)];
            packets.extend(packed(c, WATER, 9, 0.3));
            Stage { opens: 0, ..stage(p, &packets, i) }
        }
        Movement => {
            let (p, packets) = meeting(2.1, WATER, SAND);
            let mut u = Universe::new(Physics { gravity: 0.1, ..p }, &packets);
            // Up to where the sand is in its way.
            u.advance();
            let mut next = u.clone();
            next.advance();
            let mut s = stage(p, &[], 0);
            s.panes[0].frames = vec![u.clone(), u.clone(), u, next];
            s.notches = vec!["intention", "feedback", "move", "new state"];
            s.opens = 0;
            s
        }
        Velocity => {
            let p = Physics { gravity: 0.12, ..still(5, 4) };
            stage(p, &[subject(SAND, 1.0, 1.3, 0.42, -0.2)], 0)
        }
        Momentum => stage(still(4, 3), &[subject(SAND, 0.8, 0.5, 0.35, 0.0), matter(WATER, 0.8, 1.3, 0.35, 0.0)], 0),
        Mass => {
            // One impulse, given to both.
            stage(
                still(4, 3),
                &[subject(SAND, 0.8, 0.5, 0.5 / SAND, 0.0), matter(WATER, 0.8, 1.3, 0.5 / WATER, 0.0)],
                0,
            )
        }
        _ => {
            let (p, packets) = everyday();
            stage(p, &packets, middle(&p, 2, 2))
        }
    }
}
