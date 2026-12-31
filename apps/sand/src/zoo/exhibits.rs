//! What the zoo holds: its exhibits, the views each one switches between, and the small universe
//! behind every view. The universes are `v4`'s own, run by its own update; an exhibit only chooses
//! where packets start, and which constants are turned on.

use v4::{Packet, Physics, Pos, STEPS, Space, Universe};

use crate::matter;
pub use crate::matter::{CYAN, GREEN, PINK, VIOLET, YELLOW};
use crate::scene;
use Item::*;

/// The subject's colour is its mass's with this bit set. Packets have no identity, so the zoo
/// tells its subject apart the way anyone would: by colour.
const MARK: u32 = 1;
/// The same for packets that were poured into others.
const POURED: u32 = 1 << 24;

/// Something to look at: one universe, and what is drawn over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    OneMask,
    OneCone,
    OneMove,
    Pool,
    Pour,
    IntoPool,
    Cradle,
    OneColumn,
    FiveColors,
    TwoColors,
    ThreeCells,
    Rest,
    Momentum,
    Resting,
    Floorless,
    Slant,
    LedgerOne,
    LedgerThree,
    LedgerPool,
    Intend,
    Drag,
    Friction,
    Regions,
    Density,
    Local,
    Pull,
    Walls,
    Straight,
    Slate,
    Dense,
    Everything,
    Easing,
    OneRegion,
    Natives,
    Tossed,
    OntoTwo,
    Beside,
    ToRest,
    Mask,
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
    /// What can be tuned about it.
    pub dials: &'static [Dial],
}

const fn v(item: Item, label: &'static str, note: &'static str, dials: &'static [Dial]) -> View {
    View { item, label, note, dials }
}

/// Something about an exhibit that can be tuned: what it sets, and the options, each with its value.
pub struct Dial {
    pub sets: Set,
    pub name: &'static str,
    pub options: &'static [(&'static str, f32)],
    /// The option it opens on.
    pub opens: usize,
}

/// What a dial sets: one of the constants, or how the exhibit starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Gravity,
    Drag,
    Friction,
    /// How far each static packet of slate is blurred, and how far apart they are, in cells.
    Blur,
    Spacing,
    /// The effect of mass on how much a packet burns.
    MassEffect,
    Dense,
    Transfer,
    /// Whether gravity grants a packet at rest its momentum, too.
    Standing,
    /// A packet's capacity to turn.
    Turn,
    /// How strongly packets in an over-dense cell lean toward less dense.
    Easing,
    /// Which way the packets start: 0 at rest, 1 toward the middle, 2 away from it, 3 every way.
    Start,
    /// Whether a packet's velocity follows the way it picked by what it senses.
    Follow,
    /// The set distance between natives, and how strongly they are nudged apart.
    Between,
    Nudge,
    /// The mass of the outlined packet, and of the others.
    Mass,
    Others,
    /// How fast the outlined packet starts, in cells per second.
    Speed,
    Count,
    Apart,
    /// Whether the momentum being passed on is drawn.
    Flow,
    /// How many packets a second a source drops, and how far to the sides of it.
    Rate,
    Wide,
    Floor,
    Size,
    /// What a packet comes to rest on: the floor, or other packets.
    Onto,
    /// How fast it plays, as a share of the usual.
    Pace,
    /// How many of the last phases an energy ledger adds up.
    Counts,
    /// Whether it holds still where packets overlap.
    Halt,
}

const fn d(sets: Set, name: &'static str, options: &'static [(&'static str, f32)], opens: usize) -> Dial {
    Dial { sets, name, options, opens }
}

/// What there is to set about a cell with too much in it, and about one packet's region in there.
const OVERFULL: &[Dial] = &[
    d(
        Set::Start,
        "packets start",
        &[("at rest", 0.0), ("heading in", 1.0), ("heading out", 2.0), ("every way", 3.0)],
        1,
    ),
    easing(2),
    d(Set::Follow, "velocity follows the way picked", &[("yes", 1.0), ("no", 0.0)], 0),
    d(Set::Mass, "mass of each", MASSES, 2),
    d(Set::Count, "packets", &[("6", 6.0), ("12", 12.0), ("24", 24.0)], 1),
    d(Set::Dense, "too dense above", &[("1", 1.0), ("2", 2.0), ("3", 3.0)], 2),
    GRAVITY,
    d(Set::Pace, "shown at", &[("a tenth of the speed", 0.1), ("a quarter", 0.25), ("full speed", 1.0)], 1),
];
const CLOSE: &[Dial] = &[
    d(
        Set::Start,
        "packets start",
        &[("at rest", 0.0), ("heading in", 1.0), ("heading out", 2.0), ("every way", 3.0)],
        0,
    ),
    easing(2),
    d(Set::Follow, "velocity follows the way picked", &[("yes", 1.0), ("no", 0.0)], 0),
    d(Set::Mass, "mass of each", MASSES, 2),
    d(Set::Count, "packets", &[("6", 6.0), ("12", 12.0), ("24", 24.0)], 1),
    d(Set::Dense, "too dense above", &[("1", 1.0), ("2", 2.0), ("3", 3.0)], 2),
    GRAVITY,
    d(Set::Pace, "shown at", &[("a fortieth of the speed", 0.025), ("a tenth", 0.1), ("a quarter", 0.25)], 0),
];

const SPREAD: &[Dial] = &[
    d(Set::Mass, "mass of each", &[("1", YELLOW), ("2", CYAN), ("3", GREEN), ("4", PINK)], 0),
    d(Set::Between, "set distance", &[("half", 0.5), ("as a full cell spreads", 1.0), ("half again", 1.5)], 1),
    d(Set::Nudge, "nudge", &[("very gentle", 0.1), ("gentle", 0.3), ("strong", 1.0)], 1),
    GRAVITY,
    d(Set::Pace, "shown at", &[("a tenth of the speed", 0.1), ("a quarter", 0.25), ("full speed", 1.0)], 1),
];

const GRAVITY: Dial = d(Set::Gravity, "gravity", &[("0.0017", 0.00165), ("0.0033", 0.0033), ("0.0066", 0.0066)], 1);
const DRAG: Dial = d(Set::Drag, "drag", &[("0", 0.0), ("0.005", 0.005), ("0.02", 0.02)], 1);
const FRICTION: Dial = d(Set::Friction, "friction", &[("0", 0.0), ("0.16", 0.16), ("0.4", 0.4)], 1);
const fn mass_effect(opens: usize) -> Dial {
    let options = &[("the same share", 0.0), ("a larger share", 1.0), ("far larger", 2.0)];
    d(Set::MassEffect, "of heavy packets, burn takes", options, opens)
}
/// A packet by itself makes a third of its mass where it is, so a limit under that is too low for it.
const LIMITS: &[(&str, f32)] = &[("1", 1.0), ("1.7", 5.0 / 3.0), ("2", 2.0), ("3", 3.0)];
const DENSE: Dial = d(Set::Dense, "too dense above", LIMITS, 1);
/// Low enough to turn a packet away before it is in the other's cell.
const SHALLOW: Dial = d(Set::Dense, "too dense above", LIMITS, 0);
const TURN: Dial = d(
    Set::Turn,
    "capacity to turn, cells per phase",
    &[("0, straight ahead", 0.0), ("0.01", 0.01), ("0.02", 0.02), ("0.04", 0.04)],
    2,
);
/// For the scenes with a cone.
const DENSER: Dial = d(Set::Dense, "too dense above", LIMITS, 3);
const TRANSFER: Dial = d(Set::Transfer, "passing momentum on", &[("on", 1.0), ("off", 0.0)], 0);
const FIRM: Dial = d(Set::Transfer, "passing momentum on", &[("on", 1.0), ("off", 0.0)], 1);
const MASSES: &[(&str, f32)] = &[("1", YELLOW), ("2", CYAN), ("3", GREEN), ("4", PINK), ("5", VIOLET)];
const fn mass(opens: usize) -> Dial {
    d(Set::Mass, "mass of the outlined packet", MASSES, opens)
}
const fn others(opens: usize) -> Dial {
    d(Set::Others, "mass of the others", MASSES, opens)
}
const fn speed(options: &'static [(&'static str, f32)]) -> Dial {
    d(Set::Speed, "coming in at, cells per second", options, 1)
}
const NO_FRICTION: Dial = d(Set::Friction, "friction", FRICTION.options, 0);
const COUNTS: Dial = d(Set::Counts, "adds up", &[("this phase", 1.0), ("half a second", 30.0), ("all so far", 1e6)], 1);
const THROWN: &[Dial] = &[COUNTS, mass(1), TURN, GRAVITY, DRAG, FRICTION];
const FALLS: &[Dial] = &[mass(1), TURN, GRAVITY, DRAG, FRICTION];
const ALONE: &[Dial] = &[TURN, GRAVITY, DRAG, FRICTION];
const fn easing(opens: usize) -> Dial {
    d(Set::Easing, "packets sense the density", &[("no", 0.0), ("a little", 1.0), ("yes", 4.0)], opens)
}
const HALT: Dial = d(Set::Halt, "when packets overlap", &[("say so", 0.0), ("stop there", 1.0)], 0);
const COLUMN: &[Dial] = &[HALT, TURN, DENSE, TRANSFER, GRAVITY, DRAG, FRICTION];

const WIDER: Dial = d(Set::Turn, TURN.name, &[("0.02", 0.02), ("0.05", 0.05), ("0.1", 0.1)], 1);
const PULLED: Dial = d(Set::Gravity, "gravity", &[("0.005", 0.005), ("0.01", 0.01), ("0.02", 0.02)], 1);
const PACE: Dial = d(Set::Pace, "phases a second", &[("1", 1.0), ("3", 3.0), ("8", 8.0), ("20", 20.0)], 2);
const LIMIT: Dial = d(Set::Dense, "too dense above", &[("1", 1.0), ("2", 2.0), ("3", 3.0)], 1);
const TOSSED: &[Dial] = &[
    d(Set::Speed, "tossed up at, cells per phase", &[("0.1", 0.1), ("0.15", 0.15), ("0.18", 0.18)], 1),
    mass(1),
    PULLED,
    WIDER,
    FRICTION,
    PACE,
];
const ONTO: &[Dial] = &[
    d(Set::Apart, "the two are apart by, in cells", &[("0.2", 0.2), ("0.5", 0.5), ("0.7", 0.7)], 1),
    others(3),
    mass(1),
    LIMIT,
    PULLED,
    WIDER,
    FRICTION,
    PACE,
];
const PAST: &[Dial] = &[
    d(Set::Apart, "falls", &[("right against it", 0.01), ("close beside it", 0.04), ("clear of it", 0.3)], 1),
    mass(1),
    PULLED,
    WIDER,
    FRICTION,
    PACE,
];
const RESTS: &[Dial] = &[
    d(Set::Onto, "comes to rest on", &[("the floor", 0.0), ("other packets", 1.0)], 0),
    mass(1),
    PULLED,
    WIDER,
    FRICTION,
    PACE,
];
const LAYERS: &[Dial] = &[others(3), LIMIT, PULLED, WIDER];

/// The options picked for a view's dials, in order.
pub struct Picked<'a> {
    pub dials: &'static [Dial],
    pub picks: &'a [usize],
}

impl Picked<'_> {
    /// What the dial for `sets` is on, if the view has one.
    fn find(&self, sets: Set) -> Option<f32> {
        let k = self.dials.iter().position(|d| d.sets == sets)?;
        Some(self.dials[k].options[self.picks[k]].1)
    }

    fn get(&self, sets: Set) -> f32 {
        self.find(sets).unwrap_or_else(|| panic!("no dial for {sets:?}"))
    }

    fn on(&self, sets: Set) -> bool {
        self.get(sets) != 0.0
    }

    /// The physics with every constant that there is a dial for set to what the dial says.
    fn tune(&self, physics: Physics) -> Physics {
        physics.with(|c| {
            let set = |to: &mut f32, sets| *to = self.find(sets).unwrap_or(*to);
            set(&mut c.gravity, Set::Gravity);
            set(&mut c.drag, Set::Drag);
            set(&mut c.friction, Set::Friction);
            set(&mut c.blur, Set::Blur);
            set(&mut c.mass_effect, Set::MassEffect);
            set(&mut c.dense, Set::Dense);
            set(&mut c.turn, Set::Turn);
            set(&mut c.easing, Set::Easing);
            set(&mut c.spacing, Set::Between);
            set(&mut c.nudge, Set::Nudge);
            c.follow = self.find(Set::Follow).map_or(c.follow, |on| on != 0.0);
            c.transfer = self.find(Set::Transfer).map_or(c.transfer, |on| on != 0.0);
            c.standing = self.find(Set::Standing).map_or(c.standing, |on| on != 0.0);
        })
    }
}

const fn e(heading: &'static str, name: &'static str, views: &'static [View]) -> Exhibit {
    Exhibit { heading, name, views }
}

/// The pictures of the conceptual model. The menu has them where they belong in it.
pub const CONCEPTS: &str = "The model";
const MANY: &str = "Many packets";
const ONE: &str = "One packet";
const FIELDS: &str = "Cells and fields";
const RUNS: &str = "How it runs";

pub const MENU: &[Exhibit] = &[
    e(
        CONCEPTS,
        "mask",
        &[v(
            OneMask,
            "",
            "One cell's mask, a value from 0 (dark, open) to 1 (white, solid) at every point. It is a pile of gradients, the three above: the floor's boundary, the density of its own packet and of the full cell to its right, and gravity, an impulse, which makes lower a little less dense than higher.",
            &[],
        )],
    ),
    e(
        CONCEPTS,
        "potentiality cone",
        &[v(
            OneCone,
            "",
            "Everywhere a packet could go next with the energy it has, as if nothing were around it. It is strongest along its heading (dashed) and fades the more of a turn it would be, to nothing where the packet couldn't afford to go. From top to bottom the packet has more energy: it can go everywhere it could with less, and farther.",
            &[],
        )],
    ),
    e(
        CONCEPTS,
        "packet movement",
        &[v(
            OneMove,
            "",
            "One phase of one packet. The mask is laid over its cone, which is cut off where the mask ends. It intends to go to the ring, encounters a full cell on the way (red), deflects, and ends up at the small dot. The arrow is where it is headed from there.",
            &[],
        )],
    ),
    e(
        MANY,
        "Pool",
        &[v(
            Pool,
            "",
            "Every rule at once. What to look for: do they all come to rest, and how do they share the space? A red ring marks packets that overlap.",
            &[
                d(Set::Mass, "packets", &[("five masses", 0.0), ("all mass 5", VIOLET)], 0),
                TURN,
                DENSER,
                easing(2),
                HALT,
                TRANSFER,
                d(Set::Apart, "start", &[("close", 0.5), ("spread out", 0.85)], 0),
                d(Set::Floor, "floor", &[("points", 0.0), ("flat", 1.0)], 0),
                d(Set::Size, "size", &[("25 packets", 0.0), ("150 packets", 1.0)], 0),
                GRAVITY,
                DRAG,
                FRICTION,
                mass_effect(0),
            ],
        )],
    ),
    e(
        MANY,
        "Energy ledger",
        &[
            v(
                LedgerOne,
                "one packet",
                "Where momentum comes from and what it converts into, right now. It is always one of three: movement, a change in velocity, or burn. The first two carry on into the next phase. Burn is gone for good. The strip below is the same from start to end.",
                THROWN,
            ),
            v(
                LedgerThree,
                "three in a column",
                "Falling is nearly all movement (orange). Landing and bouncing turn it into changes in velocity (red), and some of it burns (gray). At rest there is hardly any movement left: gravity grants, the packets push and are pushed back, and it burns.",
                &[
                    COUNTS,
                    d(Set::Others, "mass of each", MASSES, 4),
                    d(Set::Speed, "the top one starts at, cells per second", &[("0", 0.0), ("3", 3.0), ("9", 9.0)], 1),
                    d(Set::Standing, "at rest, gravity grants", &[("nothing", 0.0), ("as ever, on trial", 1.0)], 1),
                    DENSE,
                    TRANSFER,
                    d(Set::Pace, "shown at", &[("a quarter of the speed", 0.25), ("full speed", 1.0)], 1),
                ],
            ),
            v(
                LedgerPool,
                "a pool",
                "Every packet of a pool, added up. What to look for: a pool at rest has no orange left. One that keeps hopping stays orange, because its light packets hardly burn anything.",
                &[
                    COUNTS,
                    d(Set::Mass, "packets", &[("five masses", 0.0), ("all mass 1", YELLOW), ("all mass 5", VIOLET)], 0),
                    TURN,
                    TRANSFER,
                    d(Set::Apart, "start", &[("close", 0.5), ("spread out", 0.85)], 0),
                    d(Set::Floor, "floor", &[("points", 0.0), ("flat", 1.0)], 0),
                    d(Set::Size, "size", &[("25 packets", 0.0), ("150 packets", 1.0)], 0),
                    GRAVITY,
                    DRAG,
                    FRICTION,
                    mass_effect(0),
                ],
            ),
        ],
    ),
    e(
        MANY,
        "Pour",
        &[
            v(
                Pour,
                "into an empty field",
                "Packets drop from a source at the top, one after another, waiting while the spot is taken. What to look for: do they come to rest, and does the pile spread out? A red ring marks packets that overlap.",
                &[
                    d(Set::Mass, "packets", &[("five masses", 0.0), ("all mass 1", YELLOW), ("all mass 5", VIOLET)], 0),
                    d(
                        Set::Rate,
                        "packets a second",
                        &[("1", 1.0), ("2", 2.0), ("5", 5.0), ("10", 10.0), ("20", 20.0)],
                        2,
                    ),
                    d(Set::Wide, "source", &[("one point", 0.0), ("a little wide", 0.1), ("a cell wide", 0.5)], 1),
                    TURN,
                    DENSER,
                    HALT,
                    TRANSFER,
                    GRAVITY,
                    DRAG,
                    FRICTION,
                    mass_effect(0),
                ],
            ),
            v(
                IntoPool,
                "heavy into a light pool",
                "Heavy packets (outlined) drop into a narrow pool of light ones. What to look for: a stream of momentum from the heavy ones into the light ones, which find their way up the open sides, so that the heavy ones sink. With burn taking more of the heavy ones, they land with a thud and keep less to pass on. Green is momentum that cells passed on in the last third of a second: brighter for more, with an arrow for which way.",
                &[
                    d(Set::Mass, "mass of the poured packets", MASSES, 4),
                    d(Set::Others, "mass of the pool", MASSES, 0),
                    d(
                        Set::Friction,
                        "friction",
                        &[("0.003", 0.003), ("0.01", 0.01), ("0.04", 0.04), ("0.16", 0.16)],
                        0,
                    ),
                    mass_effect(2),
                    d(Set::Drag, "drag", &[("0", 0.0), ("0.0001", 0.0001), ("0.001", 0.001)], 1),
                    DENSE,
                    d(Set::Flow, "momentum passed on", &[("shown", 1.0), ("hidden", 0.0)], 0),
                    d(Set::Rate, "packets a second", &[("1.5", 1.5), ("2.5", 2.5), ("5", 5.0)], 1),
                    d(Set::Count, "packets poured", &[("5", 5.0), ("20", 20.0), ("40", 40.0)], 1),
                    TURN,
                    GRAVITY,
                ],
            ),
        ],
    ),
    e(
        MANY,
        "Newton's cradle",
        &[v(
            Cradle,
            "",
            "A row at rest on the floor, and one packet coming in. What to look for: does the push travel through the row, so that the last one leaves and the others stay? Red is what a packet leaves with a field, green is what that field's cell passes on.",
            &[
                others(4),
                mass(4),
                speed(&[("3", 3.0), ("6", 6.0), ("9", 9.0)]),
                TURN,
                DENSE,
                TRANSFER,
                d(Set::Count, "packets in the row", &[("1", 1.0), ("2", 2.0), ("4", 4.0), ("5", 5.0)], 2),
                d(Set::Apart, "apart, in cells", &[("0.5", 0.5), ("1", 1.0)], 1),
                d(Set::Gravity, "gravity", &[("0", 0.0), ("0.0033", 0.0033), ("0.0066", 0.0066)], 1),
                DRAG,
                FRICTION,
                mass_effect(0),
                d(Set::Pace, "shown at", &[("a quarter of the speed", 0.25), ("full speed", 1.0)], 0),
            ],
        )],
    ),
    e(
        MANY,
        "Column",
        &[
            v(
                OneColumn,
                "one packet",
                "Every rule, for one packet. It should bounce lower each time and come to rest.",
                ALONE,
            ),
            v(
                TwoColors,
                "two colors",
                "Pink (mass 4) and cyan (mass 2), taking turns. What to look for: do they come to rest, and how do they share the space?",
                COLUMN,
            ),
            v(
                FiveColors,
                "five colors",
                "All five masses, out of order. What to look for: where does each one come to rest?",
                COLUMN,
            ),
            v(
                ThreeCells,
                "three cells",
                "One pink, two cyan and one yellow, from two starts. The ideal is the same end from both: pink at the bottom, cyan in the middle, yellow on top.",
                COLUMN,
            ),
            v(
                Rest,
                "how three come to rest",
                "Three packets, the top one moving down a little faster. It lands, its push goes down to the floor and comes back up weaker, and they come to rest. The arrows are the weight each one leaves with what holds it up: its own, and what rests on it. While they fall, watch the middle one: it hangs in place for a moment as the top one comes near.",
                &[
                    d(Set::Others, "mass of each", MASSES, 4),
                    d(Set::Speed, "the top one starts at, cells per second", &[("0", 0.0), ("3", 3.0), ("9", 9.0)], 1),
                    DENSE,
                    d(Set::Standing, "at rest, gravity grants", &[("nothing", 0.0), ("as ever, on trial", 1.0)], 0),
                    TRANSFER,
                    GRAVITY,
                    d(Set::Pace, "shown at", &[("a quarter of the speed", 0.25), ("full speed", 1.0)], 0),
                ],
            ),
        ],
    ),
    e(
        ONE,
        "Momentum",
        &[
            v(
                Momentum,
                "level floor",
                "Falling gains momentum and rising gives it back. When something is in the way, momentum converts into a change of direction, with movement (a bounce) or without it (rest). The four colors always add up to the same height, and the blue ends level with the packet.",
                FALLS,
            ),
            v(
                Resting,
                "at rest, close up",
                "A packet at rest, a phase at a time, drawn 400 times as far as it moves. Gravity turns it down (blue) and it means to go down. The floor is in the way and pushes it back up (red). It converts that into a change of velocity and a hair of movement, and then gravity turns it down again.",
                FALLS,
            ),
            v(
                Floorless,
                "floor taken away",
                "At rest a packet still means to go down, again and again. So when the floor goes, at 4.5 seconds, it falls at once.",
                FALLS,
            ),
            v(
                Slant,
                "slanted floor",
                "A surface refuses only the part of the movement heading into it (red) and turns that part around. The rest is travel along it, so the packet hops and runs downhill.",
                FALLS,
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
            &[d(Set::Gravity, "gravity", &[("0", 0.0), ("0.0006", 0.0006), ("0.0012", 0.0012)], 1)],
        )],
    ),
    e(
        ONE,
        "Slowing down",
        &[
            v(
                Drag,
                "drag",
                "Travel costs a little momentum. The lower packet has drag, the upper one doesn't.",
                &[d(Set::Drag, "drag", &[("0.005", 0.005), ("0.012", 0.012), ("0.03", 0.03)], 1)],
            ),
            v(
                Friction,
                "friction",
                "Friction is a tax on momentum that is exchanged between a packet and what it meets, here the edge. The lower packet pays it at every bounce, the upper one doesn't. In between, both move on for free.",
                &[d(Set::Friction, "friction", &[("0.05", 0.05), ("0.16", 0.16), ("0.4", 0.4)], 1)],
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
            &[],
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
                &[mass(3)],
            ),
            v(
                Local,
                "at a packet",
                "The density at any point is the average of the three nearest cells' fields there. The lines show what each of them reads at the outlined packet.",
                &[mass(0)],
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
            &[d(Set::Gravity, "gravity", &[("0", 0.0), ("0.00033", 0.00033), ("0.00066", 0.00066)], 1)],
        )],
    ),
    e(
        FIELDS,
        "Boundary",
        &[v(
            Walls,
            "",
            "Every side of a cell with no neighbor is a wall. The packet stops where it meets one (the red line) and bounces off.",
            &[d(Set::Drag, "drag", DRAG.options, 0), d(Set::Friction, "friction", FRICTION.options, 0)],
        )],
    ),
    e(
        FIELDS,
        "Straight edges",
        &[v(
            Straight,
            "",
            "A straight edge at any angle is one more linear gradient in each cell near it, and reaches 1 where the solid starts. The field's four sides are one edge each. The slab is four: a place is in it where all of them are over 1. Packets bounce off at the slant the edge has, whatever the cells do.",
            &[d(Set::Drag, "drag", DRAG.options, 0), d(Set::Friction, "friction", FRICTION.options, 0)],
        )],
    ),
    e(
        FIELDS,
        "Slate",
        &[v(
            Slate,
            "",
            "Slate is packets that nothing moves (the small dots). Each makes its place fully dense, and that is blurred: it fades to nothing a little way off. What they make adds up, and packets bounce off where it is fully dense (shaded). It adds to the density of the packets, too. Set the spacing as wide as the blur and the slate gets holes.",
            &[
                d(Set::Blur, "blur, in cells", &[("0.125", 0.125), ("0.25", 0.25), ("0.5", 0.5), ("1", 1.0)], 1),
                d(Set::Spacing, "spacing, in cells", &[("0.125", 0.125), ("0.25", 0.25), ("0.5", 0.5), ("1", 1.0)], 0),
            ],
        )],
    ),
    e(
        FIELDS,
        "Too dense",
        &[
            v(
                Dense,
                "of packets",
                "Yellow meets the field that four pink packets make. Where that is too dense (hatched), it can't go farther in and turns away; the way out is always open. A packet reads the density as it is, with its own mass in it. How dense is too dense is the same for every packet, whatever its mass.",
                &[TURN, DENSE, mass(0), others(3), FIRM],
            ),
            v(
                Everything,
                "of everything",
                "One density decides every collision. The edges, the slab, the slate and the packets each add to it, fading out over a little way (green). Packets run into where it all comes to 1 (red), whatever it is made of: near the pink ones, slate or an edge reaches a little farther.",
                &[
                    DENSER,
                    d(Set::Blur, "blur, in cells", &[("0.125", 0.125), ("0.25", 0.25), ("0.5", 0.5), ("1", 1.0)], 2),
                    others(3),
                    TURN,
                ],
            ),
        ],
    ),
    e(
        FIELDS,
        "Over-dense cell",
        &[
            v(
                Easing,
                "the cell",
                "One cell on the ground starts with far more mass than it has room for. Red cells have too much. A cell has room for some natives: the packets closest to its center of mass, and the slowest. The rest are strays (ringed), and it directs them toward less dense (white arrow). The longer one has been a stray, the brighter its ring, and the sooner it goes. Switch the sense off to see packets halted by the density instead.",
                OVERFULL,
            ),
            v(
                OneRegion,
                "one packet's region",
                "The same cell, very slowly, with one packet up close. The lit area is its region: everywhere it could go next, brighter where a way is worth more. Ways are worth the most straight ahead, and where it gets less dense. The packet casts rays all around. Each ends where the packet can't afford to go farther, at something solid, or where it gets too dense. It picks one by chance (ringed), thicker rays being likelier. Watch the region change shape as the density around it does. Once it is somewhere with room it just goes ahead, and there is nothing to weigh.",
                CLOSE,
            ),
            v(
                Natives,
                "spreading natives",
                "One cell on the ground, filled to just what it has room for, so all of its packets are natives. They start close together. Below, two natives nearer than their set distance are nudged apart, very gently. The ring around a packet is its half of that distance, larger for a heavier one, so rings that overlap are too close. Above there is no nudge.",
                SPREAD,
            ),
        ],
    ),
    e(
        FIELDS,
        "Cone and mask",
        &[
            v(
                Tossed,
                "a toss",
                "A packet is tossed up, and gravity brings it down. Its cone is every way it could go next, brighter the likelier. Going up it slows, and its cone gets shorter and wider; coming down it gets long and narrow again. The thin outline is its cone without gravity. Near the top, where it is slow, gravity moves it most.",
                TOSSED,
            ),
            v(
                OntoTwo,
                "onto two in one cell",
                "Two packets rest in one cell, and a third falls between them. The cell has one density for both, strongest at the cross, their center of mass, where neither of them is. Where that is too dense (red) the mask ends, and the cone is cut short. You see as much density as the packet's cell reads: its own, and that of the cells next to it.",
                ONTO,
            ),
            v(
                Beside,
                "beside a cliff",
                "A packet is let go close beside a cliff, so one side of its cone is in the way and the other is open. When it picks a way on the blocked side it runs into the cliff, is turned away, and falls on. It doesn't lean away from the cliff: it only gets less far on that side.",
                PAST,
            ),
            v(
                ToRest,
                "coming to rest",
                "Every bounce leaves its cone shorter, and the close-up zooms in to follow. At rest it still picks a way every phase. Gravity makes down the likeliest, and it can't afford to go up. But the mask ends right where it is, so its whole cone is cut off and it goes nowhere.",
                RESTS,
            ),
            v(
                Mask,
                "layer by layer",
                "One moment, a layer per notch. A yellow packet falls faster than two others and is about to run into them. Its cone is where it could go. Gravity makes lower places cheaper. The hexagons are all its cell reads: itself and its neighbors. The two others are together in one of them, so its density centers on the cross between them. Where that is too dense (red) the mask is 0, and everywhere else 1. The packet picks a way and goes as far as the mask lets it.",
                LAYERS,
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
                "A packet leaves momentum with the field it bounces off (red). One phase later that field's cell passes it to the packets making the field (green). Two alike trade places: one stops, the other goes on. Shown at a fifth of the speed.",
                &[TURN, SHALLOW, NO_FRICTION],
            ),
            v(
                PassingFew,
                "into three",
                "The cell shares what was left with it by mass, so the three move off together, and the field with them.",
                &[TURN, SHALLOW, mass(1), others(1), NO_FRICTION],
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
                &[],
            ),
            v(
                CheckPhases,
                "its turn",
                "A cell sleeps while any neighbor is behind it, and updates once none is. So cells can update in any order and agree.",
                &[],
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
            &[],
        )],
    ),
];

/// The exhibit a view belongs to.
pub fn exhibit(item: Item) -> &'static Exhibit {
    MENU.iter().find(|e| e.views.iter().any(|v| v.item == item)).expect("every item is on the menu")
}

/// The view of an item.
pub fn view(item: Item) -> &'static View {
    exhibit(item).views.iter().find(|v| v.item == item).expect("every item has a view")
}

/// The options picked for a view's dials, in order.
pub type Picks = Vec<usize>;

/// What a view's dials open on.
pub fn opening(item: Item) -> Picks {
    view(item).dials.iter().map(|d| d.opens).collect()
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
    /// Whether the outlined packet is shown close up, too.
    pub close_up: bool,
    /// Whether it follows the outlined packet by what it reads: its cone and mask.
    pub follows: bool,
    /// The notch it opens on.
    pub opens: usize,
    pub least: Pos,
    pub most: Pos,
    /// The cell the exhibit is about.
    pub cell: usize,
    /// How fast a play field runs, in phases per second.
    pub rate: f32,
    /// Whether it holds still where packets overlap.
    pub halts: bool,
    /// The latest of a universe still being run, a few phases at a time.
    pub ahead: Option<Universe>,
    /// What drops packets into it as it runs.
    pub source: Option<Source>,
    /// Whether the momentum being passed on is drawn.
    pub flow: bool,
    /// How many of the last phases its energy ledger adds up.
    pub counts: usize,
    /// Where momentum came from and went, up to each frame, where an exhibit adds it up: for the packets
    /// already there, and for the poured ones.
    pub books: Vec<[Books; 2]>,
}

/// Momentum as an amount, added up over some packets and every phase so far.
#[derive(Clone, Copy, Default)]
pub struct Books {
    /// What gravity gave them.
    pub given: f32,
    /// What they got from bouncing off others' fields and being bounced off. Below zero where they gave.
    pub got: f32,
    /// What drag took, and what friction took.
    pub moving: f32,
    pub turning: f32,
}

impl Books {
    fn add(&mut self, p: &Packet) {
        let o = p.outcome;
        self.given += o.entered;
        self.got += o.exchanged;
        self.moving += o.moving;
        self.turning += o.turning;
    }
}

impl Stage {
    /// Runs what is still to be run, up to phase `n`.
    pub fn run_to(&mut self, n: usize) {
        let Some(u) = &mut self.ahead else { return };
        let frames = &mut self.panes[0].frames;
        let last = self.notches.len();
        while frames.len() <= n.min(last - 1) {
            if let Some(source) = &mut self.source {
                source.pour(u);
            }
            u.advance();
            frames.push(seen(u));
            if let Some(mut books) = self.books.last().copied() {
                u.packets().for_each(|p| books[was_poured(&p) as usize].add(&p));
                self.books.push(books);
            }
        }
        if frames.len() == last {
            self.ahead = None;
        }
    }
}

/// Where packets come from in a pour: they drop from one place, at a steady rate.
pub struct Source {
    masses: [f32; 5],
    at: Pos,
    wide: f32,
    /// Packets per phase.
    rate: f32,
    /// How much of the next packet is due, and how many there have been.
    due: f32,
    count: usize,
    /// How many there will be.
    most: usize,
}

impl Source {
    /// The next packet, once it is due and as soon as it isn't too dense there for one more.
    fn pour(&mut self, u: &mut Universe) {
        self.due = (self.due + self.rate).min(1.0);
        let aside = [0.0, 1.0, -1.0, 0.5, -0.5][self.count % 5] * self.wide;
        let at = self.at + Pos::new(aside, 0.0);
        if self.count == self.most || self.due < 1.0 || u.map().local_density(at) > u.physics.constants.dense {
            return;
        }
        // The more there are, the faster they come out, or they would be in one another's way.
        let p = thrown(self.masses[self.count * 3 % 5], at.x, at.y, 0.0, 0.9 * self.rate);
        u.pour(&Packet { colour: p.colour | POURED, ..p });
        (self.due, self.count) = (0.0, self.count + 1);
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
const SECONDS: f32 = 8.0;
const PLAYED: usize = (RATE * SECONDS) as usize;

pub fn is_subject(p: &Packet) -> bool {
    p.colour & MARK != 0
}

pub fn was_poured(p: &Packet) -> bool {
    p.colour & POURED != 0
}

fn packet(mass: f32, x: f32, y: f32) -> Packet {
    thrown(mass, x, y, 0.0, 0.0)
}

/// A packet on the move, by cells per phase.
fn thrown(mass: f32, x: f32, y: f32, vx: f32, vy: f32) -> Packet {
    matter::packet(mass, Pos::new(x, y), Pos::new(vx, vy))
}

/// This packet as the exhibit's subject.
fn mark(p: Packet) -> Packet {
    Packet { colour: p.colour | MARK, ..p }
}

/// The universe over `n` phases.
fn run(physics: Physics, packets: &[Packet], n: usize) -> Vec<Universe> {
    follow(Universe::new(physics, packets), n)
}

/// `u` and its next phases, `n` in all.
fn follow(u: Universe, n: usize) -> Vec<Universe> {
    let mut frames = vec![u];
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
    let mut u = Universe::new(physics, &[mark(start)]);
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

/// How far around the middle of the scene the layers are shown, in cells.
const LAYERS_NEAR: f32 = 0.95;
/// What the notches of a packet's mask add, in the order it is worked out.
pub const LAYER_NAMES: [&str; 6] = ["cone", "gravity", "density", "mask", "pick", "after"];

/// How many phases a packet gets to come to rest before it is looked at close up, and for how many.
const RESTED: usize = 1500;
const LOOKED_AT: usize = 24;

/// One packet at the top of a column of `rows` cells.
fn column(rows: usize, on: &Picked) -> Stage {
    let physics = on.tune(Physics::of(Space::column(rows))).with(|c| c.standing = true);
    let s = play(physics, &[mark(packet(on.get(Set::Mass), 0.0, 0.0))]);
    Stage { least: Pos::new(-0.7, -0.6), most: Pos::new(0.7, rows as f32 - 0.4), ..s }
}

/// Columns of `rows` cells side by side, each with its own start.
fn columns(rows: usize, starts: &[(&'static str, Vec<Packet>)], on: &Picked) -> Stage {
    let physics = on.tune(Physics::of(Space::column(rows)));
    let apart = 1.9;
    let pane = |(k, (caption, packets)): (usize, &(&'static str, Vec<Packet>))| Pane {
        frames: run(physics, packets, PLAYED),
        offset: Pos::new(k as f32 * apart, 0.0),
        caption,
    };
    let most = Pos::new((starts.len() - 1) as f32 * apart + 0.7, rows as f32 - 0.4);
    let least = Pos::new(-0.7, if starts[0].0.is_empty() { -0.6 } else { -0.85 });
    Stage {
        panes: starts.iter().enumerate().map(pane).collect(),
        least,
        most,
        halts: on.find(Set::Halt) == Some(1.0),
        ..play(physics, &[])
    }
}

/// Packets of these masses one above the other, spaced apart, from the top of a column.
fn stacked(masses: &[f32]) -> Vec<Packet> {
    masses.iter().enumerate().map(|(k, &m)| packet(m, 0.0, 0.9 * k as f32)).collect()
}

/// With this much more room, for its energy ledger.
fn and_room(s: Stage, on: &Picked, right: f32, below: f32) -> Stage {
    Stage { most: s.most + Pos::new(right, below), counts: on.get(Set::Counts) as usize, ..s }
}

/// Three packets in one column, a little apart, the topmost already on its way down. Straight ahead only,
/// with the costs of a play field.
fn three(on: &Picked) -> Stage {
    let pace = on.get(Set::Pace);
    let physics = on.tune(Physics::of(Space::column(6)).with(|c| {
        (c.turn, c.drag, c.friction, c.mass_effect) = (0.0, 0.0002, 0.006, 2.0);
    }));
    let start = |y: f32, speed: f32| thrown(on.get(Set::Others), 0.0, y, 0.0, speed / RATE);
    let packets = [start(2.4, on.get(Set::Speed)), start(3.6, 0.0), start(4.3, 0.0)];
    let s = play(physics, &packets);
    Stage { least: Pos::new(-0.7, 1.4), most: Pos::new(0.7, 6.4), rate: RATE * pace, ..s }
}

/// A row of packets at rest on a flat floor, and one coming in along it.
fn cradle(on: &Picked) -> Stage {
    let physics = on.tune(Physics::new(11, 3));
    // The floor runs through the middle of the second row of cells, and the packets lie on it.
    let (floor, first) = (physics.space.spot(11).y, 3.5);
    // In a colour of its own each, too close to one another's to see, to follow it by.
    let row = |k: usize| {
        let p = packet(on.get(Set::Others), first + on.get(Set::Apart) * k as f32, floor);
        Packet { colour: p.colour & !0xf | (k as u32) << 1, ..p }
    };
    let mut packets: Vec<Packet> = (0..on.get(Set::Count) as usize).map(row).collect();
    packets.push(mark(thrown(on.get(Set::Mass), first - 2.0, floor, on.get(Set::Speed) / RATE, 0.0)));
    let mut u = Universe::new(physics, &packets);
    u.lay(Pos::new(0.0, floor), Pos::new(0.0, 1.0));
    let mut frames = vec![u.clone()];
    let pace = on.get(Set::Pace);
    for _ in 1..(PLAYED as f32 * pace) as usize {
        u.advance();
        frames.push(u.clone());
    }
    let mut s = stage(physics, &[], 0);
    s.notches = vec![""; frames.len()];
    s.panes[0].frames = frames;
    Stage { live: true, opens: 0, rate: RATE * pace, ..s }
}

/// A play field.
fn play(physics: Physics, packets: &[Packet]) -> Stage {
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = run(physics, packets, PLAYED);
    Stage { notches: vec![""; PLAYED], live: true, opens: 0, ..s }
}

/// Where the floor is under a packet that falls: through the middle of the fifth row of cells.
const FLOOR: f32 = 4.0 * v4::ROW;

/// A packet falling onto a flat floor, past `solids`, among `others` that have come to rest there:
/// `n` phases, played one by one, with a close-up.
fn falls(p: Physics, solids: Vec<v4::Solid>, others: &[Packet], start: Packet, n: usize, on: &Picked) -> Stage {
    let p = p.with(|c| c.transfer = true);
    let laid = |packets: &[Packet]| {
        let mut u = Universe::new(p, packets);
        u.set_solids([solids.clone(), vec![v4::Solid::past(Pos::new(0.0, FLOOR), Pos::new(0.0, 1.0))]].concat());
        u
    };
    let mut u = laid(others);
    (0..if others.is_empty() { 0 } else { 600 }).for_each(|_| u.advance());
    let mut packets: Vec<Packet> = u.packets().map(|q| packet(q.mass, q.position.x, q.position.y)).collect();
    packets.push(mark(start));
    // From when its cells have first told it anything.
    let frames = follow(laid(&packets), n + 1).split_off(1);
    let mut s = stage(p, &[], 0);
    s.notches = vec![""; frames.len()];
    s.panes[0].frames = frames;
    // Not its outermost cells: there is nothing to see there but the edge.
    let (least, most) = (Pos::new(0.6, 1.2), Pos::new(s.most.x - 1.1, FLOOR + 0.35));
    let rate = on.find(Set::Pace).unwrap_or(1.0);
    Stage { live: true, opens: 0, rate, close_up: true, follows: true, least, most, ..s }
}

/// Two packets at rest in one cell, and one falling between them.
fn onto_two(on: &Picked) -> Stage {
    let p = on.tune(Physics::new(5, 5));
    let c = p.space.spot(p.space.at(4, 2).expect("five rows"));
    let half = on.find(Set::Apart).unwrap_or(0.5) * 0.5;
    let two = [-half, half].map(|x| packet(on.get(Set::Others), c.x + x, c.y));
    let start = packet(on.find(Set::Mass).unwrap_or(CYAN), c.x + 0.06, 1.42);
    falls(p, Vec::new(), &two, start, 90, on)
}

/// The first of it, at a fifth of the speed: what happens within a few phases can be followed.
fn slowly(mut s: Stage) -> Stage {
    for pane in &mut s.panes {
        pane.frames.truncate(PLAYED / 5);
    }
    s.notches.truncate(PLAYED / 5);
    Stage { rate: s.rate / 5.0, ..s }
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

/// All five masses, out of order.
const FIVE: [f32; 5] = [PINK, YELLOW, VIOLET, CYAN, GREEN];

/// Packets let go over a field of cells, in rows, for the whole model to deal with.
fn pool(on: &Picked) -> Stage {
    let masses = if on.on(Set::Mass) { [on.get(Set::Mass); 5] } else { FIVE };
    let (columns, rows, across, down) = if on.on(Set::Size) { (16, 12, 15, 10) } else { (6, 6, 5, 5) };
    let apart = on.get(Set::Apart);
    let physics = on.tune(Physics::new(columns, rows));
    let place = |k: usize| {
        let (row, column) = (k / across, k % across);
        let lean = 0.13 * (row % 2) as f32;
        packet(masses[(k * 3 + row * (across / 5 - 1)) % 5], 0.55 + column as f32 + lean, -0.2 + apart * row as f32)
    };
    let mut u = Universe::new(physics, &(0..across * down).map(place).collect::<Vec<_>>());
    if on.on(Set::Floor) {
        // Just above the points that the bottom row of cells ends in.
        let floor = physics.space.extent().1.y - 0.31;
        u.lay(Pos::new(0.0, floor), Pos::new(0.0, 1.0));
    }
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = vec![seen(&u)];
    Stage {
        notches: vec![""; PLAYED],
        live: true,
        opens: 0,
        ahead: Some(u),
        halts: on.find(Set::Halt).is_some_and(|halt| halt != 0.0),
        ..s
    }
}

/// An empty play field, and a source at the top middle of it.
fn pour(on: &Picked) -> Stage {
    let physics = on.tune(Physics::new(13, 11));
    let (least, most) = physics.space.extent();
    let source = Source {
        masses: if on.on(Set::Mass) { [on.get(Set::Mass); 5] } else { FIVE },
        at: Pos::new((least.x + most.x) * 0.5, 0.0),
        wide: on.get(Set::Wide),
        rate: on.get(Set::Rate) / RATE,
        due: 1.0,
        count: 0,
        most: usize::MAX,
    };
    let u = Universe::new(physics, &[]);
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = vec![seen(&u)];
    // Twice as long as the others, for a pile to build up.
    let notches = vec![""; 2 * PLAYED];
    Stage { notches, live: true, opens: 0, ahead: Some(u), source: Some(source), halts: on.on(Set::Halt), ..s }
}

/// A narrow pool, already at rest, and a source above the middle of it.
fn into_pool(on: &Picked) -> Stage {
    let physics = Physics::new(6, 14).with(|c| {
        c.transfer = true;
        (c.dense, c.gravity) = (on.get(Set::Dense), on.get(Set::Gravity));
    });
    // Two to a cell, in the lowest rows.
    let place = |k: usize| {
        let c = physics.space.spot(physics.space.len() - 1 - k / 2);
        let aside = if k.is_multiple_of(2) { Pos::new(-0.2, 0.05) } else { Pos::new(0.2, -0.05) };
        packet(on.get(Set::Others), c.x + aside.x, c.y + aside.y)
    };
    let mut u = Universe::new(physics, &(0..60).map(place).collect::<Vec<_>>());
    // It comes to rest with the usual costs, before those of the exhibit hold.
    (0..240).for_each(|_| u.advance());
    u.physics = on.tune(physics);
    let (least, most) = physics.space.extent();
    let source = Source {
        masses: [on.get(Set::Mass); 5],
        at: Pos::new((least.x + most.x) * 0.5, 0.0),
        wide: 0.1,
        rate: on.get(Set::Rate) / RATE,
        due: 1.0,
        count: 0,
        most: on.get(Set::Count) as usize,
    };
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = vec![seen(&u)];
    Stage {
        notches: vec![""; 2 * PLAYED],
        live: true,
        opens: 0,
        ahead: Some(u),
        source: Some(source),
        flow: on.on(Set::Flow),
        books: vec![Default::default()],
        ..s
    }
}

fn stage(physics: Physics, packets: &[Packet], cell: usize) -> Stage {
    let (least, most) = physics.space.extent();
    let pane = Pane { frames: run(physics, packets, PHASES.len()), offset: Pos::default(), caption: "" };
    Stage {
        panes: vec![pane],
        notches: PHASES.to_vec(),
        live: false,
        opens: 1,
        least,
        most,
        cell,
        rate: RATE,
        halts: false,
        ahead: None,
        source: None,
        flow: false,
        counts: 30,
        books: Vec::new(),
        close_up: false,
        follows: false,
    }
}

/// Nothing pulls, burns or settles: only what an exhibit is about is turned on.
fn still(columns: usize, rows: usize) -> Physics {
    Physics::new(columns, rows).with(|c| {
        c.gravity = 0.0;
        c.drag = 0.0;
        c.friction = 0.0;
    })
}

/// How far along its way in this phase the outlined packet runs into something.
fn meets(u: &Universe) -> Option<f32> {
    let mut all = u.cells.iter().enumerate();
    let (i, n) = all.find_map(|(i, c)| Some((i, c.cached.iter().position(is_subject)?)))?;
    let path = u.cells[i].cached[n].path(&u.feedback_for(i, n), &u.physics.constants);
    path.stopped.first().map(|c| c.along)
}

/// A still picture of the first of `frames`, `far` cells each way around `at`.
fn one_moment(physics: Physics, frames: Vec<Universe>, at: Pos, far: f32) -> Stage {
    let mut s = stage(physics, &[], 0);
    s.panes[0].frames = frames;
    let around = Pos::new(far, far);
    Stage {
        notches: vec![""],
        opens: 0,
        live: false,
        close_up: false,
        follows: true,
        least: at - around,
        most: at + around,
        ..s
    }
}

/// A few packets drifting through each other: nothing is too dense for them.
fn drifting(outlined: f32) -> (Physics, Vec<Packet>) {
    let packets = vec![
        mark(thrown(outlined, 0.4, 0.5, 0.0055, 0.0045)),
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

pub fn build(item: Item, picks: &[usize]) -> Stage {
    let on = &Picked { dials: view(item).dials, picks };
    let still = |columns, rows| on.tune(still(columns, rows));
    let middle = |p: &Physics, r, c| p.space.at(r, c).expect("on the field");
    match item {
        Local => {
            // Past three others at rest, so that all three cells have something to say.
            let p = still(4, 4).with(|c| c.dense = f32::INFINITY);
            let packets = [
                mark(thrown(on.get(Set::Mass), 0.3, 1.25, 0.0062, 0.0)),
                packet(CYAN, 1.1, 1.75),
                packet(GREEN, 1.75, 0.8),
                packet(PINK, 2.5, 1.7),
            ];
            play(p, &packets)
        }
        Pool => pool(on),
        Pour => pour(on),
        IntoPool => into_pool(on),
        Cradle => cradle(on),
        Rest => three(on),
        LedgerOne => {
            let start = mark(thrown(on.get(Set::Mass), 0.5, 2.5, 0.05, -0.06));
            and_room(play(on.tune(Physics::new(6, 5)), &[start]), on, 0.0, 5.2)
        }
        LedgerThree => and_room(three(on), on, 5.5, 0.0),
        LedgerPool => and_room(pool(on), on, 0.0, if on.on(Set::Size) { 10.0 } else { 5.2 }),
        OneColumn => columns(7, &[("", stacked(&[CYAN]))], on),
        TwoColors => columns(7, &[("", stacked(&[PINK, CYAN, PINK, CYAN, PINK, CYAN]))], on),
        FiveColors => columns(7, &[("", stacked(&[PINK, YELLOW, VIOLET, CYAN, GREEN]))], on),
        ThreeCells => {
            let start = |cyan: f32, pink: f32| {
                vec![
                    packet(YELLOW, -0.1, 0.2),
                    packet(CYAN, -0.2, cyan),
                    packet(CYAN, 0.2, cyan + 0.1),
                    packet(PINK, 0.05, pink),
                ]
            };
            columns(3, &[("pink lowest", start(0.9, 2.1)), ("cyan lowest", start(2.1, 1.0))], on)
        }
        Regions | Density => {
            let (p, packets) = drifting(on.find(Set::Mass).unwrap_or(PINK));
            play(p, &packets)
        }
        Pull => {
            let p = still(4, 4);
            play(p, &[packet(YELLOW, 0.5, -0.2), packet(PINK, 1.5, -0.2), packet(VIOLET, 2.5, -0.2)])
        }
        Intend => {
            let p = still(5, 4);
            play(p, &[mark(thrown(CYAN, 0.5, 2.8, 0.016, -0.055))])
        }
        Straight | Slate => {
            let physics = still(8, 7);
            let start = |k: usize| {
                let (sin, cos) = (0.5 + k as f32 * 1.7).sin_cos();
                let x = if k.is_multiple_of(2) { 1.0 } else { 6.2 };
                thrown(CYAN, x, 0.8 + 0.8 * k as f32, 0.04 * cos, 0.04 * sin)
            };
            let mut u = Universe::new(physics, &(0..5).map(start).collect::<Vec<_>>());
            if item == Slate {
                let (middle, apart) = (Pos::new(3.75, 2.6), on.get(Set::Spacing));
                let bend = |x: f32, y: f32| middle + Pos::new(x, y);
                u.lay_slate(&v4::strokes(
                    &[bend(-2.2, -0.9), bend(-0.8, 0.6), bend(1.0, 0.6), bend(2.2, -0.6)],
                    0.8,
                    apart,
                ));
            } else {
                u.set_solids(scene::tilted_slab(8, 7));
            }
            let mut s = play(physics, &[]);
            s.panes[0].frames = follow(u, PLAYED);
            s
        }
        Walls => play(still(4, 4), &[mark(thrown(CYAN, 1.0, 1.2, 0.045, 0.03))]),
        Dense => {
            let p = still(5, 4);
            let mut packets = cluster(&p, middle(&p, 2, 2), on.get(Set::Others));
            packets.push(mark(thrown(on.get(Set::Mass), 0.5, 0.2, 0.026, 0.017)));
            play(p, &packets)
        }
        Easing | OneRegion => {
            let p = on.tune(Physics::new(7, 5)).with(|c| {
                (c.transfer, c.standing) = (true, true);
                (c.drag, c.friction, c.mass_effect) = (0.0002, 0.006, 2.0);
            });
            let c = p.space.spot(middle(&p, 4, 3));
            let count = on.get(Set::Count);
            let place = |k: usize| {
                let (far, angle) = (0.4 * ((k as f32 + 0.5) / count).sqrt(), 2.4 * k as f32);
                let out = Pos::new(angle.cos(), angle.sin());
                let fast = 0.03 + 0.05 * (k as f32 * 0.618).fract();
                let v = match on.get(Set::Start) as usize {
                    0 => Pos::default(),
                    1 => out * -fast,
                    2 => out * fast,
                    _ => Pos::new((k as f32 * 4.1).cos(), (k as f32 * 4.1).sin()) * fast,
                };
                thrown(on.get(Set::Mass), c.x + far * out.x, c.y + far * out.y, v.x, v.y)
            };
            let mut packets: Vec<Packet> = (0..count as usize).map(place).collect();
            let close_up = item == OneRegion;
            if close_up {
                // One near the edge of the cell: it has the farthest to its center of mass, so it is a stray.
                let last = packets.pop().expect("at least one");
                packets.push(mark(last));
            }
            let s = play(p, &packets);
            Stage { rate: RATE * on.get(Set::Pace), close_up, ..s }
        }
        Natives => {
            let p = on.tune(Physics::new(5, 3)).with(|c| {
                (c.transfer, c.standing, c.easing) = (true, true, 4.0);
                (c.dense, c.drag, c.friction, c.mass_effect) = (3.0, 0.0002, 0.006, 2.0);
            });
            let c = p.space.spot(middle(&p, 2, 2));
            let mass = on.get(Set::Mass);
            let count = (3.0 * p.constants.dense / mass).floor();
            let place = |k: usize| {
                let (far, angle) = (0.2 * ((k as f32 + 0.5) / count).sqrt(), 2.4 * k as f32);
                packet(mass, c.x + far * angle.cos(), c.y + far * angle.sin())
            };
            let packets: Vec<Packet> = (0..count as usize).map(place).collect();
            let s = both(("no nudge", p.with(|c| c.nudge = 0.0), &packets), ("a set distance", p, &packets));
            Stage { rate: RATE * on.get(Set::Pace), ..s }
        }
        Everything => {
            let mut packets = Vec::new();
            for (x, y) in [(2.0, 1.75), (4.5, 2.6)] {
                let o = |(a, b): &(f32, f32)| packet(on.get(Set::Others), x + a, y + b);
                packets.extend([(0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2)].iter().map(o));
            }
            let start = |k: usize| {
                let (sin, cos) = (0.5 + k as f32 * 1.7).sin_cos();
                let x = if k.is_multiple_of(2) { 0.6 } else { 6.4 };
                mark(thrown(YELLOW, x, 0.6 + 0.8 * k as f32, 0.03 * cos, 0.03 * sin))
            };
            packets.extend((0..5).map(start));
            let mut u = Universe::new(still(8, 6), &packets);
            u.set_solids(vec![v4::Solid::with_corners(&[
                Pos::new(5.3, 1.0),
                Pos::new(5.9, 1.2),
                Pos::new(5.4, 2.6),
                Pos::new(4.9, 2.4),
            ])]);
            u.lay_slate(&v4::strokes(&[Pos::new(1.0, 2.5), Pos::new(2.6, 2.7), Pos::new(3.4, 3.4)], 0.4, 0.125));
            let mut s = play(u.physics, &[]);
            s.panes[0].frames = follow(u, PLAYED);
            s
        }
        Tossed => {
            let p = on.tune(Physics::new(6, 5));
            let start = thrown(on.get(Set::Mass), 1.6, FLOOR - 0.02, 0.035, -on.get(Set::Speed));
            falls(p, Vec::new(), &[], start, 90, on)
        }
        OntoTwo => onto_two(on),
        Beside => {
            let p = on.tune(Physics::new(5, 5)).with(|c| c.dense = 2.0);
            let end = 2.2;
            let corners = [(-1.0, 2.0), (end, 2.0), (end, 4.0), (-1.0, 4.0)].map(|(x, y)| Pos::new(x, y));
            let start = packet(on.get(Set::Mass), end + on.get(Set::Apart), 2.2);
            falls(p, vec![v4::Solid::with_corners(&corners)], &[], start, 90, on)
        }
        ToRest => {
            let p = on.tune(Physics::new(5, 5)).with(|c| c.dense = 2.0);
            let start = |k: usize| packet(PINK, 0.8 + 0.6 * k as f32, FLOOR - 0.1 - 0.2 * (k % 2) as f32);
            let others: Vec<Packet> = (0..if on.on(Set::Onto) { 6 } else { 0 }).map(start).collect();
            falls(p, Vec::new(), &others, packet(on.get(Set::Mass), 2.2, 1.7), 120, on)
        }
        OneMask => {
            let p = Physics::new(5, 4).with(|c| c.dense = 1.0);
            let (c, full) = (p.space.spot(middle(&p, 3, 2)), p.space.spot(middle(&p, 3, 3)));
            let start = [(0.12, -0.05), (-0.1, 0.12), (0.0, -0.2)].map(|(x, y)| packet(CYAN, full.x + x, full.y + y));
            let own = mark(packet(YELLOW, c.x + 0.1, c.y - 0.05));
            one_moment(p, vec![Universe::new(p, &[start[0], start[1], start[2], own])], c - Pos::new(0.0, 0.36), 1.1)
        }
        OneCone => {
            let p = Physics::new(3, 3);
            let pane = |(k, caption): (usize, &'static str)| Pane {
                frames: vec![Universe::new(p, &[mark(thrown(CYAN, 1.0, 1.0, [0.02, 0.05, 0.1][k], 0.0))])],
                offset: Pos::new(-0.85, [0.1, 0.5, 1.25][k] - 1.0),
                caption,
            };
            let mut s = one_moment(p, Vec::new(), Pos::new(0.5, 0.75), 0.95);
            s.panes = ["", "", ""].into_iter().enumerate().map(pane).collect();
            s
        }
        OneMove => {
            // It takes the likeliest way.
            let p = Physics::new(5, 5).with(|c| (c.transfer, c.dense, c.turn) = (true, 1.0, 0.0));
            let c = p.space.spot(middle(&p, 2, 2));
            let two = [-0.15, 0.15].map(|x| packet(CYAN, c.x + x, c.y));
            // Of a few starts, the one that has it run into something halfway through a phase.
            let tries = (0..24).map(|k| {
                let back = 0.04 * k as f32;
                let start = mark(thrown(YELLOW, c.x - 0.7 - back, c.y - 0.7 - 0.75 * back, 0.16, 0.12));
                let frames = follow(Universe::new(p, &[two[0], two[1], start]), 14).split_off(1);
                let n = frames.iter().position(|u| meets(u).is_some()).unwrap_or(0).min(frames.len() - 2);
                let off = meets(&frames[n]).map_or(1.0, |along| (along - 0.5).abs());
                (off, frames[n..n + 2].to_vec())
            });
            let (_, frames) = tries.min_by(|a, b| a.0.total_cmp(&b.0)).expect("some tries");
            let at = frames[0].packets().find(is_subject).expect("it is there").position;
            one_moment(p, frames, at + Pos::new(0.09, 0.02), 0.16)
        }
        Mask => {
            // In midair, so that there is nothing but the packets to be in its way.
            let p = on.tune(Physics::new(5, 5)).with(|c| c.transfer = true);
            let c = p.space.spot(p.space.at(2, 2).expect("five rows"));
            let two = [-0.2, 0.2].map(|x| packet(on.get(Set::Others), c.x + x, c.y));
            let start = mark(thrown(YELLOW, c.x + 0.08, c.y - 1.1, 0.0, 0.22));
            let frames = follow(Universe::new(p, &[two[0], two[1], start]), 12).split_off(1);
            let mut s = stage(p, &[], 0);
            s.follows = true;
            let n = frames.iter().position(|u| meets(u).is_some()).unwrap_or(0).min(frames.len() - 2);
            // All at one moment, but for the last notch.
            let at = |k: usize| if k + 1 < LAYER_NAMES.len() { n } else { n + 1 };
            let now = (0..LAYER_NAMES.len()).map(|k| frames[at(k)].clone()).collect();
            let p =
                frames[n].packets().fold(Pos::default(), |all, q| all + q.position * (1.0 / 3.0)) - Pos::new(0.0, 0.1);
            s.panes[0].frames = now;
            let around = Pos::new(LAYERS_NEAR, LAYERS_NEAR);
            Stage {
                notches: LAYER_NAMES.to_vec(),
                live: false,
                close_up: false,
                least: p - around,
                most: p + around,
                ..s
            }
        }
        Passing => {
            let p = still(7, 2).with(|c| c.transfer = true);
            let c = p.space.spot(middle(&p, 0, 3));
            let into = |mass, other| [mark(thrown(mass, 0.0, c.y, 0.09, 0.0)), packet(other, c.x, c.y)];
            slowly(both(("cyan into cyan", p, &into(CYAN, CYAN)), ("yellow into pink", p, &into(YELLOW, PINK))))
        }
        PassingFew => {
            let p = still(7, 4).with(|c| c.transfer = true);
            let c = p.space.spot(middle(&p, 1, 3));
            let three = [(0.2, 0.05), (-0.12, 0.2), (-0.08, -0.25)];
            let mut packets: Vec<Packet> =
                three.iter().map(|o| packet(on.get(Set::Others), c.x + o.0, c.y + o.1)).collect();
            packets.push(mark(thrown(on.get(Set::Mass), 0.2, c.y, 0.09, 0.0)));
            slowly(play(p, &packets))
        }
        Drag => {
            let start = [mark(thrown(CYAN, 0.0, 0.0, 0.03, 0.0))];
            both(("no drag", still(6, 2).with(|c| c.drag = 0.0), &start), ("drag", still(6, 2), &start))
        }
        Friction => {
            let start = [mark(thrown(CYAN, 0.0, 0.0, 0.06, 0.0))];
            both(("no friction", still(4, 2).with(|c| c.friction = 0.0), &start), ("friction", still(4, 2), &start))
        }
        Resting => {
            // Once it has come to rest, slow enough to follow every phase.
            let physics = on.tune(Physics::of(Space::column(2))).with(|c| c.standing = true);
            let start = mark(packet(on.get(Set::Mass), 0.0, 1.0));
            let mut s = play(physics, &[start]);
            s.panes[0].frames = run(physics, &[start], RESTED + LOOKED_AT).split_off(RESTED);
            s.notches.truncate(LOOKED_AT);
            Stage { least: Pos::new(-0.7, -1.2), most: Pos::new(4.7, 3.2), rate: 2.0, ..s }
        }
        Momentum => {
            // Room for its energy on the right, and its velocity under that.
            let s = column(4, on);
            Stage { most: Pos::new(4.7, s.most.y + 1.6), ..s }
        }
        Floorless => {
            let mut s = column(6, on);
            let physics = s.panes[0].frames[0].physics;
            s.panes[0].frames = run_on(physics, packet(on.get(Set::Mass), 0.0, 0.0), (Pos::new(0.0, 2.2), 0.0), GOES);
            s
        }
        Slant => {
            let (steep, gentle) = (on.tune(Physics::new(7, 5)), on.tune(Physics::new(7, 3)));
            let (steep, gentle) = (steep.with(|c| c.standing = true), gentle.with(|c| c.standing = true));
            let mut s = both(("steep", steep, &[]), ("gentle, starting at rest on it", gentle, &[]));
            s.panes[0].frames = run_on(steep, packet(on.get(Set::Mass), 0.3, 0.0), (Pos::new(0.0, 0.7), 30.0), PLAYED);
            s.panes[1].frames =
                run_on(gentle, packet(on.get(Set::Mass), 0.3, 0.7528), (Pos::new(0.0, 0.7), 10.0), PLAYED);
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

    #[test]
    fn exhibits_the_packet_rests_until_the_floor_goes_and_falls_at_once() {
        let stage = build(Item::Floorless, &opening(Item::Floorless));
        let y = |k: usize| stage.panes[0].frames[k].packets().next().unwrap().position.y;
        // Its own density adds to the floor's, so it rests that much above it.
        assert!((GOES - 60..=GOES).all(|k| (y(k) - y(GOES)).abs() < 1e-3) && y(GOES) > 2.1, "{}", y(GOES));
        assert!((GOES..GOES + 40).all(|k| y(k + 1) > y(k)) && y(GOES + 40) > 4.0, "{}", y(GOES + 40));
    }

    /// At rest it goes down and is pushed back up, over and over, and hardly moves.
    #[test]
    fn exhibits_a_packet_at_rest_goes_down_and_is_pushed_up_over_and_over() {
        for mass in 0..5 {
            let mut picks = opening(Item::Resting);
            picks[0] = mass;
            let stage = build(Item::Resting, &picks);
            let seen: Vec<Packet> = stage.panes[0].frames.iter().map(|u| u.packets().next().unwrap()).collect();
            // Going down when it meets the floor, and up when it leaves.
            let turned = seen.iter().filter(|p| p.outcome.arrived.y > 0.0 && p.momentum.y < 0.0).count();
            assert!(turned * 3 >= seen.len(), "pushed back up {turned} times");
            assert!(seen.iter().all(|p| (p.position.y - seen[0].position.y).abs() < 0.002));
        }
    }

    /// Of two alike, one stops and the other goes on.
    /// What the exhibits of cone and mask draw is what the packet then does.
    #[test]
    fn exhibits_a_packet_goes_where_its_masks_and_cone_say() {
        for item in [Tossed, OntoTwo, Beside, ToRest, Mask] {
            let frames = build(item, &opening(item)).panes.remove(0).frames;
            let (mut stopped, mut seen) = (0, 0);
            for two in frames.windows(2) {
                let (u, next) = (&two[0], two[1].packets().find(is_subject).expect("it stays"));
                let all = u.cells.iter().enumerate();
                let (i, n) = all.clone().find_map(|(i, c)| Some((i, c.cached.iter().position(is_subject)?))).unwrap();
                let p = u.cells[i].cached[n];
                if two[1].cells[i].phase == u.cells[i].phase {
                    continue;
                }
                let path = p.path(&u.feedback_for(i, n), &u.physics.constants);
                let to = u.physics.space.spot(i) + path.to;
                assert!(next.position.distance(to) < 1e-4, "{item:?}: {:?} for {to:?}", next.position);
                (stopped, seen) = (stopped + usize::from(!path.stopped.is_empty()), seen + 1);
            }
            assert!(stopped > 0 && seen > 0, "{item:?}: {stopped} of {seen}");
        }
    }

    #[test]
    fn exhibits_a_packet_passes_its_motion_on() {
        let stage = build(Item::Passing, &opening(Item::Passing));
        let now: Vec<Packet> = stage.panes[0].frames[36].packets().collect();
        let speed = |subject: bool| now.iter().find(|p| is_subject(p) == subject).unwrap().velocity().x;
        assert!(speed(true).abs() < 0.01 && (speed(false) - 0.09).abs() < 0.01, "{now:?}");
    }

    /// Most of the time some cell holds two, so that the sum and the center of mass show.
    #[test]
    fn exhibits_density_shows_cells_with_more_than_one_packet() {
        let stage = build(Item::Density, &opening(Item::Density));
        let shared = stage.panes[0].frames.iter().filter(|u| u.cells.iter().any(|c| c.cached.len() > 1)).count();
        assert!(shared * 3 > PLAYED, "{shared} of {PLAYED}");
    }

    /// Heavy packets push light ones out of their way and sink. Light ones don't do that to heavy ones.
    #[test]
    fn exhibits_a_heavy_pour_sinks_into_a_light_pool() {
        let run = |poured: usize, pool: usize| {
            let mut picks = opening(Item::IntoPool);
            (picks[0], picks[1]) = (poured, pool);
            let mut stage = build(Item::IntoPool, &picks);
            stage.run_to(2 * PLAYED);
            let mean = |u: &Universe, of: bool| {
                let all: Vec<f32> = u.packets().filter(|p| was_poured(p) == of).map(|p| -p.position.y).collect();
                all.iter().sum::<f32>() / all.len() as f32
            };
            let frames = &stage.panes[0].frames;
            let (before, after) = (mean(&frames[0], false), &frames[frames.len() - 1]);
            (mean(after, true) - mean(after, false), mean(after, false) - before)
        };
        let ((above, rose), (light_above, heavy_rose)) = (run(4, 0), run(0, 4));
        assert!(above < 0.0 && rose > 0.5, "{above} {rose}");
        assert!(light_above > 1.5 && heavy_rose < 0.3, "{light_above} {heavy_rose}");
    }

    /// The pool is calm by itself: whatever moves in it was set moving by what is poured.
    #[test]
    fn exhibits_a_light_pool_stays_put_until_something_is_poured() {
        let mut stage = build(Item::IntoPool, &opening(Item::IntoPool));
        stage.source = None;
        stage.run_to(PLAYED);
        let frames = &stage.panes[0].frames;
        let heights = |u: &Universe| u.packets().map(|p| p.position.y).sum::<f32>() / 60.0;
        let moved = heights(&frames[PLAYED]) - heights(&frames[0]);
        assert!(moved.abs() < 0.1, "{moved}");
    }

    /// Like against like carries the push to the far end. A light one coming in barely moves a heavy
    /// row.
    #[test]
    fn exhibits_the_cradle_acts_differently_by_mass() {
        let came = |others: usize, mass: usize| {
            let mut picks = opening(Item::Cradle);
            (picks[0], picks[1]) = (others, mass);
            let stage = build(Item::Cradle, &picks);
            let frames = &stage.panes[0].frames;
            let far = |u: &Universe| u.packets().filter(|p| !is_subject(p)).map(|p| p.position.x).fold(0.0, f32::max);
            far(&frames[frames.len() - 1]) - far(&frames[0])
        };
        assert!(came(4, 4) > 2.0 && came(0, 0) > 2.0, "{} {}", came(4, 4), came(0, 0));
        assert!(came(4, 0) < 0.5 * came(4, 4), "{}", came(4, 0));
    }
}
