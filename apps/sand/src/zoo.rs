//! The implementation zoo (a mode of the doc's View): one exhibit per item of the design doc, each
//! showing what the code does for it, so the doc's author can check it is what he meant.
//!
//! A navigator on the left lists the doc's items by title, in the doc's order; the viewport shows
//! the chosen one: the doc's words, a note on what the code does (marking what Claude filled in,
//! where the code differs, and what isn't built), and a small lattice running the real v02 code
//! (`sim::kinetic`) with overlays, stepped by the bar below it.

use std::f32::consts::TAU;

use engine::glam::Vec2;
use engine::{Screen, Shapes, View, rgb, rgba};
use sim::kinetic::{Side, State, Velocity, World};
use sim::{Dir, Material};

use crate::demo::{self, Control, Demo, INK};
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
/// The lattice's energy books, under the lattice.
const LEDGER: u32 = 1 << 8;
/// The focus cell's whole published state, under the lattice.
const CARD: u32 = 1 << 9;
/// Tapping a cell updates it alone.
const TAP: u32 = 1 << 10;
/// The focus cell's tripling, outlined.
const TRIPLING: u32 = 1 << 11;

#[derive(Clone, Copy)]
pub enum Show {
    /// A lattice to step, built by `build`, with `overlay`, and the neighborhood of `focus` lit.
    Sim { build: fn() -> World, overlay: u32, focus: Option<(i32, i32)> },
    /// Two copies of one lattice side by side: one updated row by row, one in reverse order.
    Twin { build: fn() -> World, overlay: u32 },
    /// A heading turning through a whole turn, and the tripling it picks.
    Turning,
    /// Words only: nothing built to show.
    Note,
}

pub struct Item {
    pub group: &'static str,
    /// Nesting under the group, as in the doc.
    pub depth: u8,
    pub title: &'static str,
    /// The doc's words.
    pub doc: &'static str,
    /// What the code does.
    pub code: &'static str,
    pub show: Show,
}

const fn sim(build: fn() -> World, overlay: u32) -> Show {
    Show::Sim { build, overlay, focus: None }
}

const fn lit(build: fn() -> World, overlay: u32, focus: (i32, i32)) -> Show {
    Show::Sim { build, overlay, focus: Some(focus) }
}

pub const ITEMS: &[Item] = &[
    // Overview.
    Item {
        group: "Principles",
        depth: 0,
        title: "Vision: restless ball pit",
        doc: "Like a ball pit which is restless and self-organizes; balls of different types flow or bounce around until every ball is settled. Every behavior has to emerge from strict locality, self-writing cells, order-independent updates, and conserved quantities.",
        code: "Sand, water and air dropped together, run by the v02 rules. The line under the lattice is the energy books: every unit of energy is either in the lattice or attributed to a cause; 'unexplained' is what no cause accounts for (held at 0 by a test).",
        show: sim(b_ball_pit, ARROWS | LEDGER),
    },
    Item {
        group: "Principles",
        depth: 0,
        title: "Order-independence",
        doc: "Order-independence.",
        code: "The same lattice twice: left updates row by row, right in reverse order. A cell reads only its neighbors' published state, so both come out the same; the line underneath compares every cell after each phase.",
        show: Show::Twin { build: b_order, overlay: ARROWS },
    },
    Item {
        group: "Principles",
        depth: 0,
        title: "Strictly self-writing",
        doc: "Strictly self-writing processes.",
        code: "A cell's update (`next`) returns only its own next state. A neighbor changes only in its own update, by reading a proposal it authored. Lines: published proposals, origin to target, the dot on the author (the target).",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Principles",
        depth: 0,
        title: "Strict locality",
        doc: "Strict locality. (v02: 'Strict locality (I was tempted by read radius 2! But I held my ground.)')",
        code: "A cell's update reads its own published state and its six neighbors' (the lit neighborhood), nothing else. Differs: it is also handed its height above the floor, which the energy books use (see Position).",
        show: lit(b_neighborhood, ARROWS, (2, 2)),
    },
    Item {
        group: "Principles",
        depth: 0,
        title: "Modular, composable pieces",
        doc: "Modular, composable pieces.",
        code: "sim::kinetic is split by the doc's entities: velocity (directionality, momentum, tripling), State and world (cell, phase, seed, published state), physics (the physics distribution), update (the update cycle), ledger (energy by cause). Nothing to show beyond that.",
        show: Show::Note,
    },
    // Entities.
    Item {
        group: "Entities",
        depth: 0,
        title: "Lattice",
        doc: "Underlying the simulation is a hexagonal lattice structure that cells are positioned relative to.",
        code: "Flat-topped hexagons in columns, odd columns half a cell lower. Labels: each cell's column and row, as the code stores them.",
        show: sim(b_lattice, POSITION),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Neighborhood",
        doc: "Relative a given cell, a neighborhood is a symmetrical grouping of 7 cells consisting of that cell and each of its neighbors.",
        code: "The lit cells: the center and its six neighbors (Dir::ALL). Outside the lattice reads as bedrock.",
        show: lit(b_neighborhood, ARROWS, (2, 2)),
    },
    Item {
        group: "Entities",
        depth: 2,
        title: "Tripling",
        doc: "Relative any given origin's direction of velocity, a tripling is a grouping of 3 cells consisting of that origin cell and the two cells which it is most directly pointing to. Velocity's directionality can never point precisely at one neighbor, so each tripling is positioned deterministically based on the given published velocity.",
        code: "A heading is one of 384 steps around the turn, always odd; neighbors sit on multiples of 64, so a heading always lies strictly between two. Those two (outlined) are the targets. The numbers: how directly the heading points at each (out of 64), the weight the origin chooses by.",
        show: Show::Turning,
    },
    Item {
        group: "Entities",
        depth: 3,
        title: "Cell",
        doc: "A particular position on the lattice. All in-place state is held in cells.",
        code: "A cell's state (State): its particle (material and velocity), its free-flowing energy, its seed, and the one proposal it authored. The line underneath is the center cell's whole state.",
        show: lit(b_neighborhood, ARROWS | CARD, (2, 2)),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Position",
        doc: "A cell is at a particular position relative the lattice. This isn't typically accessible information within the simulation.",
        code: "The update gets no coordinates. Differs: it is handed its height above the floor (half-cells), which prices potential energy in the books and the energy of displaced air, so it reaches free-flowing energy.",
        show: sim(b_lattice, POSITION),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Phase",
        doc: "A coordination mechanism of cells which determines when they update relative the simulation. The phase of a cell advances once each of that cell's neighbors match or exceed its phase. Advancing a phase is the trigger for the update cycle for a given cell. A given cell's state is immutable between phases.",
        code: "Tap a cell to update it alone: it advances only if no neighbor's phase is behind its own. Numbers: each cell's phase. Each cell keeps two copies of its state; it reads its neighbors' copy for its phase and writes the other, so a published state never changes until the next phase.",
        show: sim(b_phase, PHASE | TAP),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Live particles",
        doc: "A cell holds a number of particles at any point in time. In these early versions, a cell only holds one particle at a time.",
        code: "A cell holds one material (vacuum: none) and one velocity.",
        show: sim(b_materials, ARROWS),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Live contracts",
        doc: "A cell holds a number of contracts at any point in time.",
        code: "Fill: a cell holds at most one, the proposal it authored as target (the direction of its origin). Lines: each, origin to target, the dot on the author.",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Active Fields",
        doc: "A cell serves as a node for a number of fields.",
        code: "Not built: there are no fields yet.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Seed",
        doc: "A seed specific to this cell, at this moment which other cells can use to derive outcomes of contracts which they can see both sides of.",
        code: "Each publish, a cell's seed is mixed into the next. The origin's choice of target, a target's choice of origin, and which way a heading leans off a neighbor each draw from it. Labels: each seed's last four hex digits.",
        show: sim(b_sand_onto_water, SEED),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Published state",
        doc: "An umbrella term for all of the state mentioned above which is made available for other cells to read.",
        code: "All of State is published, once per phase: particle, free-flowing energy, seed, proposal. The center cell's, under the lattice.",
        show: lit(b_neighborhood, ARROWS | PROPOSALS | CARD, (2, 2)),
    },
    Item {
        group: "Entities",
        depth: 4,
        title: "Live state",
        doc: "An umbrella term for all of the above.",
        code: "Inside an update, the live state starts as the cell's published state, and resolve, evaluate and propose change it; publish commits it. Only published states are visible, so this shows the same as Published state.",
        show: lit(b_neighborhood, ARROWS | PROPOSALS | CARD, (2, 2)),
    },
    Item {
        group: "Entities",
        depth: 0,
        title: "Field",
        doc: "An informational substrate which overlays the lattice, each cell serving as a node, that affects some behaviors. Primarily, this is for insubstantial, locally derived information which can travel between nodes at the maximum speed.",
        code: "Not built.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 0,
        title: "Particle",
        doc: "An individual physics body. All in-transport state materializes as, or from, particles.",
        code: "A particle is a material and a velocity, held by a cell. Arrows: each particle's velocity, along its heading, yellow to red by momentum.",
        show: sim(b_ball_pit, ARROWS),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Sub-cell position",
        doc: "Particles are positioned relative the nearest cells. At the early stages, cells simply hold one particle.",
        code: "Not built: a particle is wherever its cell is.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Velocity",
        doc: "A vector representing the trajectory of a given particle.",
        code: "A heading (384 steps around the turn, clockwise from up) and a momentum (0 to 100). A grain thrown up and to the right over a slate floor.",
        show: sim(b_throw, ARROWS | MOMENTUM),
    },
    Item {
        group: "Entities",
        depth: 2,
        title: "Momentum",
        doc: "Momentum technically saturates at the max speed of 100; in practice, objects with a mass of 1 or higher approach 100 asymptotically.",
        code: "A gain is eased by 1 - (p/100)^4, so momentum approaches 100 and never passes it. Fill: 'saturates' is a hard cap at 100. Labels: momentum, as a grain falls through vacuum.",
        show: sim(b_column, ARROWS | MOMENTUM),
    },
    Item {
        group: "Entities",
        depth: 2,
        title: "Directionality",
        doc: "Directionality dictates which two cells complete the tripling with a given origin. Directionality can never point precisely at one neighbor.",
        code: "The same as Tripling: the heading's two bracketing neighbors are its targets.",
        show: Show::Turning,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Material",
        doc: "Each particle is of a particular type of material, which is downstream from the relevant material properties. A given material is a point relative each material property.",
        code: "Air, water, sand, slate, bedrock and vacuum, each a mass. Slate and bedrock are static. Labels: mass.",
        show: sim(b_materials, ARROWS | MASS),
    },
    Item {
        group: "Entities",
        depth: 2,
        title: "Mass (constants)",
        doc: "Mass (0+). 0: vacuum, light, quicksand. 1: air. 2: water. 3: sand. 4: slate. 5: bedrock.",
        code: "As written, for the materials that exist. Not built: light and quicksand.",
        show: sim(b_materials, MASS),
    },
    Item {
        group: "Entities",
        depth: 0,
        title: "Proposal",
        doc: "Proposals are negotiations between cells which codify all behavior within the simulation. They are directed and conditional. A proposal is a function of its inputs: IDs (origin cell, CW target, CCW target); committed resources or capacities; verdicts; conditions & effects.",
        code: "A proposal is published by its target as the direction of its origin. The origin's two candidates are its tripling's targets. Lines: proposals, origin to target, the dot on the author.",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Facts about proposals",
        doc: "A proposal represents the flow of state between cells; has a direction, from origin to target(s); is authored by the target cell; is evaluated as accept or reject during the non-authoring cell's evaluate stage; ties up & reserves resources; never implies the creation, deletion, or loss of resources; runs at a fixed point in the update cycle; should be provably runnable, self-contained, and deterministic; may deal in probabilities.",
        code: "As written, with: a target with a proposal out can't leave as origin that phase (the tie-up). Differs: air into vacuum creates an air (the doc's own policy), and displaced air becomes energy. Energy is never lost: the books close to 0 (line underneath).",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS | LEDGER),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Natural proposals",
        doc: "A natural proposal represents flow of state (or information) related to events which occur only within the cell. Typically have a lower rate of acceptance, because movement or interaction is slightly preferred to evolution in place.",
        code: "Not built: there are no natural proposals yet.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Proposal conditions",
        doc: "IF able to transfer/receive a resource of a particular configuration.",
        code: "A target proposes to take a particle where it has capacity (mass below 2), or, holding a moving particle, to be struck by one closing on it. Fill: a climb is only taken while the particle's momentum pays for the height.",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Effect: accepted",
        doc: "accepted",
        code: "The particle moves into the target. The origin is left holding vacuum (or, for air into vacuum, a new air).",
        show: sim(b_accept, ARROWS | PROPOSALS | MOMENTUM),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Effect: rejected",
        doc: "rejected",
        code: "Fill: a rejected proposal isn't a no-op; it is executed as a deflection (next). A static neighbor stands for a proposal always there and always rejected.",
        show: sim(b_reject, ARROWS | PROPOSALS | MOMENTUM),
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Effect: deflection",
        doc: "An origin particle receives a strong impulse in another direction and transfers some of its energy into the target cell.",
        code: "Fill: a textbook collision. Momentum is exchanged along the line through the two cells' centers, by their mass ratio; the lighter one's bounce (from its mass) sets how much comes back; the lost motion becomes free-flowing energy. Water rolled right into a row of water, on slate, in air.",
        show: sim(b_cradle, ARROWS | MOMENTUM),
    },
    Item {
        group: "Entities",
        depth: 0,
        title: "Brush",
        doc: "The vehicle of input for the player. Spawns stuff into cells or erases it. Stamps custom sized, dynamically shaped tetrahexes (1 to 4 hexes); placement is initiated by pressing, confirmed by releasing, repeatedly confirmed by holding, and cancelled by a second tap somewhere else or a right click.",
        code: "Built in the game view (leave the zoo: config, Process demo, View, Game): random polyhexes of 1 to 4 hexes scaled by size, a ghost of the next one, press, release, hold, second tap or right click.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 0,
        title: "View",
        doc: "The user interface and renderer.",
        code: "Built in the game view. This zoo is a mode of it.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "128 by 128 lattice",
        doc: "A 128 by 128 lattice, rendered as proper hexagons. Render resolution should be an approximation of pixels per hexagon, tweakable separately from screen-space. Centered, sized reasonably relative the viewport.",
        code: "Built: the config's lattice size (128) and 'pixels per hexagon' (0 draws at the screen's resolution).",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Toy-case display",
        doc: "A toy-case display, showing the actual toy cases, in a constrained section to the left of the primary viewport; small lattices at the main lattice's cell size, larger ones scaled down.",
        code: "Built in the game view (above the lattice on a phone). Differs: those toy cases still run v01 on the GPU; this zoo's Toy cases group runs them in v02.",
        show: Show::Note,
    },
    Item {
        group: "Entities",
        depth: 1,
        title: "Options panel",
        doc: "An options panel on the right relative the main viewport; ergonomic, intuitive controls for the brush, eraser, etc.; vertically arranged; rendered names are horizontal with plenty of room.",
        code: "Built in the game view (below the lattice on a phone).",
        show: Show::Note,
    },
    // Capabilities.
    Item {
        group: "Capabilities",
        depth: 0,
        title: "Update cycle",
        doc: "Read, Resolve, Evaluate, Evolve, Propose, Publish.",
        code: "Each phase, each cell runs the stages in that order on its own state (`next`). Step through it here; the lit neighborhood is everything the center reads.",
        show: lit(b_neighborhood, ARROWS | PROPOSALS | CARD, (2, 2)),
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Read",
        doc: "Read the published state of neighboring cells.",
        code: "As written: the six neighbors' published states (outside the lattice reads as bedrock), plus the cell's own.",
        show: lit(b_neighborhood, ARROWS, (2, 2)),
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Resolve",
        doc: "Input: proposals authored by this cell in the previous turn; the origin's live state and seed; this cell's live state. For each proposal, deduce the outcome the origin cell will come to (it will choose either the CW or the CCW target, by its physics distribution and seed), and execute that proposal with the given verdict on this cell's live state.",
        code: "As written, from the origin's published state and the other target's published proposal. Accepted: the target takes the particle. Rejected: the target takes its side of the deflection. A leak counter checks the target and origin always agree (held at 0).",
        show: sim(b_accept, ARROWS | PROPOSALS),
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Evaluate",
        doc: "Input: proposals authored by other cells that cite this cell as the origin; this cell's live state, physics distribution and seed. For each proposal: select a proposal biased by this cell's physics distribution and seed, and execute it on this cell's live state.",
        code: "The origin weighs its two targets' proposals by how directly its heading points at each, and draws one with its seed. Fill: one proposal is chosen and executed per phase, not each in turn.",
        show: sim(b_selection, ARROWS | PROPOSALS),
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Evolve",
        doc: "Input: this cell's natural proposals; this cell's live state. For each: select a proposal biased by the physics distribution and seed, and execute it.",
        code: "Not built: the stage is empty, as there are no natural proposals.",
        show: Show::Note,
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Propose",
        doc: "While a simple algorithm determines there is neighbor resources which could satisfy this cell's capacities: select a neighbor biased by this cell's physics distribution and seed; author a proposal with the neighbor as the origin and this cell as the target, committing the appropriate capacity.",
        code: "Fill: one proposal per phase, not a loop. Candidates: neighbors whose tripling includes this cell, weighted by how directly they point here times their mass. A moving particle also weighs staying free to move itself.",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Capabilities",
        depth: 1,
        title: "Publish",
        doc: "Commit this cell's live state as its published state, which other cells will read. Includes a seed.",
        code: "As written; the seed advances on every publish. Labels: seeds.",
        show: sim(b_sand_onto_water, SEED | PROPOSALS),
    },
    Item {
        group: "Capabilities",
        depth: 0,
        title: "Selection",
        doc: "By default, selection considers all viable options together and chooses randomly. The evaluate and propose stages introduce a physics distribution which modifies the process of selection by excluding some options and by biasing the weights of others.",
        code: "A weighted draw from the seed (selection::select). A row of grains above vacuum: each draws its own way down.",
        show: sim(b_selection, ARROWS),
    },
    // Policies.
    Item {
        group: "Policies",
        depth: 0,
        title: "v02 constraints",
        doc: "v02 is exercising a new model, using 'kinetic Margolus blocks'. Sticking with the constraints which feel most honest, most physical: strict locality, order-independence, strictly self-writing.",
        code: "See the Principles group: each is shown there.",
        show: Show::Note,
    },
    Item {
        group: "Policies",
        depth: 0,
        title: "Physics distribution",
        doc: "All interaction between cells is funneled through selection via the evaluate and propose stages. A given cell's distribution is dynamic based on simple conditionals applied over a cell's live state and the published state of their tripling. Provided this tripling, which cell does this origin most prefer?",
        code: "As written for the origin (alignment with its heading). The target's weights: alignment times the origin's mass. The physics module holds the rest: what may transfer, climbs, moves, deflections.",
        show: sim(b_sand_onto_water, ARROWS | PROPOSALS),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Gravity",
        doc: "IF a cell physically moves THEN it receives a moderate impulse in the direction of 'down'. A move down adds mass x g to the downward velocity, and a move up takes it away.",
        code: "Differs: gravity is energy, not an impulse. A move that drops half a cell adds G (100) to momentum squared, the same for every mass, and a climb takes it away; only the vertical part of the velocity changes. A grain thrown over a floor.",
        show: sim(b_throw, ARROWS | MOMENTUM | LEDGER),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Movement",
        doc: "Kinetic energy = 1/2 m|v|^2. Friction: physical interactions are multiplied by 'drag'; the energy it reduces from the particle's momentum is granted to origin and target as 'free-flowing energy'.",
        code: "As written: each move keeps 250/256 of momentum, and the lost energy is split between origin and target. Labels: free-flowing energy (half units).",
        show: sim(b_column, ARROWS | ENERGY | LEDGER),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Air & vacuum",
        doc: "IF a proposal involves transferring an air particle into a cell holding vacuum AND IF the proposal is accepted THEN air gets transferred from origin to target AND THEN spawn an identical air particle into the origin cell.",
        code: "As written. Two air cells in vacuum.",
        show: sim(b_air_vacuum, ARROWS),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Mass below 2",
        doc: "IF cell A's mass < 2 THEN cell B can transfer into cell A, converting cell A's particle into energy within cell B.",
        code: "As written: displaced air becomes free-flowing energy in the origin. Labels: free-flowing energy, as a grain falls through air.",
        show: sim(b_into_air, ARROWS | ENERGY),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Lower mass, proposed into",
        doc: "IF cell A's mass > 1 AND < cell B's mass THEN cell B is more likely to propose into cell A.",
        code: "Fill: proposals are authored by targets, so a lighter cell weighs a heavier neighbor's pull by its mass. A heavier particle at rest is inert to a lighter one. Sand above water.",
        show: sim(b_mass_pref, ARROWS | PROPOSALS),
    },
    Item {
        group: "Policies",
        depth: 1,
        title: "Mass of 0",
        doc: "Vacuum; Light; Quicksand: falls according to gravity at the max speed.",
        code: "Vacuum is built: no particle, no mass. Not built: light and quicksand.",
        show: Show::Note,
    },
    // Technical specification.
    Item {
        group: "Toy cases",
        depth: 0,
        title: "Sand and air, packed",
        doc: "What happens in a small lattice packed with sand and air?",
        code: "Half sand, half air, scattered.",
        show: sim(b_toy_packed, ARROWS),
    },
    Item {
        group: "Toy cases",
        depth: 0,
        title: "Packed, one vacuum",
        doc: "What happens in a small lattice packed with sand and/or air and one cell of vacuum?",
        code: "The same, with one vacuum in the center.",
        show: sim(b_toy_vacuum, ARROWS),
    },
    Item {
        group: "Toy cases",
        depth: 0,
        title: "Slate silo leak",
        doc: "What happens in a slate silo, filled with sand, which starts with a small / large leak? Outside: open air / limited air / no air, and much / some / no water. Leak on the bottom / side.",
        code: "One variant: a small bottom leak, open air outside.",
        show: sim(b_toy_silo, ARROWS),
    },
    Item {
        group: "Toy cases",
        depth: 0,
        title: "Packed, with vacuum",
        doc: "What happens in a lattice packed with slate / water and one / many cells of vacuum?",
        code: "One variant: water, one vacuum.",
        show: sim(b_toy_water_vacuum, ARROWS),
    },
    Item {
        group: "Toy cases",
        depth: 0,
        title: "One water in vacuum",
        doc: "What happens in a lattice with one water in the center and otherwise all vacuum?",
        code: "As written.",
        show: sim(b_toy_one_water, ARROWS | MOMENTUM),
    },
    // Ideation.
    Item {
        group: "Anti-patterns",
        depth: 0,
        title: "'Straight down'",
        doc: "'A triangular lattice is incompatible with the concept of straight down.' Of course the stick can be straight, it can point down, and the stick jammed into the ground can point straight down, because we're speaking relative the observer.",
        code: "A column of sand dropped onto slate: judge it at this scale. Since v02.20 a move keeps the particle's heading; gravity only changes its vertical part.",
        show: sim(b_straight, ARROWS),
    },
    Item {
        group: "Anti-patterns",
        depth: 0,
        title: "'1 cell per tick'",
        doc: "'This thing is moving at 1 cell per tick, but that's not fast enough.' Raise the rate of render relative the rate of simulation; incorporate things which move at the maximum speed vs at an arbitrary speed relative the max.",
        code: "Differs: momentum doesn't set how often a particle moves. Any particle with room moves one cell per phase; momentum only decides climbs and collisions. Left grain: momentum 0; right: 95. They fall together.",
        show: sim(b_speed, ARROWS | MOMENTUM),
    },
    Item {
        group: "Anti-patterns",
        depth: 0,
        title: "'Render = sim resolution'",
        doc: "'The resolution of render is the resolution of the simulation.' There's much room for art in between the resolution we render at and the resolution we simulate, like extrapolation, interpolation, smoothing.",
        code: "Today one hexagon is drawn per cell, flat colored; 'pixels per hexagon' only coarsens it. Nothing in between is built.",
        show: Show::Note,
    },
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

fn b_order() -> World {
    let mut w = World::new(8, 7);
    for y in 4..7 {
        for x in 0..8 {
            w.paint(x, y, Material::Water);
        }
    }
    for x in 1..4 {
        w.paint(x, 0, Material::Sand);
    }
    for x in 5..8 {
        w.paint(x, 1, Material::Air);
    }
    w
}

fn b_lattice() -> World {
    World::new(7, 5)
}

fn b_phase() -> World {
    let mut w = World::new(6, 5);
    for x in 0..6 {
        w.paint(x, 4, Material::Water);
    }
    w.paint(2, 0, Material::Sand);
    w
}

fn b_materials() -> World {
    let mut w = World::new(7, 4);
    for x in 0..7 {
        w.paint(x, 3, Material::Slate);
    }
    for (x, m) in [Material::Air, Material::Water, Material::Sand, Material::Slate, Material::Bedrock, Material::Vacuum]
        .into_iter()
        .enumerate()
    {
        w.paint(x as i32 + 1, 1, m);
    }
    w
}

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

fn b_into_air() -> World {
    let mut w = World::new(5, 8);
    fill(&mut w, Material::Air);
    w.paint(2, 0, Material::Sand);
    w
}

fn b_mass_pref() -> World {
    let mut w = World::new(7, 7);
    for y in 3..7 {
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

/// Scattered: about half of the cells `a`, the rest `b`.
fn scatter(w: &mut World, a: Material, b: Material) {
    for y in 0..w.height() {
        for x in 0..w.width() {
            w.paint(x, y, if sim::hash(x, y, 0, 0x200) & 1 == 0 { a } else { b });
        }
    }
}

fn b_toy_packed() -> World {
    let mut w = World::new(9, 9);
    scatter(&mut w, Material::Sand, Material::Air);
    w
}

fn b_toy_vacuum() -> World {
    let mut w = b_toy_packed();
    w.paint(4, 4, Material::Vacuum);
    w
}

fn b_toy_silo() -> World {
    let mut w = World::new(15, 16);
    fill(&mut w, Material::Air);
    for y in 1..10 {
        w.paint(4, y, Material::Slate);
        w.paint(10, y, Material::Slate);
        for x in 5..10 {
            w.paint(x, y, Material::Sand);
        }
    }
    for x in 4..11 {
        w.paint(x, 10, Material::Slate);
    }
    w.paint(7, 10, Material::Air);
    w
}

fn b_toy_water_vacuum() -> World {
    let mut w = World::new(9, 9);
    fill(&mut w, Material::Water);
    w.paint(4, 4, Material::Vacuum);
    w
}

fn b_toy_one_water() -> World {
    let mut w = World::new(9, 9);
    w.paint(4, 4, Material::Water);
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

/// The turning exhibit's lattice: one grain in the center, its heading set each frame.
const TURN: (i32, i32) = (2, 2);

fn b_turning() -> World {
    let mut w = World::new(5, 5);
    w.paint(TURN.0, TURN.1, Material::Sand);
    w
}

// The zoo.

/// A navigator row: a group's heading, or an item.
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

pub struct Zoo {
    pub index: usize,
    /// The chosen exhibit's lattices (two for a twin), and which exhibit they were built for.
    pub runs: Vec<Demo>,
    built: Option<usize>,
    /// The navigator's scroll, in pixels, and where a drag on it last was.
    scroll: f32,
    dragging: Option<Vec2>,
    /// Seconds since the exhibit was chosen: the turning heading's clock.
    time: f32,
    /// What the last tap on a cell did.
    tapped: Option<String>,
    /// The caption's height as last laid out (it needs the font to measure).
    caption_h: f32,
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
            dragging: None,
            time: 0.0,
            tapped: None,
            caption_h: 0.0,
        }
    }
}

/// Text sizes in ems, smaller on a phone held upright.
fn nav_text(s: Screen) -> f32 {
    if s.size.y > s.size.x { 0.6 } else { 0.72 }
}

fn caption_text(s: Screen) -> f32 {
    if s.size.y > s.size.x { 0.7 } else { 0.85 }
}

const NAV_LINE: f32 = 1.3;
const CAPTION_LINE: f32 = 1.25;
const DOC_INK: u32 = 0xeeeef2;
const CODE_INK: u32 = 0x8fd3e6;
const MUTED: u32 = 0x8a8f9c;
const PANEL: u32 = 0x11141b;

impl Zoo {
    pub fn item(&self) -> &'static Item {
        &ITEMS[self.index.min(ITEMS.len() - 1)]
    }

    fn overlay(&self) -> u32 {
        match self.item().show {
            Show::Sim { overlay, .. } | Show::Twin { overlay, .. } => overlay,
            Show::Turning => ARROWS | TRIPLING,
            Show::Note => 0,
        }
    }

    /// The cell whose neighborhood the renderer lights, if any.
    pub fn focus(&self) -> Option<(i32, i32)> {
        match self.item().show {
            Show::Sim { focus, .. } => focus,
            Show::Turning => Some(TURN),
            _ => None,
        }
    }

    fn stepped(&self) -> bool {
        matches!(self.item().show, Show::Sim { .. } | Show::Twin { .. })
    }

    /// Builds the chosen exhibit's lattices, if they aren't built yet.
    pub fn ensure(&mut self) {
        if self.built == Some(self.index) {
            return;
        }
        self.built = Some(self.index);
        self.time = 0.0;
        self.tapped = None;
        self.runs = match self.item().show {
            Show::Sim { build, .. } => vec![Demo::of(build())],
            Show::Twin { build, .. } => {
                let world = build();
                let mut order: Vec<(i32, i32)> =
                    (0..world.height()).flat_map(|y| (0..world.width()).map(move |x| (x, y))).collect();
                order.reverse();
                let mut twin = Demo::of(world.clone());
                twin.order = Some(order);
                vec![Demo::of(world), twin]
            }
            Show::Turning => vec![Demo::of(b_turning())],
            Show::Note => Vec::new(),
        };
    }

    pub fn advance(&mut self, dt: f32, rate: f32, physics: sim::kinetic::Physics) {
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
        for run in &mut self.runs {
            run.advance(dt, rate, physics);
        }
    }

    /// Lays the zoo out in `screen`.
    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.75);
        let portrait = s.size.y > s.size.x;
        let bar_h = if self.stepped() { s.em(2.75) } else { 0.0 };
        // Upright, the bar runs under the navigator too, for room.
        let nav_w = if portrait { s.em(6.2) } else { s.vw(18.0).clamp(s.em(9.0), s.em(14.0)) };
        let nav_h = if portrait && bar_h > 0.0 { s.size.y - 2.5 * g - bar_h } else { s.size.y - 2.0 * g };
        let nav = Rect::new(Vec2::splat(g), Vec2::new(nav_w, nav_h));
        let min = Vec2::new(nav.max().x + g, g);
        let view = Rect::new(min, s.size - Vec2::splat(g) - min);
        let caption = Rect::new(view.min, Vec2::new(view.size.x, self.caption_h));
        let bar_x = if portrait { g } else { view.min.x };
        let bar = Rect::new(
            Vec2::new(bar_x, view.max().y - bar_h),
            Vec2::new((s.size.x - g - bar_x - s.em(CONFIG_BUTTON)).max(s.em(10.0)), bar_h),
        );
        let hud_lines = [LEDGER, CARD, TAP, TRIPLING].iter().filter(|&&f| self.overlay() & f != 0).count()
            + matches!(self.item().show, Show::Twin { .. }) as usize;
        let hud_h = s.em(1.2) * hud_lines as f32 * caption_text(s);
        let hud = Rect::new(Vec2::new(view.min.x, bar.min.y - g * 0.5 - hud_h), Vec2::new(view.size.x, hud_h));
        let top = caption.max().y + g;
        let lattice =
            Rect::new(Vec2::new(view.min.x, top), Vec2::new(view.size.x, (hud.min.y - g * 0.5 - top).max(0.0)));
        Areas { nav, caption, lattice, hud, bar }
    }

    /// Each lattice's fit: one, or a twin's two side by side (stacked when tall).
    pub fn fits(&self, a: &Areas, s: Screen, hex_px: f32) -> Vec<Fit> {
        let n = self.runs.len().max(1);
        let r = a.lattice;
        let label = if n > 1 { s.em(1.4) } else { 0.0 };
        let wide = r.size.x >= r.size.y;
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
                Fit::new(w.width(), w.height(), area, None, hex_px, false)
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
            {
                self.index = j;
                self.ensure();
            }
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
            self.dragging = Some(p);
        }
    }

    pub fn drag(&mut self, p: Vec2, a: &Areas, s: Screen) {
        if let Some(last) = self.dragging {
            let room = (rows().len() as f32 * Self::nav_line(s) - a.nav.size.y).max(0.0);
            self.scroll = (self.scroll + last.y - p.y).clamp(0.0, room);
            self.dragging = Some(p);
        }
    }

    pub fn drag_end(&mut self) {
        self.dragging = None;
    }

    /// Draws the navigator, the caption, the overlays on the lattices, the readouts and the bar.
    pub fn draw(&mut self, shapes: &mut Shapes, a: &Areas, fits: &[Fit], s: Screen) {
        shapes.view = View::PIXELS;
        self.draw_nav(shapes, a, s);
        self.caption_h = draw_caption(shapes, self.item(), a.caption, s);
        let item = self.item();
        if let Show::Note = item.show {
            let c = a.lattice.center();
            shapes.text(c, s.em(1.0), "Nothing to run: see the note above.", rgba(MUTED, 0.9));
            return;
        }
        let overlay = self.overlay();
        let focus = self.focus();
        for (i, (run, fit)) in self.runs.iter().zip(fits).enumerate() {
            draw_cells(shapes, run.world(), fit, overlay, focus);
            if self.runs.len() > 1 {
                let label = if i == 0 { "Row by row" } else { "Reverse order" };
                let at = Vec2::new(fit.rect().center().x, fit.origin.y - s.em(0.7));
                shapes.text(at, s.em(0.85), label, rgb(MUTED));
            }
        }
        // Readouts.
        let mut lines: Vec<(String, u32)> = Vec::new();
        if let Some(run) = self.runs.first() {
            let w = run.world();
            if overlay & LEDGER != 0 {
                let total = w.energy();
                let height = w.potential();
                let free = w.free_energy();
                lines.push((
                    format!(
                        "Energy {total} = motion {} + height {height} + free-flowing {free}. Unexplained: {}",
                        total - height - free,
                        w.unexplained()
                    ),
                    DOC_INK,
                ));
            }
            if overlay & CARD != 0
                && let Some((x, y)) = focus
            {
                lines.push((card(w, x, y), DOC_INK));
            }
            if overlay & TAP != 0 {
                let t = self.tapped.clone().unwrap_or_else(|| "Tap a cell to update it alone.".to_string());
                lines.push((t, CODE_INK));
            }
            if overlay & TRIPLING != 0 {
                let v = w.cell(TURN.0, TURN.1).velocity;
                lines.push((
                    format!(
                        "Heading {} of 384: targets {:?} ({} of 64) and {:?} ({} of 64)",
                        v.heading,
                        v.ccw(),
                        v.alignment(Side::Ccw),
                        v.cw(),
                        v.alignment(Side::Cw)
                    ),
                    DOC_INK,
                ));
            }
        }
        if let [left, right] = &self.runs[..] {
            let (l, r) = (left.world(), right.world());
            let differ = (0..l.height())
                .flat_map(|y| (0..l.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| l.cell(x, y) != r.cell(x, y) || l.phase(x, y) != r.phase(x, y))
                .count();
            let cells = l.width() * l.height();
            lines.push(if differ == 0 {
                (format!("Phase {}: all {cells} cells identical in both orders.", left.phase), 0x9be39b)
            } else {
                (format!("Phase {}: {differ} of {cells} cells differ.", left.phase), 0xff6a5c)
            });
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
                    left_text(shapes, Vec2::new(x, y), size, &g.to_uppercase(), rgb(MUTED));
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
                    let color = if chosen { rgb(DOC_INK) } else { rgba(DOC_INK, 0.72) };
                    left_text(shapes, Vec2::new(x, y), size, &fit_text(shapes, item.title, size, room), color);
                }
            }
        }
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

/// `text`, cut short with ".." to fit `room`.
fn fit_text(shapes: &Shapes, text: &str, size: f32, room: f32) -> String {
    if shapes.text_width(size, text) <= room {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && shapes.text_width(size, &format!("{t}..")) > room {
        t.pop();
    }
    format!("{}..", t.trim_end())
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

/// The title, the doc's words, and the code's: returns the height it took.
fn draw_caption(shapes: &mut Shapes, item: &Item, r: Rect, s: Screen) -> f32 {
    let size = s.em(caption_text(s));
    let line = size * CAPTION_LINE;
    let mut y = r.min.y + line * 0.6;
    let title = format!("{}  /  {}", item.group, item.title);
    let ts = s.em(1.2 * caption_text(s));
    left_text(shapes, Vec2::new(r.min.x, y), ts, &fit_text(shapes, &title, ts, r.size.x), rgb(DOC_INK));
    y += line * 1.3;
    let tag = s.em(3.6 * caption_text(s));
    for (label, text, color) in [("Doc", item.doc, DOC_INK), ("Code", item.code, CODE_INK)] {
        left_text(shapes, Vec2::new(r.min.x, y), size * 0.85, label, rgb(MUTED));
        for l in wrap(shapes, text, size, r.size.x - tag) {
            left_text(shapes, Vec2::new(r.min.x + tag, y), size, &l, rgb(color));
            y += line;
        }
        y += line * 0.35;
    }
    y - r.min.y
}

/// The overlays on one lattice.
fn draw_cells(shapes: &mut Shapes, w: &World, fit: &Fit, overlay: u32, focus: Option<(i32, i32)>) {
    let hex = fit.scale();
    let lit = |x: i32, y: i32| {
        focus.is_none_or(|(fx, fy)| (x, y) == (fx, fy) || Dir::ALL.iter().any(|&d| sim::neighbor(fx, fy, d) == (x, y)))
    };
    if overlay & PROPOSALS != 0 {
        for y in 0..w.height() {
            for x in 0..w.width() {
                if let Some(d) = w.cell(x, y).proposal {
                    let (ox, oy) = sim::neighbor(x, y, d);
                    let (to, from) = (demo::center(fit, x, y), demo::center(fit, ox, oy));
                    let color = rgba(0x5ad1ff, if lit(x, y) { 0.95 } else { 0.4 });
                    let along = to - from;
                    let mid = from + along * 0.5;
                    let thick = hex * 0.09;
                    shapes
                        .rounded_rect(mid, Vec2::new(along.length(), thick), thick * 0.5, color)
                        .rotate(along.y.atan2(along.x));
                    shapes.circle(to - along * 0.18, hex * 0.13, color);
                }
            }
        }
    }
    for y in 0..w.height() {
        for x in 0..w.width() {
            let c = demo::center(fit, x, y);
            let cell = w.cell(x, y);
            if overlay & ARROWS != 0 && cell.material.moves() && cell.velocity.momentum > 0 {
                demo::arrow(shapes, c, hex, cell.velocity.heading, cell.velocity.momentum, lit(x, y));
            }
            let mut labels: Vec<String> = Vec::new();
            if overlay & POSITION != 0 {
                labels.push(format!("{x},{y}"));
            }
            if overlay & PHASE != 0 {
                labels.push(w.phase(x, y).to_string());
            }
            if overlay & MOMENTUM != 0 && cell.material.moves() && cell.velocity.momentum > 0 {
                labels.push(format!("p{}", cell.velocity.momentum));
            }
            if overlay & ENERGY != 0 && cell.energy > 0 {
                labels.push(format!("e{}", cell.energy));
            }
            if overlay & SEED != 0 {
                labels.push(format!("{:04x}", cell.seed & 0xffff));
            }
            if overlay & MASS != 0 {
                labels.push(format!("m{}", w.physics.mass(cell.material)));
            }
            let size =
                (hex * 0.42).min(hex * 1.5 / labels.iter().map(|l| l.len()).max().unwrap_or(1).max(3) as f32 * 1.6);
            let n = labels.len() as f32;
            for (i, l) in labels.iter().enumerate() {
                let at = c + Vec2::new(0.0, (i as f32 - (n - 1.0) * 0.5) * size * 1.1);
                shapes.text(at + Vec2::splat(size * 0.06), size, l, rgba(0x000000, 0.8));
                shapes.text(at, size, l, rgb(INK));
            }
        }
    }
    if overlay & TRIPLING != 0
        && let Some((fx, fy)) = focus
    {
        let v = w.cell(fx, fy).velocity;
        let ring = |shapes: &mut Shapes, at: Vec2, color: u32| {
            shapes.circle(at, hex * 0.82, rgba(0, 0.0)).outline(hex * 0.08, rgb(color));
        };
        ring(shapes, demo::center(fit, fx, fy), 0xeeeef2);
        for (side, d) in [(Side::Ccw, v.ccw()), (Side::Cw, v.cw())] {
            let (x, y) = sim::neighbor(fx, fy, d);
            let c = demo::center(fit, x, y);
            ring(shapes, c, 0xffd23f);
            let size = hex * 0.45;
            let t = format!("{}", v.alignment(side));
            shapes.text(c + Vec2::splat(size * 0.06), size, &t, rgba(0x000000, 0.8));
            shapes.text(c, size, &t, rgb(0xffd23f));
        }
        // The heading's exact line, past the arrow.
        let a = v.heading as f32 / 384.0 * TAU;
        let dir = Vec2::new(a.sin(), -a.cos());
        let c = demo::center(fit, fx, fy);
        let len = hex * 3.4;
        shapes
            .rounded_rect(c + dir * len * 0.5, Vec2::new(len, hex * 0.025), hex * 0.0125, rgba(INK, 0.5))
            .rotate(dir.y.atan2(dir.x));
    }
}
