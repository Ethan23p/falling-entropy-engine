//! The implementation zoo (a mode of the doc's View): the design doc's entities, capabilities,
//! policies and anti-patterns, one exhibit each, showing what the code does for it.
//!
//! The navigator lists the doc's items under the doc's titles, in its order and nesting. The
//! chosen item's viewport shows the doc's own words, then a small lattice running the real v02
//! code (`sim::kinetic`) with overlays, stepped by the bar below it. Nothing else is said: what
//! the code adds or leaves out is judged against the doc elsewhere.

use engine::glam::Vec2;
use engine::{Phase as PointerPhase, Pointer, Screen, Shapes, View, rgb, rgba};
use sim::kinetic::{Side, State, Velocity, Verdict, World, choice};
use sim::{Dir, Material, Placed};

use crate::brush::Brush;
use crate::demo::{self, Control, Demo, INK};
use crate::gpu::{Shape, Stamp};
use crate::marks::{self, CYAN, GOLD, HIGHLIGHT, Mark, Paint};
use crate::view::{CONFIG_BUTTON, Fit, Rect};

// What an exhibit draws over its lattice.
const ARROWS: u32 = 1;
/// Each published proposal: a line from its origin to its target, a dot at the target, its author.
const PROPOSALS: u32 = 1 << 1;
const PHASE: u32 = 1 << 2;
const MOMENTUM: u32 = 1 << 3;
/// Free-flowing energy.
const ENERGY: u32 = 1 << 4;
const SEED: u32 = 1 << 5;
const MASS: u32 = 1 << 6;
const POSITION: u32 = 1 << 7;
/// The focus cell's whole published state, under the lattice.
const CARD: u32 = 1 << 8;
/// Tapping a cell updates it alone.
const TAP: u32 = 1 << 9;
/// The focus cell's tripling, outlined.
const TRIPLING: u32 = 1 << 10;

/// The coarse render resolution the resolution exhibit compares with the screen's.
const COARSE_PX: f32 = 5.0;

#[derive(Clone, Copy)]
pub enum Show {
    /// A lattice to step, built by `build`, with `overlay`, and the neighborhood of `focus` lit.
    Sim { build: fn() -> World, overlay: u32, focus: Option<(i32, i32)> },
    /// One lattice drawn twice: at the screen's resolution, and at a few pixels per hexagon.
    Resolution { build: fn() -> World },
    /// A small lattice, outlined, drawn as hexagons, bricks or a graph of nodes and edges.
    Lattice,
    /// A neighborhood outlined on a small lattice, its root moving between cells.
    Neighborhood,
    /// A heading turning through a whole turn, and the tripling it picks, outlined.
    Turning,
    /// A small lattice holding a few particles, frozen: choose a cell to read what it holds.
    Cell,
    /// A row of three cells, each holding a different particle, named like a spreadsheet's.
    Particle,
    /// Sand over air in a column of three: one proposal, and its fields as the code fills them.
    Proposal,
    /// A lattice the brush paints sand into.
    Brush,
    /// No lattice: the line says why.
    Note(&'static str),
    /// A heading in the doc with no words of its own: a navigator row only.
    Heading,
}

pub struct Item {
    /// The doc's section.
    pub group: &'static str,
    /// Nesting within the section, as in the doc.
    pub depth: u8,
    /// The doc's title.
    pub title: &'static str,
    /// The doc's words, a line per block. `- ` starts a child block, two spaces nest it a level
    /// deeper; a line without it continues the block above.
    pub doc: &'static [&'static str],
    pub show: Show,
}

const fn sim(build: fn() -> World, overlay: u32) -> Show {
    Show::Sim { build, overlay, focus: None }
}

const fn lit(build: fn() -> World, overlay: u32, focus: (i32, i32)) -> Show {
    Show::Sim { build, overlay, focus: Some(focus) }
}

const fn item(group: &'static str, depth: u8, title: &'static str, doc: &'static [&'static str], show: Show) -> Item {
    Item { group, depth, title, doc, show }
}

const NOT_BUILT: Show = Show::Note("Not in the code yet.");
const IN_GAME: Show = Show::Note("In the game view (config: View, Game).");

const E: &str = "Entities";
const C: &str = "Capabilities";
const P: &str = "Policies";
const A: &str = "Mind the anti-patterns";

pub const ITEMS: &[Item] = &[
    // Scope: Entities.
    item(
        E,
        0,
        "Lattice",
        &["Underlying the simulation is a hexagonal lattice structure that cells are positioned relative to."],
        Show::Lattice,
    ),
    item(
        E,
        1,
        "Neighborhood",
        &[
            "Relative a given cell, a neighborhood is a symmetrical grouping of 7 cells consisting of that cell and each of its neighbors.",
        ],
        Show::Neighborhood,
    ),
    item(
        E,
        2,
        "Tripling",
        &[
            "Relative any given origin's direction of velocity, a tripling is a grouping of 3 cells consisting of that origin cell and the two cells which it is most directly pointing to.",
            "- Velocity's directionality can never point precisely at one neighbor, so each tripling is positioned deterministically based on the given published velocity.",
        ],
        Show::Turning,
    ),
    item(
        E,
        3,
        "Cell",
        &[
            "A particular position on the lattice. All in-place state is held in cells.",
            "- Position",
            "  A cell is at a particular position relative the lattice.",
            "  - This isn't typically accessible information within the simulation.",
            "- Phase",
            "  A coordination mechanism of cells which determines when they update relative the simulation.",
            "  - The phase of a cell advances once each of that cell's neighbors match or exceed its phase.",
            "  - Advancing a phase is the trigger for the update cycle for a given cell.",
            "  - A given cell's state is immutable between phases.",
            "- Live particles",
            "  A cell holds a number of particles at any point in time.",
            "  - In these early versions, a cell only holds one particle at a time.",
            "- Live contracts",
            "  A cell holds a number of contracts at any point in time.",
            "- Active Fields",
            "  A cell serves as a node for a number of fields.",
            "- Seed",
            "  A seed specific to this cell, at this moment which other cells can use to derive outcomes of contracts which they can see both sides of.",
            "- Published state",
            "  An umbrella term for all of the state mentioned above which is made available for other cells to read.",
            "- Live state",
            "  An umbrella term for all of the above.",
        ],
        Show::Cell,
    ),
    item(
        E,
        0,
        "Field",
        &[
            "An informational substrate which overlays the lattice, each cell serving as a node, that affects some behaviors.",
            "- Primarily, this is for insubstantial, locally derived information which can travel between nodes at the maximum speed.",
            "- Aside from information simply spreading from field to field at max speed, there's huge potential utility in using various rules for the spread of information, from diffusion & directed packets, to boundless other possibilities.",
            "- Hypothetically, this would be where we insert non-local information; but currently the model is secured by only local interactions, which sets a great standard.",
            "  - e.g.",
            "    - cell position - the implementation knows exact cell positions, but the cells don't and there's no room in the model for information which isn't able to be derived.",
        ],
        NOT_BUILT,
    ),
    item(
        E,
        0,
        "Particle",
        &[
            "An individual physics body. All in-transport state materializes as, or from, particles.",
            "- Sub-cell position",
            "  Particles are positioned relative the nearest cells.",
            "  - At the early stages, cells simply hold one particle.",
            "- Velocity",
            "  A vector representing the trajectory of a given particle.",
            "  - Momentum",
            "    - Momentum technically saturates at the max speed of 100; in practice, objects with a mass of 1 or higher approach 100 asymptotically.",
            "  - Directionality",
            "    - Directionality dictates which two cells complete the tripling with a given origin.",
            "      - Directionality can never point precisely at one neighbor.",
            "- Material",
            "  Each particle is of a particular type of material, which is downstream from the relevant material properties. A given material is a point relative each material property.",
            "  - Constants",
            "    - Mass (0+)",
            "      - 0: vacuum, light, quicksand",
            "      - 1: air",
            "      - 2: water",
            "      - 3: sand",
            "      - 4: slate",
            "      - 5: bedrock",
        ],
        Show::Particle,
    ),
    item(
        E,
        0,
        "Proposal",
        &[
            "Proposals are negotiations between cells which codify all behavior within the simulation. They are directed and conditional.",
            "- A proposal is a function of its inputs:",
            "  - IDs: (origin cell, [CW target cell | nil], [CCW target cell | nil])",
            "  - committed resources or capacities: origin or target (whichever is authoring)",
            "  - verdicts: IF within the context of the resolve or evaluate stages",
            "  - conditions & effects: effectively a tiny program run over this cell's live state with a deterministic outcome.",
            "- Facts about proposals.",
            "  A proposal",
            "  - represents the flow of state between cells.",
            "  - has a direction, from origin to target(s).",
            "  - is authored by the target cell.",
            "    - It would be neat if origin cells could author proposals but, compared to target cells, origin cells are usually the singular origin of a velocity, whereas targets could be targeted by multiple velocities.",
            "  - is evaluated as accept or reject during the non-authoring cell's evaluate stage.",
            "  - deals in resources and capacities.",
            "  - ties up & reserves the appropriate resources and capacities which are accessible via self-write.",
            "  - never implies the creation, deletion, or loss of resources and capacities. What remains is explicit operations.",
            "  - runs at a fixed point in the cell's update cycle, independent of other contracts.",
            "  - necessarily has conditionals which absorb, qualify, or disqualify based on changes any changes in context.",
            "  - should be provably runnable, self-contained, and deterministic.",
            "  - may deal in probabilities.",
            "- facts about natural proposals.",
            "  A natural proposal",
            "  - implies basically all of the above.",
            "  - represents flow of state (or information) related to events which occur only within the cell.",
            "  - typically have a lower rate of acceptance (success). This is because movement or interaction is slightly preferred to evolution in place.",
            "- It's highly valuable to use general, reusable conditions and effects to construct proposals.",
        ],
        Show::Proposal,
    ),
    item(
        E,
        1,
        "proposal conditions",
        &["- IF able to transfer/receive a resource of a particular configuration"],
        sim(b_sand_onto_water, ARROWS | PROPOSALS),
    ),
    item(E, 1, "proposal effects", &[], Show::Heading),
    item(E, 2, "accepted", &[], sim(b_accept, ARROWS | PROPOSALS | MOMENTUM)),
    item(E, 2, "rejected", &[], sim(b_reject, ARROWS | PROPOSALS | MOMENTUM)),
    item(
        E,
        2,
        "deflection",
        &[
            "an origin particle receives a strong impulse in another direction and transfers some of its energy into the target cell.",
        ],
        sim(b_cradle, ARROWS | MOMENTUM),
    ),
    item(
        E,
        0,
        "Brush",
        &[
            "The vehicle of input for the player. Spawns stuff into cells or erases it, depending on how it is configured.",
            "- The brush stamps custom sized, dynamically shaped tetrahexes.",
            "  - at all sizes the brush shape is random tetrohexes (with normalized volume of stuffs)",
            "    - including 1, 2, 3, and 4 hex shapes",
            "  - smaller or larger sizes imply scaled down or scaled up shapes",
            "  - the brush selection should visually reflect the incoming tetrohex.",
            "- placement is",
            "  - initiated by pressing/clicking,",
            "  - confirmed by releasing,",
            "  - repeatedly confirmed by pressing & holding,",
            "  - and cancelled by a second tap somewhere else or a right click.",
        ],
        Show::Brush,
    ),
    item(
        E,
        0,
        "View",
        &[
            "The user interface and renderer.",
            "- A 128 by 128 lattice, rendered as proper hexagons.",
            "  - I think it'd be fun to see what it looks like at different resolutions - render resolution should be an approximation of pixels per hexagon.",
            "    - I'm imagining being able to tweak effective resolution separately from screen-space - screen-space will always be responsive/relative in size and rendering otherwise.",
            "  - this is centered, sized reasonably relative the viewport.",
            "- A toy-case display - showing the actual toy cases.",
            "  - this is in a constrained section to the left of the primary viewport",
            "  - size:",
            "    - for test cases utilizing small lattices, it can be scaled such that cells are equivalent in size to the lattice of the main viewport",
            "    - for test cases/scenarios with larger lattices, they can be scaled down to be much smaller than the lattice of the main viewport.",
            "- An options panel (might be a floating widget later)",
            "  - on the right relative the main viewport",
            "  - ergonomic, intuitive controls for the brush, eraser, etc.",
            "  - vertically arranged",
            "  - rendered names are horizontal with plenty of room",
        ],
        IN_GAME,
    ),
    // Scope: Capabilities.
    item(C, 0, "Update Cycle", &[], lit(b_neighborhood, ARROWS | PROPOSALS | CARD, (2, 2))),
    item(C, 1, "Read", &["- Read the published state of neighboring cells."], lit(b_neighborhood, ARROWS, (2, 2))),
    item(
        C,
        1,
        "Resolve",
        &[
            "- input:",
            "  - proposals authored by this cell in the previous turn",
            "  - local origin's live state",
            "  - local origin's seed",
            "  - this cell's live state",
            "- for each other proposal (in a logical order):",
            "  - deduce the outcome the origin cell will come to",
            "    - provided the origin's published state and seed, by locally deducing the outcome of the origin cell in 't + 1', a given cell can propose to that origin in turn 't', and resolve in 't + 1'.",
            "      - at first glance this looks like it violates locality because the proposal effectively goes out in 't + 1' (with the target cell's published state, which is published in 't' but isn't read by another cell until 't + 1') and the outcome is derived also in 't + 1', but locality is respected via implicit solve.",
            "    - input:",
            "      - origin's live state",
            "        - origin's seed",
            "      - origin's physics distribution",
            "    - deduction:",
            "      - the origin cell will choose either the CW target or the CCW target;",
            "      - the origin cell will derive the choice via the evaluate process based on its physics distribution and it's seed.",
            "      - so, this target cell should derive which choice the origin cell will select.",
            "  - execute that proposal with the given verdict on this cells live state.",
            "    - The live state will resolve straightforwardly based on the proposals from the previous turn because they were proposed by this cell. (No surprises, here.)",
        ],
        sim(b_accept, ARROWS | PROPOSALS),
    ),
    item(
        C,
        1,
        "Evaluate",
        &[
            "- input:",
            "  - proposals authored by other cells: any which cite this cell as the origin",
            "  - this cell's live state",
            "  - this cell's physics distribution",
            "  - this cell's seed",
            "- for each proposal:",
            "  - select a proposal biased by this cell's physics distribution and seed.",
            "  - execute that proposal on this cell's live state.",
        ],
        sim(b_selection, ARROWS | PROPOSALS),
    ),
    item(
        C,
        1,
        "Evolve",
        &[
            "- input:",
            "  - this cell's natural proposals",
            "  - this cell's live state",
            "- for each proposal:",
            "  - select a proposal biased by this cell's physics distribution and seed,",
            "  - execute that proposal on this cell's live state.",
        ],
        NOT_BUILT,
    ),
    item(
        C,
        1,
        "Propose",
        &[
            "- note: proposals tie-up/reserve individual particles or packets of capacity. So don't assume the reservation hinders the cell.",
            "- input:",
            "  - neighboring cells' published state",
            "  - parameters of contract",
            "  - this cell's live state",
            "- while a simple algorithm determines there is neighbor resources which could satisfy this cell's capacities",
            "  - select a neighbor biased by this cell's physics distribution and seed",
            "  - author a proposal with the neighbor as the origin and this cell as the target, committing the appropriate capacity",
        ],
        sim(b_sand_onto_water, ARROWS | PROPOSALS),
    ),
    item(
        C,
        1,
        "Publish",
        &[
            "- Commit this cell's live state as its \"published state\", which other cells will read.",
            "- Includes a seed.",
        ],
        sim(b_sand_onto_water, SEED | PROPOSALS),
    ),
    item(
        C,
        0,
        "Selection",
        &[
            "- By default, selection considers all viable options together and chooses randomly. The evaluate and propose stages introduce a physics distribution which modifies the process of selection by excluding some options and by biasing the weights of others.",
        ],
        sim(b_selection, ARROWS),
    ),
    // Scope: Policies.
    item(
        P,
        0,
        "Physics Distribution",
        &[
            "All interaction between cells is funneled through the selection process via the evaluate and propose stages of the update process. Therefore, the physics of this CA manifest simply as an overlay on the selection process, the physics distribution.",
            "- A given cell's distribution is dynamic based on simple conditionals applied over the parameters exposed by a cell's live state and the published state of their tripling.",
            "  - Provided this tripling, which cell does this origin most prefer?",
            "  - e.g.",
            "    - IF origin is fire AND any tripling cell is wood",
            "      - THEN cell with fire should massively up-weight the likelihood of selecting a proposal/proposing cells which spread the fire to the wood",
        ],
        sim(b_sand_onto_water, ARROWS | PROPOSALS),
    ),
    item(
        P,
        1,
        "gravity",
        &[
            "- IF a cell physically moves",
            "  - THEN it receives a moderate impulse in the direction of 'down'",
            "- A move down adds mass × g to the downward velocity, and a move up takes it away.",
            "- Why would gravity only be applied upon movement?",
            "  - Because, in reality, gravity doesn't bear down on particles, it affects their every physical movement.",
        ],
        sim(b_throw, ARROWS | MOMENTUM),
    ),
    item(
        P,
        1,
        "movement",
        &[
            "- kinetic energy = 1/2 m|v|^2",
            "- friction: physical interactions are multiplied by 'drag'; the energy it reduces from the particle's momentum is granted to origin and target as 'free-flowing energy'",
        ],
        sim(b_column, ARROWS | MOMENTUM | ENERGY),
    ),
    item(P, 1, "Material interactions", &[], Show::Heading),
    item(
        P,
        2,
        "Air & vacuum",
        &[
            "- IF a proposal involves transferring an air particle into a cell holding vacuum",
            "  AND IF proposal is accepted",
            "  THEN air gets transferred from origin to target",
            "  AND THEN spawn an identical air particle into the origin cell",
        ],
        sim(b_air_vacuum, ARROWS),
    ),
    item(
        P,
        2,
        "Mass",
        &[
            "- If a given cell's mass is below 2, then other cells can transfer their particle into this cell.",
            "  - IF cell A's mass < 2",
            "    - THEN cell B can transfer into cell A, converting cell A's particle into energy within cell B",
            "- If a given cell's mass is lower than another cell's, that other cell is more likely to propose their particle into this cell.",
            "  - IF cell A's mass > 1 AND < cell B's mass",
            "    - THEN cell B is more likely to propose into cell A",
        ],
        sim(b_mass, ARROWS | PROPOSALS | ENERGY),
    ),
    item(
        P,
        3,
        "Mass of 0",
        &["- Vacuum", "- Light", "- Quicksand", "  - Falls according to gravity at the max speed."],
        sim(b_accept, ARROWS | MASS),
    ),
    // Ideation: Mind the anti-patterns.
    item(
        A,
        0,
        "-> frames of reference",
        &[
            "- It's possible and valid to state things relative the primitive pieces or relative the perspective.",
            "  - With a large-scale simulation, reality relative the perspective is more relevant than the pieces.",
            "  - That implies speaking in relative terms, relative speed, scale, distance, etc.",
        ],
        sim(b_ball_pit, 0),
    ),
    item(
        A,
        1,
        "\"a triangular lattice is incompatible with the concept of 'straight down'\"",
        &[
            "- This is stated relative the primitive pieces, but in almost all cases we're speaking",
            "  - relative our perspective; the scale we're speaking relative to has emergent properties, from the neighborhood to the simulation world.",
            "- The toy example is this:",
            "  \"Given a simulated world with a typical physics built on a triangular lattice, will you or will you not be able to jam a 'straight' stick into the ground and have it pointing 'down'?\"",
            "  - Of course the stick can be 'straight', it can point 'down', and the stick jammed into the ground can point 'straight down'. Because we're speaking relative the observer; also scale, meaning.",
        ],
        sim(b_straight, 0),
    ),
    item(
        A,
        1,
        "\"this thing is moving at 1 cell per tick, but that's not fast enough\"",
        &[
            "- This statement is neglecting the effect of our perspective - if we were to raise the rate of render relative the rate of simulation, the simulation would go 'faster'. They might need to incorporate into their simulation's physics a conception of things which move at the maximum speed vs things which move at an arbitrary speed relative the max.",
        ],
        sim(b_speed, ARROWS | MOMENTUM),
    ),
    item(
        A,
        1,
        "\"the resolution of render is the resolution of the simulation.\"",
        &[
            "- It's easy to mistakenly assume that anything more or less than 'one pixel equals one cell' is odd, but that's not the case. The relevant frame of reference is our perspective, and once we recognize that we can see that there's actually much room for art in between the resolution we render at and the resolution we simulate. Like extrapolation, interpolation, smoothing, etc.",
        ],
        Show::Resolution { build: b_ball_pit },
    ),
];

// The exhibits' lattices.

fn fill(w: &mut World, m: Material) {
    for y in 0..w.height() {
        for x in 0..w.width() {
            w.paint(x, y, m);
        }
    }
}

/// A particle of `m` at `(x, y)`, moving along `heading` (odd, clockwise from up) at `momentum`.
fn set(w: &mut World, x: i32, y: i32, m: Material, heading: u16, momentum: u8) {
    let s = w.cell(x, y);
    w.put(x, y, State { material: m, velocity: Velocity { heading, momentum }, proposal: None, ..s });
}

/// A heading just right of straight right, and of straight down.
const RIGHT: u16 = 97;
const DOWN: u16 = 193;

fn b_neighborhood() -> World {
    demo::build(1)
}

fn b_sand_onto_water() -> World {
    let mut w = World::new(7, 7);
    for y in 4..7 {
        for x in 0..7 {
            w.paint(x, y, Material::Water);
        }
    }
    for x in 2..5 {
        w.paint(x, 0, Material::Sand);
        w.paint(x, 1, Material::Sand);
    }
    w
}

fn b_ball_pit() -> World {
    let mut w = World::new(14, 10);
    for y in 0..4 {
        for x in 0..4 {
            w.paint(x, y, Material::Sand);
            w.paint(x + 10, y, Material::Water);
        }
        for x in 5..9 {
            w.paint(x, y + 3, Material::Air);
        }
    }
    w
}

/// The small lattice the first exhibits sit on.
const SMALL: i32 = 4;

/// Three particles, as they stand after one phase.
fn b_cell() -> World {
    let mut w = World::new(SMALL, SMALL);
    set(&mut w, 1, 0, Material::Sand, DOWN, 40);
    w.paint(0, 3, Material::Water);
    set(&mut w, 3, 2, Material::Air, 33, 20);
    w.step();
    w
}

/// The particle exhibit's particles, in A1, A2, A3.
const PARTICLES: [Material; 3] = [Material::Water, Material::Sand, Material::Air];

/// Sand over air, after the phase in which the air below authored a proposal to take it, and with
/// the air still in the sand's tripling: the first such start, preferring one the sand will accept.
fn b_proposal() -> World {
    let mut found = None;
    for heading in (161..=225).step_by(2) {
        for momentum in (0..=100).step_by(5) {
            let mut w = World::new(1, 3);
            set(&mut w, 0, 0, Material::Sand, heading, momentum);
            w.paint(0, 1, Material::Air);
            w.paint(0, 2, Material::Air);
            w.step();
            let o = w.cell(0, 0);
            let Some(side) = o.velocity.side_of(Dir::Down) else { continue };
            if o.material != Material::Sand || w.cell(0, 1).proposal != Some(Dir::Up) {
                continue;
            }
            let near = |d: Dir| seen(&w, sim::neighbor(0, 0, d));
            if choice(&w.physics, &o, &near(o.velocity.ccw()), &near(o.velocity.cw()))
                == Some((side, Verdict::Accepted))
            {
                return w;
            }
            found.get_or_insert(w);
        }
    }
    found.expect("the air below authors a proposal to sand closing on it")
}

/// The neighborhood exhibit's roots, in turn.
const ROOTS: [(i32, i32); 3] = [(1, 1), (0, 0), (2, 2)];

fn b_column() -> World {
    let mut w = World::new(3, 24);
    for x in 0..3 {
        w.paint(x, 23, Material::Slate);
    }
    w.paint(1, 0, Material::Sand);
    w
}

fn b_throw() -> World {
    let mut w = World::new(18, 10);
    for x in 0..18 {
        w.paint(x, 9, Material::Slate);
    }
    set(&mut w, 1, 8, Material::Sand, 49, 70);
    w
}

fn b_accept() -> World {
    let mut w = World::new(3, 4);
    w.paint(1, 0, Material::Sand);
    w
}

fn b_reject() -> World {
    let mut w = World::new(5, 6);
    for x in 0..5 {
        w.paint(x, 5, Material::Slate);
    }
    w.paint(2, 4, Material::Water);
    w.paint(2, 3, Material::Water);
    set(&mut w, 2, 0, Material::Sand, DOWN, 40);
    w
}

fn b_cradle() -> World {
    let mut w = World::new(13, 4);
    fill(&mut w, Material::Air);
    for x in 0..13 {
        w.paint(x, 3, Material::Slate);
    }
    for x in 4..10 {
        w.paint(x, 2, Material::Water);
    }
    set(&mut w, 1, 2, Material::Water, RIGHT, 60);
    w
}

fn b_selection() -> World {
    let mut w = World::new(11, 8);
    for x in (1..11).step_by(2) {
        w.paint(x, 0, Material::Sand);
    }
    w
}

fn b_air_vacuum() -> World {
    let mut w = World::new(9, 7);
    w.paint(0, 0, Material::Air);
    w.paint(1, 0, Material::Air);
    w
}

/// Sand at the top of a layer of air, over a pool of water: both of the doc's mass rules in turn.
fn b_mass() -> World {
    let mut w = World::new(7, 10);
    for y in 2..6 {
        for x in 0..7 {
            w.paint(x, y, Material::Air);
        }
    }
    for y in 6..10 {
        for x in 0..7 {
            w.paint(x, y, Material::Water);
        }
    }
    for y in 0..2 {
        for x in 2..5 {
            w.paint(x, y, Material::Sand);
        }
    }
    w
}

fn b_straight() -> World {
    let mut w = World::new(11, 22);
    for x in 0..11 {
        w.paint(x, 21, Material::Slate);
    }
    for y in 0..8 {
        w.paint(5, y, Material::Sand);
    }
    w
}

fn b_speed() -> World {
    let mut w = World::new(5, 22);
    for x in 0..5 {
        w.paint(x, 21, Material::Slate);
    }
    set(&mut w, 1, 0, Material::Sand, DOWN, 0);
    set(&mut w, 3, 0, Material::Sand, DOWN, 95);
    w
}

/// The brush's lattice: an empty bin on a slate floor.
fn b_brush() -> World {
    let mut w = World::new(17, 12);
    for x in 0..17 {
        w.paint(x, 11, Material::Slate);
    }
    w
}

/// The turning exhibit's lattice: one grain in the center, its heading set each frame.
const TURN: (i32, i32) = (1, 1);

fn b_turning() -> World {
    let mut w = World::new(SMALL, SMALL);
    w.paint(TURN.0, TURN.1, Material::Sand);
    w
}

// The zoo.

/// A navigator row: a section's heading, or an item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Group(&'static str),
    Item(usize),
}

fn rows() -> Vec<Row> {
    let mut out = Vec::new();
    let mut last = "";
    for (i, item) in ITEMS.iter().enumerate() {
        if item.group != last {
            out.push(Row::Group(item.group));
            last = item.group;
        }
        out.push(Row::Item(i));
    }
    out
}

/// What a drag is scrolling.
#[derive(Clone, Copy, PartialEq)]
enum Scroll {
    Nav(Vec2),
    Caption(Vec2),
}

pub struct Zoo {
    pub index: usize,
    /// The chosen exhibit's lattices (two for a twin), and which exhibit they were built for.
    pub runs: Vec<Demo>,
    built: Option<usize>,
    /// The navigator's and the caption's scroll, in pixels, and the drag scrolling one of them.
    scroll: f32,
    caption_scroll: f32,
    dragging: Option<Scroll>,
    /// Seconds since the exhibit was chosen: the turning heading's and the brush's clock.
    time: f32,
    /// What the last tap on a cell did.
    tapped: Option<String>,
    /// The caption's whole height as last laid out (it needs the font to measure).
    caption_full: f32,
    brush: Brush,
    /// The lattice exhibit's drawing (hexagons, bricks, graph) and the cell exhibit's chosen cell.
    mode: usize,
    chosen: usize,
}

/// Where the zoo's parts go.
#[derive(Clone, Copy, Debug, Default)]
pub struct Areas {
    pub nav: Rect,
    pub caption: Rect,
    /// The lattices' room (split in two for a twin).
    pub lattice: Rect,
    pub hud: Rect,
    pub bar: Rect,
}

impl Default for Zoo {
    fn default() -> Self {
        Zoo {
            index: 0,
            runs: Vec::new(),
            built: None,
            scroll: 0.0,
            caption_scroll: 0.0,
            dragging: None,
            time: 0.0,
            tapped: None,
            caption_full: 0.0,
            brush: Brush::default(),
            mode: 0,
            chosen: 0,
        }
    }
}

fn portrait(s: Screen) -> bool {
    s.size.y > s.size.x
}

/// Text sizes in ems, smaller on a phone held upright.
fn nav_text(s: Screen) -> f32 {
    if portrait(s) { 0.68 } else { 0.72 }
}

fn caption_text(s: Screen) -> f32 {
    if portrait(s) { 0.7 } else { 0.85 }
}

const NAV_LINE: f32 = 1.3;
const CAPTION_LINE: f32 = 1.25;
const DOC_INK: u32 = 0xeeeef2;
const NOTE_INK: u32 = 0x8fd3e6;
const MUTED: u32 = 0x8a8f9c;
const PANEL: u32 = 0x11141b;

impl Zoo {
    pub fn item(&self) -> &'static Item {
        &ITEMS[self.index.min(ITEMS.len() - 1)]
    }

    fn overlay(&self) -> u32 {
        match self.item().show {
            Show::Sim { overlay, .. } => overlay,
            Show::Turning => ARROWS | TRIPLING,
            Show::Brush => ARROWS,
            _ => 0,
        }
    }

    /// The cell whose neighborhood the renderer lights, if any.
    pub fn focus(&self) -> Option<(i32, i32)> {
        match self.item().show {
            Show::Sim { focus, .. } => focus,
            Show::Turning => Some(TURN),
            Show::Neighborhood => Some(self.root()),
            _ => None,
        }
    }

    /// The neighborhood exhibit's root: each in turn, a second and a half apiece.
    fn root(&self) -> (i32, i32) {
        ROOTS[(self.time / 1.5) as usize % ROOTS.len()]
    }

    /// The small exhibits: a small lattice, given room around it for outlines.
    fn small(&self) -> bool {
        matches!(
            self.item().show,
            Show::Lattice | Show::Neighborhood | Show::Turning | Show::Cell | Show::Particle | Show::Proposal
        )
    }

    /// Whether the renderer draws the lattice's cells (the graph drawing doesn't).
    pub fn draws_cells(&self) -> bool {
        !(matches!(self.item().show, Show::Lattice) && self.mode == 2)
    }

    /// The cells holding a particle, top to bottom: the cell exhibit's choices.
    fn substance(&self) -> Vec<(i32, i32)> {
        let Some(run) = self.runs.first() else { return Vec::new() };
        let w = run.world();
        (0..w.height())
            .flat_map(|y| (0..w.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| w.material(x, y) != Material::Vacuum)
            .collect()
    }

    /// The buttons under the lattice, when the exhibit has a choice instead of stepping.
    fn choices(&self) -> Vec<String> {
        match self.item().show {
            Show::Lattice => ["Hexagons", "Bricks", "Graph"].map(String::from).to_vec(),
            Show::Cell => {
                let w = self.runs.first().map(|r| r.world());
                self.substance().iter().map(|&(x, y)| format!("{:?}", w.unwrap().material(x, y))).collect()
            }
            Show::Particle => (0..3).map(|x| marks::name((x, 0))).collect(),
            _ => Vec::new(),
        }
    }

    fn choice(&self) -> usize {
        if matches!(self.item().show, Show::Lattice) { self.mode } else { self.chosen }
    }

    fn stepped(&self) -> bool {
        matches!(self.item().show, Show::Sim { .. } | Show::Resolution { .. } | Show::Brush)
    }

    /// The brush's ghost, while it is pending over the brush exhibit's lattice.
    pub fn ghost(&self) -> Option<Placed> {
        matches!(self.item().show, Show::Brush).then(|| self.brush.ghost()).flatten()
    }

    /// Builds the chosen exhibit's lattices, if they aren't built yet.
    pub fn ensure(&mut self) {
        if self.built == Some(self.index) {
            return;
        }
        self.built = Some(self.index);
        self.time = 0.0;
        self.tapped = None;
        self.caption_scroll = 0.0;
        self.brush.cancel();
        self.chosen = 0;
        self.runs = match self.item().show {
            Show::Sim { build, .. } => vec![Demo::of(build())],
            Show::Resolution { build } => vec![Demo::of(build()), Demo::of(build())],
            Show::Turning => vec![Demo::of(b_turning())],
            Show::Lattice | Show::Neighborhood => vec![Demo::of(World::new(SMALL, SMALL))],
            Show::Cell => vec![Demo::of(b_cell())],
            Show::Particle => vec![Demo::of(World::new(3, 1))],
            Show::Proposal => vec![Demo::of(b_proposal())],
            Show::Brush => {
                let mut d = Demo::of(b_brush());
                d.playing = true;
                vec![d]
            }
            Show::Note(_) | Show::Heading => Vec::new(),
        };
    }

    /// Time passes: the turning heading turns, the held brush stamps, the lattices play.
    pub fn advance(&mut self, dt: f32, rate: f32, physics: sim::kinetic::Physics, hold: (f32, f32)) {
        self.time += dt;
        if matches!(self.item().show, Show::Turning)
            && let Some(run) = self.runs.first_mut()
        {
            // A sixth of a turn every two seconds, through odd headings only.
            let h = ((self.time * 32.0) as u32 * 2 + 1) % 384;
            let w = &mut run.kinetic.world;
            let s = w.cell(TURN.0, TURN.1);
            w.put(TURN.0, TURN.1, State { velocity: Velocity { heading: h as u16, momentum: 60 }, ..s });
            return;
        }
        if !self.stepped() {
            return;
        }
        let held = self.brush.held(self.time, hold.0, hold.1);
        self.stamp(&held);
        for run in &mut self.runs {
            run.advance(dt, rate, physics);
        }
    }

    fn stamp(&mut self, placed: &[Placed]) {
        if let (false, Show::Brush, Some(run)) = (placed.is_empty(), self.item().show, self.runs.first_mut()) {
            let stamps: Vec<Stamp> =
                placed.iter().map(|&p| Stamp { shape: Shape::Polyhex(p), material: Material::Sand }).collect();
            run.kinetic.stamp(&stamps);
        }
    }

    /// A raw pointer event, for the brush exhibit: `aimed` is where the ghost goes for it.
    pub fn pointer(&mut self, p: Pointer, aimed: Vec2, fits: &[Fit], size: i32) {
        if !matches!(self.item().show, Show::Brush) {
            return;
        }
        let Some(fit) = fits.first() else { return };
        match p.phase {
            PointerPhase::Down => {
                let cell = fit.rect().contains(p.pos).then(|| fit.cell_at(aimed));
                self.brush.down(p.id, cell, size, self.time);
            }
            PointerPhase::Move => self.brush.moved(p.id, fit.cell_at(aimed)),
            PointerPhase::Up => {
                if let Some(placed) = self.brush.up(p.id) {
                    self.stamp(&[placed]);
                }
            }
            PointerPhase::Cancel => self.brush.cancel(),
        }
    }

    /// A right click: the brush's pending ghost goes, unstamped.
    pub fn secondary(&mut self) {
        self.brush.cancel();
    }

    /// The caption's most height: the rest of the view is the lattice's.
    fn caption_room(s: Screen, view: Rect) -> f32 {
        view.size.y * if portrait(s) { 0.34 } else { 0.42 }
    }

    /// Lays the zoo out in `screen`. Upright, it is the wide layout turned a quarter clockwise:
    /// the navigator on top, the controls still at the bottom.
    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.75);
        let upright = portrait(s);
        let bar_h = if self.stepped() || self.small() { s.em(2.75) } else { 0.0 };
        let (nav, view) = if upright {
            let nav = Rect::new(Vec2::splat(g), Vec2::new(s.size.x - 2.0 * g, s.vh(27.0)));
            let min = Vec2::new(g, nav.max().y + g);
            (nav, Rect::new(min, s.size - Vec2::splat(g) - min))
        } else {
            let nav_w = s.vw(16.0).clamp(s.em(9.0), s.em(13.0));
            let nav = Rect::new(Vec2::splat(g), Vec2::new(nav_w, s.size.y - 2.0 * g));
            let min = Vec2::new(nav.max().x + g, g);
            (nav, Rect::new(min, s.size - Vec2::splat(g) - min))
        };
        let caption = Rect::new(view.min, Vec2::new(view.size.x, self.caption_full.min(Self::caption_room(s, view))));
        let bar = Rect::new(
            Vec2::new(view.min.x, view.max().y - bar_h),
            Vec2::new((view.size.x - s.em(CONFIG_BUTTON)).max(s.em(10.0)), bar_h),
        );
        let hud_lines = [CARD, TAP].iter().filter(|&&f| self.overlay() & f != 0).count();
        let hud_h = s.em(1.2) * hud_lines as f32 * caption_text(s);
        let hud = Rect::new(Vec2::new(view.min.x, bar.min.y - g * 0.5 - hud_h), Vec2::new(view.size.x, hud_h));
        let top = caption.max().y + g;
        let lattice =
            Rect::new(Vec2::new(view.min.x, top), Vec2::new(view.size.x, (hud.min.y - g * 0.5 - top).max(0.0)));
        Areas { nav, caption, lattice, hud, bar }
    }

    /// Each lattice's fit: one, or two side by side (stacked when tall).
    pub fn fits(&self, a: &Areas, s: Screen, hex_px: f32) -> Vec<Fit> {
        let n = self.runs.len().max(1);
        let r = a.lattice;
        let label = if n > 1 { s.em(1.4) } else { 0.0 };
        let wide = r.size.x >= r.size.y;
        let coarse = matches!(self.item().show, Show::Resolution { .. });
        let bricks = matches!(self.item().show, Show::Lattice) && self.mode == 1;
        let r = match self.item().show {
            Show::Cell => inset(cell_split(r, s).0, 0.04),
            Show::Proposal => inset(cell_split(r, s).0, 0.1),
            Show::Particle => inset(particle_split(r, s).0, 0.12),
            _ if self.small() => inset(r, 0.16),
            _ => r,
        };
        self.runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                let w = run.world();
                let area = if n == 1 {
                    r
                } else if wide {
                    let pw = (r.size.x - s.em(1.0)) / n as f32;
                    Rect::new(
                        Vec2::new(r.min.x + i as f32 * (pw + s.em(1.0)), r.min.y + label),
                        Vec2::new(pw, r.size.y - label),
                    )
                } else {
                    let ph = (r.size.y - s.em(1.0)) / n as f32;
                    Rect::new(
                        Vec2::new(r.min.x, r.min.y + i as f32 * (ph + s.em(1.0)) + label),
                        Vec2::new(r.size.x, ph - label),
                    )
                };
                let px = if coarse { if i == 0 { 0.0 } else { COARSE_PX } } else { hex_px };
                Fit::new(w.width(), w.height(), area, None, px, bricks)
            })
            .collect()
    }

    fn nav_line(s: Screen) -> f32 {
        s.em(nav_text(s) * NAV_LINE)
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas, fits: &[Fit], s: Screen, physics: sim::kinetic::Physics) -> bool {
        if a.nav.contains(p) {
            let line = Self::nav_line(s);
            let i = ((p.y - a.nav.min.y + self.scroll) / line).floor();
            if i >= 0.0
                && let Some(Row::Item(j)) = rows().get(i as usize).copied()
                && !matches!(ITEMS[j].show, Show::Heading)
            {
                self.index = j;
                self.ensure();
            }
            return true;
        }
        let choices = self.choices();
        if let Some(i) = chooser(a.bar, choices.len(), s).iter().position(|r| r.contains(p)) {
            match self.item().show {
                Show::Lattice => self.mode = i,
                _ => self.chosen = i,
            }
            return true;
        }
        if matches!(self.item().show, Show::Particle)
            && let Some(fit) = fits.first()
            && let (x, 0) = fit.cell_at(p)
            && (0..3).contains(&x)
        {
            self.chosen = x as usize;
            return true;
        }
        if matches!(self.item().show, Show::Cell)
            && let Some(fit) = fits.first()
            && let Some(i) = self.substance().iter().position(|&c| c == fit.cell_at(p))
        {
            self.chosen = i;
            return true;
        }
        if self.stepped()
            && let Some(c) = demo::at(a.bar, s, p)
        {
            for run in &mut self.runs {
                run.press(c, physics);
            }
            if c == Control::Reset {
                self.tapped = None;
            }
            return true;
        }
        if self.overlay() & TAP != 0
            && let (Some(fit), Some(run)) = (fits.first(), self.runs.first_mut())
            && fit.rect().contains(p)
        {
            let (x, y) = fit.cell_at(p);
            if run.world().in_bounds(x, y) {
                run.kinetic.world.physics = physics;
                let before = run.world().phase(x, y);
                self.tapped = Some(if run.update_cell(x, y) {
                    format!("Cell ({x}, {y}) advanced from phase {before} to {}.", before + 1)
                } else {
                    format!("Cell ({x}, {y}) waits at phase {before}: a neighbor is behind it.")
                });
            }
            return true;
        }
        false
    }

    pub fn drag_start(&mut self, p: Vec2, a: &Areas) {
        if a.nav.contains(p) {
            self.dragging = Some(Scroll::Nav(p));
        } else if a.caption.contains(p) {
            self.dragging = Some(Scroll::Caption(p));
        }
    }

    pub fn drag(&mut self, p: Vec2, a: &Areas, s: Screen) {
        match self.dragging {
            Some(Scroll::Nav(last)) => {
                let room = (rows().len() as f32 * Self::nav_line(s) - a.nav.size.y).max(0.0);
                self.scroll = (self.scroll + last.y - p.y).clamp(0.0, room);
                self.dragging = Some(Scroll::Nav(p));
            }
            Some(Scroll::Caption(last)) => {
                let room = (self.caption_full - a.caption.size.y).max(0.0);
                self.caption_scroll = (self.caption_scroll + last.y - p.y).clamp(0.0, room);
                self.dragging = Some(Scroll::Caption(p));
            }
            None => {}
        }
    }

    pub fn drag_end(&mut self) {
        self.dragging = None;
    }

    /// Draws the navigator, the caption, the overlays on the lattices, the readouts and the bar.
    pub fn draw(&mut self, shapes: &mut Shapes, a: &Areas, fits: &[Fit], s: Screen) {
        shapes.view = View::PIXELS;
        self.draw_nav(shapes, a, s);
        self.caption_full = draw_caption(shapes, self.item(), a.caption, self.caption_scroll, s);
        let item = self.item();
        if let Show::Note(note) = item.show {
            let c = a.lattice.center();
            shapes.text(c, s.em(1.0), note, rgba(NOTE_INK, 0.9));
            return;
        }
        let overlay = self.overlay();
        let focus = self.focus();
        for (i, (run, fit)) in self.runs.iter().zip(fits).enumerate() {
            let mut marks = cell_marks(run.world(), overlay, focus);
            marks.extend(self.marks(run.world()));
            marks::draw(shapes, fit, &marks, self.time);
            self.draw_cell_panel(shapes, run.world(), a, s);
            let label = match item.show {
                Show::Resolution { .. } => {
                    Some(if i == 0 { "Pixels per hexagon: the screen's" } else { "Pixels per hexagon: 5" })
                }
                _ => None,
            };
            if let Some(label) = label {
                let at = Vec2::new(fit.rect().center().x, fit.origin.y - s.em(0.7));
                shapes.text(at, s.em(0.85), label, rgb(MUTED));
            }
        }
        // Readouts.
        let mut lines: Vec<(String, u32)> = Vec::new();
        if let Some(run) = self.runs.first() {
            let w = run.world();
            if overlay & CARD != 0
                && let Some((x, y)) = focus
            {
                lines.push((card(w, x, y), DOC_INK));
            }
            if overlay & TAP != 0 {
                let t = self.tapped.clone().unwrap_or_else(|| "Tap a cell to update it alone.".to_string());
                lines.push((t, NOTE_INK));
            }
        }
        let size = s.em(caption_text(s));
        for (i, (line, color)) in lines.iter().enumerate() {
            let y = a.hud.min.y + (i as f32 + 0.5) * s.em(1.2) * caption_text(s);
            left_text(
                shapes,
                Vec2::new(a.hud.min.x, y),
                size,
                &fit_text(shapes, line, size, a.hud.size.x),
                rgb(*color),
            );
        }
        if self.stepped()
            && let Some(run) = self.runs.first()
        {
            demo::draw_bar(shapes, run, a.bar, s);
        }
        let choices = self.choices();
        for (i, (r, label)) in chooser(a.bar, choices.len(), s).iter().zip(&choices).enumerate() {
            let on = i == self.choice();
            let corner = s.em(0.6).min(r.size.y * 0.5);
            shapes
                .rounded_rect(r.center(), r.size, corner, rgb(if on { 0x2a3142 } else { 0x1b1f2a }))
                .outline(s.em(0.08), rgba(INK, if on { 0.6 } else { 0.18 }));
            let size = s.em(1.0).min(r.size.y * 0.4).min(r.size.x * 0.85 / shapes.text_width(1.0, label).max(0.01));
            shapes.text(r.center(), size, label, rgba(INK, if on { 1.0 } else { 0.7 }));
        }
    }

    /// What the small exhibits point at on their lattice.
    fn marks(&self, w: &World) -> Vec<Mark> {
        let all = || (0..w.height()).flat_map(move |y| (0..w.width()).map(move |x| (x, y)));
        match self.item().show {
            Show::Lattice if self.mode == 2 => {
                // The graph: a node per cell, an edge to each neighbor on the lattice, each once.
                let edges = all().flat_map(|a| Dir::ALL.map(move |d| (a, sim::neighbor(a.0, a.1, d))));
                let edges = edges.filter(|&(a, b)| w.in_bounds(b.0, b.1) && (b.1, b.0) > (a.1, a.0));
                let edges = edges.map(|(a, b)| marks::link(a, b, Paint::Faded(INK, 0.55)));
                let nodes = all().map(|at| Mark::Dot { at, paint: Paint::Solid(INK), radius: 0.14 });
                edges.chain(nodes).collect()
            }
            Show::Lattice => {
                // Each cell faintly, so the cells read apart; the lattice's edge clearly.
                let cells =
                    all().map(|at| Mark::Outline { cells: vec![at], paint: Paint::Faded(INK, 0.22), weight: 0.03 });
                cells.chain([marks::outline(all(), Paint::Solid(INK))]).collect()
            }
            Show::Neighborhood => {
                let root = self.root();
                vec![marks::outline(marks::neighborhood(root), HIGHLIGHT), marks::dot(root, HIGHLIGHT)]
            }
            Show::Cell => self.chosen_cell().map(|at| marks::outline([at], HIGHLIGHT)).into_iter().collect(),
            Show::Particle => {
                let mut out = vec![Mark::Axes { cols: 3, rows: 1 }];
                for (x, &m) in PARTICLES.iter().enumerate() {
                    let at = (x as i32, 0);
                    if x == self.chosen {
                        out.push(Mark::Dot { at, paint: Paint::Solid(GOLD), radius: 0.5 });
                    }
                    out.push(Mark::Dot { at, paint: Paint::Solid(marks::material_color(m)), radius: 0.42 });
                }
                out
            }
            Show::Proposal => {
                let o = w.cell(0, 0);
                vec![
                    Mark::Axes { cols: 1, rows: 3 },
                    Mark::Outline { cells: vec![(0, 1)], paint: Paint::Solid(CYAN), weight: 0.1 },
                    Mark::Outline { cells: vec![(0, 0)], paint: Paint::Solid(GOLD), weight: 0.1 },
                    Mark::Arrow { at: (0, 0), velocity: o.velocity, lit: true },
                ]
            }
            _ => Vec::new(),
        }
    }

    /// The cell exhibit's chosen cell.
    fn chosen_cell(&self) -> Option<(i32, i32)> {
        let cells = self.substance();
        cells.get(self.chosen.min(cells.len().saturating_sub(1))).copied()
    }

    /// The cell exhibit's panel: what the chosen cell holds.
    fn draw_cell_panel(&self, shapes: &mut Shapes, w: &World, a: &Areas, s: Screen) {
        match (self.item().show, self.chosen_cell()) {
            (Show::Cell, Some((x, y))) => draw_panel(shapes, cell_split(a.lattice, s).1, &cell_rows(w, x, y), s),
            (Show::Proposal, _) => draw_panel(shapes, cell_split(a.lattice, s).1, &proposal_rows(w), s),
            (Show::Particle, _) => self.draw_particle_text(shapes, particle_split(a.lattice, s).1, s),
            _ => {}
        }
    }

    /// The particle row as text: each cell by name, and the particle it holds.
    fn draw_particle_text(&self, shapes: &mut Shapes, r: Rect, s: Screen) {
        shapes.rounded_rect(r.center(), r.size, s.em(0.4), rgb(PANEL));
        let col = r.size.x / 3.0;
        let size = s.em(caption_text(s)).min(r.size.y / 3.2);
        for (x, &m) in PARTICLES.iter().enumerate() {
            let chosen = x == self.chosen;
            let left = r.min.x + col * x as f32 + s.em(0.8);
            let room = col - s.em(1.0);
            let mid = r.center().y;
            let ink = if chosen { rgb(GOLD) } else { rgb(DOC_INK) };
            let cell = format!("Cell {}:", marks::name((x as i32, 0)));
            left_text(shapes, Vec2::new(left, mid - size * 0.75), size, &fit_text(shapes, &cell, size, room), ink);
            let particle = format!("Particle: {m:?}");
            let color = if chosen { rgb(GOLD) } else { rgb(NOTE_INK) };
            left_text(
                shapes,
                Vec2::new(left, mid + size * 0.75),
                size,
                &fit_text(shapes, &particle, size, room),
                color,
            );
        }
    }

    fn draw_nav(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let r = a.nav;
        shapes.rounded_rect(r.center(), r.size, s.em(0.4), rgb(PANEL));
        let line = Self::nav_line(s);
        let size = s.em(nav_text(s));
        for (i, row) in rows().into_iter().enumerate() {
            let y = r.min.y + (i as f32 + 0.5) * line - self.scroll;
            if y < r.min.y + line * 0.4 || y > r.max().y - line * 0.4 {
                continue;
            }
            match row {
                Row::Group(g) => {
                    let x = r.min.x + s.em(0.5);
                    let room = r.max().x - x - s.em(0.3);
                    left_text(
                        shapes,
                        Vec2::new(x, y),
                        size,
                        &fit_text(shapes, &g.to_uppercase(), size, room),
                        rgb(MUTED),
                    );
                }
                Row::Item(j) => {
                    let item = &ITEMS[j];
                    let x = r.min.x + s.em(0.9 + 0.55 * item.depth.min(4) as f32);
                    let chosen = j == self.index;
                    if chosen {
                        let h = Rect::new(
                            Vec2::new(r.min.x + s.em(0.2), y - line * 0.5),
                            Vec2::new(r.size.x - s.em(0.4), line),
                        );
                        shapes.rounded_rect(h.center(), h.size, s.em(0.3), rgb(0x2a3142));
                    }
                    let room = r.max().x - x - s.em(0.3);
                    let color = match item.show {
                        Show::Heading => rgba(MUTED, 0.9),
                        _ if chosen => rgb(DOC_INK),
                        _ => rgba(DOC_INK, 0.72),
                    };
                    left_text(shapes, Vec2::new(x, y), size, &fit_text(shapes, item.title, size, room), color);
                }
            }
        }
        // The scroll's place, when the list is longer than the panel.
        let full = rows().len() as f32 * line;
        scrollbar(shapes, r, self.scroll, full, s);
    }
}

/// A thin bar at `r`'s right edge showing where `scroll` sits in `full`, if it overflows.
fn scrollbar(shapes: &mut Shapes, r: Rect, scroll: f32, full: f32, s: Screen) {
    if full <= r.size.y + 1.0 {
        return;
    }
    let h = r.size.y * r.size.y / full;
    let y = r.min.y + (r.size.y - h) * scroll / (full - r.size.y);
    let w = s.em(0.18);
    shapes.rounded_rect(Vec2::new(r.max().x - w, y + h * 0.5), Vec2::new(w, h), w * 0.5, rgba(INK, 0.25));
}

/// `r` shrunk by `f` of its size on every side.
fn inset(r: Rect, f: f32) -> Rect {
    let m = r.size * f;
    Rect::new(r.min + m, r.size - 2.0 * m)
}

/// The cell exhibit's room: the lattice, and the panel beside it (below it, upright).
fn cell_split(r: Rect, s: Screen) -> (Rect, Rect) {
    let g = s.em(0.75);
    if r.size.x >= s.em(26.0) {
        let w = (r.size.x - g) * 0.42;
        (
            Rect::new(r.min, Vec2::new(w, r.size.y)),
            Rect::new(Vec2::new(r.min.x + w + g, r.min.y), Vec2::new(r.size.x - w - g, r.size.y)),
        )
    } else {
        let h = (r.size.y - g) * 0.4;
        (
            Rect::new(r.min, Vec2::new(r.size.x, h)),
            Rect::new(Vec2::new(r.min.x, r.min.y + h + g), Vec2::new(r.size.x, r.size.y - h - g)),
        )
    }
}

/// The particle exhibit's room: the row of cells, and its text below.
fn particle_split(r: Rect, s: Screen) -> (Rect, Rect) {
    let h = s.em(4.5).min(r.size.y * 0.4);
    let g = s.em(0.75);
    (
        Rect::new(r.min, Vec2::new(r.size.x, r.size.y - h - g)),
        Rect::new(Vec2::new(r.min.x, r.max().y - h), Vec2::new(r.size.x, h)),
    )
}

/// The published state at a cell, or bedrock past the lattice's edge, as the update cycle reads it.
fn seen(w: &World, (x, y): (i32, i32)) -> State {
    if w.in_bounds(x, y) { w.cell(x, y) } else { State::BEDROCK }
}

/// A cell's name, or where it lies past the edge.
fn named(w: &World, at: (i32, i32)) -> String {
    if w.in_bounds(at.0, at.1) { marks::name(at) } else { "off the lattice".into() }
}

/// The proposal exhibit's proposal (B1's, for A1's sand), field by field, filled in as the update
/// cycle fills them: its inputs, then its conditions and effects.
fn proposal_rows(w: &World) -> Vec<(String, String)> {
    let (origin, target) = ((0, 0), (0, 1));
    let (o, t) = (w.cell(0, 0), w.cell(0, 1));
    let physics = &w.physics;
    let to = Dir::Down; // the target, from the origin
    let side = o.velocity.side_of(to);
    let slot = |s: Side| if side == Some(s) { marks::name(target) } else { "nil".into() };
    let other = side.map(|s| if s == Side::Cw { Side::Ccw } else { Side::Cw });
    let other_at = other.map(|s| sim::neighbor(0, 0, o.velocity.target(s)));
    let (ccw, cw) = (o.velocity.ccw(), o.velocity.cw());
    let pick = choice(physics, &o, &seen(w, sim::neighbor(0, 0, ccw)), &seen(w, sim::neighbor(0, 0, cw)));
    let verdict = match pick {
        Some((s, v)) if Some(s) == side => format!("{v:?}: A1 chooses B1"),
        Some((_, v)) => format!("{v:?}: A1 chooses its other target"),
        None => "none".into(),
    };
    let yes = |b: bool| if b { "yes" } else { "no" }.to_string();
    vec![
        ("Origin".into(), format!("{}: {:?}", marks::name(origin), o.material)),
        ("  velocity".into(), format!("heading {} of 384, momentum {}", o.velocity.heading, o.velocity.momentum)),
        ("Authored by".into(), format!("{}, the target: {:?}", marks::name(target), t.material)),
        ("IDs".into(), format!("({}, CW {}, CCW {})", marks::name(origin), slot(Side::Cw), slot(Side::Ccw))),
        ("Committed".into(), format!("{}'s capacity: it stays, to be displaced", marks::name(target))),
        ("Verdict".into(), format!("next evaluate: {verdict}")),
        (
            "  other target".into(),
            other_at.map_or("none".into(), |at| format!("{}: bedrock, always rejected", named(w, at))),
        ),
        ("Conditions".into(), String::new()),
        (
            "  IF B1 can take it".into(),
            format!("{:?} into {:?}: {}", o.material, t.material, yes(physics.transfers(o.material, t.material))),
        ),
        ("  IF its speed pays".into(), format!("moving down: {}", yes(physics.climbs(o.material, o.velocity, to)))),
        ("Effects".into(), String::new()),
        ("  accepted".into(), "sand moves into B1; B1's air becomes energy in A1".into()),
        ("  rejected".into(), "sand deflects off B1, trading momentum by mass".into()),
    ]
}

/// `n` buttons across the bar.
fn chooser(bar: Rect, n: usize, s: Screen) -> Vec<Rect> {
    if n == 0 || bar.size.y <= 0.0 {
        return Vec::new();
    }
    let gap = s.em(0.5);
    let w = ((bar.size.x - gap * (n - 1) as f32) / n as f32).min(s.em(9.0));
    let total = w * n as f32 + gap * (n - 1) as f32;
    let x0 = bar.min.x + (bar.size.x - total) * 0.5;
    (0..n).map(|i| Rect::new(Vec2::new(x0 + i as f32 * (w + gap), bar.min.y), Vec2::new(w, bar.size.y))).collect()
}

/// What a cell holds, by the doc's names, a row each; sub-rows start with two spaces.
fn cell_rows(w: &World, x: i32, y: i32) -> Vec<(String, String)> {
    let c = w.cell(x, y);
    let m = c.material;
    let mut rows = vec![("Position".to_string(), format!("({x}, {y})")), ("Phase".into(), w.phase(x, y).to_string())];
    let held = m != Material::Vacuum;
    rows.push(("Live particles".into(), if held { "1".into() } else { "0".into() }));
    if held {
        rows.push(("  material".into(), format!("{m:?} (mass {})", w.physics.mass(m))));
        rows.push(("  heading".into(), format!("{} of 384", c.velocity.heading)));
        rows.push(("  momentum".into(), c.velocity.momentum.to_string()));
    }
    rows.push(("Live contracts".into(), if c.proposal.is_some() { "1".into() } else { "0".into() }));
    if let Some(d) = c.proposal {
        rows.push(("  proposal".into(), format!("origin {d:?}, target this cell")));
    }
    rows.push(("Active Fields".into(), "0".into()));
    rows.push(("Seed".into(), format!("{:08x}", c.seed)));
    rows.push(("Published state".into(), "the above, shared".into()));
    rows.push(("  energy".into(), c.energy.to_string()));
    rows.push(("Live state".into(), "the above".into()));
    rows
}

/// A panel of name / value rows.
fn draw_panel(shapes: &mut Shapes, r: Rect, rows: &[(String, String)], s: Screen) {
    shapes.rounded_rect(r.center(), r.size, s.em(0.4), rgb(PANEL));
    let pad = s.em(0.7);
    let indent = s.em(0.9);
    // The text shrinks until the widest name and the widest value fit side by side.
    let names = rows.iter().map(|(n, _)| shapes.text_width(1.0, n.trim_start()));
    let names = names.fold(0.0, f32::max);
    let values = rows.iter().map(|(_, v)| shapes.text_width(1.0, v)).fold(0.0, f32::max);
    let gap = s.em(0.8);
    let line = (r.size.y - s.em(1.0)) / rows.len().max(1) as f32;
    let size =
        s.em(caption_text(s)).min(line / 1.3).min((r.size.x - 2.0 * pad - gap - indent) / (names + values).max(0.01));
    let line = line.min(size * 1.45);
    let split = r.min.x + pad + indent + names * size + gap;
    for (i, (name, value)) in rows.iter().enumerate() {
        let y = r.min.y + s.em(0.5) + (i as f32 + 0.5) * line;
        let sub = name.starts_with("  ");
        let x = r.min.x + pad + if sub { s.em(0.9) } else { 0.0 };
        let name = name.trim_start();
        let color = if sub { rgb(MUTED) } else { rgb(DOC_INK) };
        left_text(shapes, Vec2::new(x, y), size, &fit_text(shapes, name, size, split - x - s.em(0.3)), color);
        let room = r.max().x - pad - split;
        left_text(shapes, Vec2::new(split, y), size, &fit_text(shapes, value, size, room), rgb(0x8fd3e6));
    }
}

/// The focus cell's published state, in a line.
fn card(w: &World, x: i32, y: i32) -> String {
    let c = w.cell(x, y);
    let proposal = c.proposal.map_or("none".to_string(), |d| format!("from {d:?}"));
    format!(
        "Center: {:?}, heading {}, momentum {}, free-flowing {}, seed {:04x}, proposal {proposal}, phase {}",
        c.material,
        c.velocity.heading,
        c.velocity.momentum,
        c.energy,
        c.seed & 0xffff,
        w.phase(x, y)
    )
}

/// Text whose left edge is at `at.x`, centered on `at.y`.
fn left_text(shapes: &mut Shapes, at: Vec2, size: f32, text: &str, color: [f32; 4]) {
    let w = shapes.text_width(size, text);
    shapes.text(Vec2::new(at.x + w * 0.5, at.y), size, text, color);
}

/// `text`, cut short with an ellipsis to fit `room`.
fn fit_text(shapes: &Shapes, text: &str, size: f32, room: f32) -> String {
    if shapes.text_width(size, text) <= room {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && shapes.text_width(size, &format!("{t}…")) > room {
        t.pop();
    }
    format!("{}…", t.trim_end())
}

/// Words wrapped into lines no wider than `room`.
fn wrap(shapes: &Shapes, text: &str, size: f32, room: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && shapes.text_width(size, &next) > room {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A line of the doc's words: how deep it sits, whether it starts a block (a bullet), its text.
pub fn parse(line: &str) -> (usize, bool, &str) {
    let text = line.trim_start_matches(' ');
    let level = (line.len() - text.len()) / 2;
    match text.strip_prefix("- ") {
        Some(rest) => (level + 1, true, rest),
        None => (level, false, text),
    }
}

/// The item's title, fixed, then the doc's words as an outline, scrolled by `scroll`: returns the
/// height it all takes unscrolled.
fn draw_caption(shapes: &mut Shapes, item: &Item, r: Rect, scroll: f32, s: Screen) -> f32 {
    let size = s.em(caption_text(s));
    let line = size * CAPTION_LINE;
    let ts = s.em(1.2 * caption_text(s));
    let title_h = line * 1.4;
    left_text(
        shapes,
        Vec2::new(r.min.x, r.min.y + line * 0.6),
        ts,
        &fit_text(shapes, item.title, ts, r.size.x),
        rgb(DOC_INK),
    );
    let indent = size * 1.1;
    let top = r.min.y + title_h;
    let mut y = top + line * 0.5 - scroll;
    for &block in item.doc {
        let (level, bullet, text) = parse(block);
        let x = r.min.x + indent * level as f32;
        if bullet && y > top && y < r.max().y {
            shapes.text(Vec2::new(x - indent * 0.55, y), size, "·", rgb(MUTED));
        }
        for l in wrap(shapes, text, size, r.size.x - (x - r.min.x) - s.em(0.4)) {
            if y > top && y < r.max().y {
                left_text(shapes, Vec2::new(x, y), size, &l, rgb(DOC_INK));
            }
            y += line;
        }
    }
    let full = y + scroll - line * 0.5 - r.min.y;
    let body = Rect::new(Vec2::new(r.min.x, top), Vec2::new(r.size.x, (r.max().y - top).max(0.0)));
    scrollbar(shapes, body, scroll, full - title_h, s);
    full
}

/// The overlays on one lattice.
/// The overlays an exhibit turns on, as marks; with a focus, cells outside its neighborhood dim.
fn cell_marks(w: &World, overlay: u32, focus: Option<(i32, i32)>) -> Vec<Mark> {
    let near = focus.map(marks::neighborhood);
    let lit = |at: (i32, i32)| near.as_ref().is_none_or(|n| n.contains(&at));
    let cells: Vec<(i32, i32)> = (0..w.height()).flat_map(|y| (0..w.width()).map(move |x| (x, y))).collect();
    let mut out = Vec::new();
    if overlay & PROPOSALS != 0 {
        for &(x, y) in &cells {
            if let Some(d) = w.cell(x, y).proposal {
                let paint = Paint::Faded(CYAN, if lit((x, y)) { 0.95 } else { 0.4 });
                out.push(Mark::Link { from: sim::neighbor(x, y, d), to: (x, y), paint, weight: 0.09, head: true });
            }
        }
    }
    for &(x, y) in &cells {
        let cell = w.cell(x, y);
        let moving = cell.material.moves() && cell.velocity.momentum > 0;
        if overlay & ARROWS != 0 && moving {
            out.push(Mark::Arrow { at: (x, y), velocity: cell.velocity, lit: lit((x, y)) });
        }
        let mut lines = Vec::new();
        if overlay & POSITION != 0 {
            lines.push(format!("{x},{y}"));
        }
        if overlay & PHASE != 0 {
            lines.push(w.phase(x, y).to_string());
        }
        if overlay & MOMENTUM != 0 && moving {
            lines.push(format!("p{}", cell.velocity.momentum));
        }
        if overlay & ENERGY != 0 && cell.energy > 0 {
            lines.push(format!("e{}", cell.energy));
        }
        if overlay & SEED != 0 {
            lines.push(format!("{:04x}", cell.seed & 0xffff));
        }
        if overlay & MASS != 0 {
            lines.push(format!("m{}", w.physics.mass(cell.material)));
        }
        if !lines.is_empty() {
            out.push(marks::text((x, y), lines));
        }
    }
    if overlay & TRIPLING != 0
        && let Some(origin) = focus
    {
        let v = w.cell(origin.0, origin.1).velocity;
        let tripling = marks::tripling(origin, v);
        out.push(Mark::Outline { cells: tripling.to_vec(), paint: HIGHLIGHT, weight: 0.09 });
        for (side, at) in [(Side::Ccw, tripling[1]), (Side::Cw, tripling[2])] {
            let lines = vec![v.alignment(side).to_string()];
            out.push(Mark::Text { at, lines, paint: Paint::Solid(GOLD), size: Some(0.45) });
        }
        // The heading's exact line, past the arrow.
        out.push(Mark::Ray { at: origin, heading: v.heading, length: 3.4, paint: Paint::Faded(INK, 0.5) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoo_opens_on_an_exhibit_and_every_item_has_a_title() {
        assert!(!matches!(ITEMS[0].show, Show::Heading));
        assert!(ITEMS.iter().all(|i| !i.title.is_empty()));
    }

    #[test]
    fn zoo_proposal_exhibit_holds_a_proposal_from_the_air_below() {
        let w = b_proposal();
        assert_eq!(w.cell(0, 1).proposal, Some(Dir::Up));
        let rows = proposal_rows(&w);
        assert!(rows.iter().any(|(n, v)| n == "IDs" && v.contains("B1")));
    }

    #[test]
    fn zoo_doc_lines_nest_by_two_spaces() {
        assert_eq!(parse("plain"), (0, false, "plain"));
        assert_eq!(parse("- child"), (1, true, "child"));
        assert_eq!(parse("  - grandchild"), (2, true, "grandchild"));
        assert_eq!(parse("  continues"), (1, false, "continues"));
    }

    #[test]
    fn zoo_text_uses_only_glyphs_the_font_has() {
        let ok = |c: char| (' '..='~').contains(&c) || "×·…".contains(c);
        for i in ITEMS {
            for t in i.doc.iter().chain([&i.title]) {
                assert!(t.chars().all(ok), "{t}");
            }
        }
    }
}
