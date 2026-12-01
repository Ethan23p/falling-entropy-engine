//! The implementation zoo (a mode of the doc's View): the design doc's entities, capabilities,
//! policies and anti-patterns, one exhibit each, showing what the code does for it.
//!
//! The navigator lists the doc's items under the doc's titles, in its order and nesting. The
//! chosen item's viewport shows the doc's own words, then a small lattice running the real v02
//! code (`sim::kinetic`) with overlays, stepped by the bar below it. Nothing else is said: what
//! the code adds or leaves out is judged against the doc elsewhere.

use engine::glam::Vec2;
use engine::{Phase as PointerPhase, Pointer, Screen, Shapes, View, rgb, rgba};
use sim::kinetic::{State, Velocity, World};
use sim::{Dir, Material, Placed};

use crate::brush::Brush;
use crate::demo::{self, Control, Demo, INK};
use crate::gpu::{Shape, Stamp};
use crate::marks::{self, CYAN, GOLD, HIGHLIGHT, Mark, Paint};
use crate::view::{CONFIG_BUTTON, Fit, Rect};
use crate::vocab::{self, Address, Commitment, Condition, Effect, Outcome, Particle, Verdict};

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
    pub show: Show,
}

const fn sim(build: fn() -> World, overlay: u32) -> Show {
    Show::Sim { build, overlay, focus: None }
}

const fn lit(build: fn() -> World, overlay: u32, focus: (i32, i32)) -> Show {
    Show::Sim { build, overlay, focus: Some(focus) }
}

const fn item(group: &'static str, depth: u8, title: &'static str, show: Show) -> Item {
    Item { group, depth, title, show }
}

const NOT_BUILT: Show = Show::Note("Not in the code yet.");
const IN_GAME: Show = Show::Note("In the game view (config: View, Game).");

const E: &str = "Entities";
const C: &str = "Capabilities";
const P: &str = "Policies";
const A: &str = "Mind the anti-patterns";

pub const ITEMS: &[Item] = &[
    // Scope: Entities.
    item(E, 0, "Lattice", Show::Lattice),
    item(E, 1, "Neighborhood", Show::Neighborhood),
    item(E, 2, "Tripling", Show::Turning),
    item(E, 3, "Cell", Show::Cell),
    item(E, 0, "Field", NOT_BUILT),
    item(E, 0, "Particle", Show::Particle),
    item(E, 0, "Proposal", Show::Proposal),
    item(E, 1, "proposal conditions", sim(b_sand_onto_water, ARROWS | PROPOSALS)),
    item(E, 1, "proposal effects", Show::Heading),
    item(E, 2, "accepted", sim(b_accept, ARROWS | PROPOSALS | MOMENTUM)),
    item(E, 2, "rejected", sim(b_reject, ARROWS | PROPOSALS | MOMENTUM)),
    item(E, 2, "deflection", sim(b_cradle, ARROWS | MOMENTUM)),
    item(E, 0, "Brush", Show::Brush),
    item(E, 0, "View", IN_GAME),
    // Scope: Capabilities.
    item(C, 0, "Update Cycle", lit(b_neighborhood, ARROWS | PROPOSALS | CARD, (2, 2))),
    item(C, 1, "Read", lit(b_neighborhood, ARROWS, (2, 2))),
    item(C, 1, "Resolve", sim(b_accept, ARROWS | PROPOSALS)),
    item(C, 1, "Evaluate", sim(b_selection, ARROWS | PROPOSALS)),
    item(C, 1, "Evolve", NOT_BUILT),
    item(C, 1, "Propose", sim(b_sand_onto_water, ARROWS | PROPOSALS)),
    item(C, 1, "Publish", sim(b_sand_onto_water, SEED | PROPOSALS)),
    item(C, 0, "Selection", sim(b_selection, ARROWS)),
    // Scope: Policies.
    item(P, 0, "Physics Distribution", sim(b_sand_onto_water, ARROWS | PROPOSALS)),
    item(P, 1, "gravity", sim(b_throw, ARROWS | MOMENTUM)),
    item(P, 1, "movement", sim(b_column, ARROWS | MOMENTUM | ENERGY)),
    item(P, 1, "Material interactions", Show::Heading),
    item(P, 2, "Air & vacuum", sim(b_air_vacuum, ARROWS)),
    item(P, 2, "Mass", sim(b_mass, ARROWS | PROPOSALS | ENERGY)),
    item(P, 3, "Mass of 0", sim(b_accept, ARROWS | MASS)),
    // Ideation: Mind the anti-patterns.
    item(A, 0, "-> frames of reference", sim(b_ball_pit, 0)),
    item(A, 1, "\"a triangular lattice is incompatible with the concept of 'straight down'\"", sim(b_straight, 0)),
    item(
        A,
        1,
        "\"this thing is moving at 1 cell per tick, but that's not fast enough\"",
        sim(b_speed, ARROWS | MOMENTUM),
    ),
    item(
        A,
        1,
        "\"the resolution of render is the resolution of the simulation.\"",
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

/// A lattice to draw on: these cells hold these particles, the rest nothing. Nothing steps.
fn paint(width: i32, height: i32, cells: &[((i32, i32), Material)]) -> World {
    let mut w = World::new(width, height);
    for &((x, y), m) in cells {
        w.paint(x, y, m);
    }
    w
}

/// The cell exhibit's cells holding a particle.
const CELLS: [vocab::Cell; 3] = [
    vocab::Cell {
        address: Address::new(1, 0),
        phase: vocab::Phase(12),
        particle: Some(Particle::of(vocab::Material::Sand)),
        seed: vocab::Seed(0x5e1d),
    },
    vocab::Cell {
        address: Address::new(3, 2),
        phase: vocab::Phase(12),
        particle: Some(Particle::of(vocab::Material::Air)),
        seed: vocab::Seed(0xa73c),
    },
    vocab::Cell {
        address: Address::new(0, 3),
        phase: vocab::Phase(12),
        particle: Some(Particle::of(vocab::Material::Water)),
        seed: vocab::Seed(0x19f4),
    },
];

fn cell_at(at: (i32, i32)) -> vocab::Cell {
    CELLS.iter().find(|c| c.address.at() == at).copied().unwrap_or(CELLS[0])
}

/// The proposal exhibit's column: sand, falling, over air.
fn proposal_cells() -> [(Address, Particle); 3] {
    [
        (Address::new(0, 0), Particle::moving(vocab::Material::Sand, 40, 0.53)),
        (Address::new(0, 1), Particle::of(vocab::Material::Air)),
        (Address::new(0, 2), Particle::of(vocab::Material::Air)),
    ]
}

fn proposal_holds(a: Address) -> Option<Particle> {
    proposal_cells().iter().find(|c| c.0 == a).map(|c| c.1)
}

/// The proposal exhibit's proposal: B1 authors it, to take A1's sand.
fn proposal() -> vocab::Proposal {
    let (a1, b1) = (Address::new(0, 0), Address::new(0, 1));
    vocab::Proposal {
        origin: a1,
        cw: None,
        ccw: Some(b1),
        author: b1,
        committed: Commitment::Capacity(b1),
        verdict: Verdict::InEvaluate(a1),
        conditions: vec![Condition::MassBelow(b1, vocab::Mass(2))],
        effects: vec![
            (Outcome::Accepted, vec![Effect::Transfers(a1, b1), Effect::BecomesEnergy(b1, a1)]),
            (Outcome::Deflection, vec![Effect::TurnsAway(a1), Effect::EnergyTo(a1, b1)]),
        ],
    }
}

/// The proposal's fields as panel rows; sub-rows start with two spaces.
fn proposal_rows() -> Vec<(String, String)> {
    let p = proposal();
    let held = |a: Address| proposal_holds(a).map_or(format!("{a}: empty"), |q| format!("{a}: {q}"));
    let slot = |a: Option<Address>| a.map_or("nil".into(), held);
    let mut rows = vec![
        ("IDs".into(), format!("({}, CW {}, CCW {})", p.origin, vocab::or_nil(p.cw), vocab::or_nil(p.ccw))),
        ("  origin".into(), held(p.origin)),
        ("  CW target".into(), slot(p.cw)),
        ("  CCW target".into(), slot(p.ccw)),
        ("Authored by".into(), format!("{}, the target", p.author)),
        (
            "Committed".into(),
            match p.committed {
                Commitment::Capacity(a) => format!("{a}'s capacity for one particle"),
            },
        ),
        (
            "Verdict".into(),
            match p.verdict {
                Verdict::InEvaluate(a) => format!("given in {a}'s evaluate"),
            },
        ),
        ("Conditions".into(), String::new()),
    ];
    for c in &p.conditions {
        let met = if c.met(proposal_holds) { "met" } else { "not met" };
        let what = proposal_holds(c.cell()).map_or("empty".into(), |q| q.to_string());
        rows.push((format!("  {c}"), format!("{met}: {what}")));
    }
    rows.push(("Effects".into(), String::new()));
    for (outcome, effects) in &p.effects {
        for (k, e) in effects.iter().enumerate() {
            let name = if k == 0 { format!("  {outcome}") } else { String::new() };
            rows.push((name, e.to_string()));
        }
    }
    rows
}

/// The particle exhibit's particles, in A1, A2, A3.
fn particles() -> [Particle; 3] {
    [
        Particle::moving(vocab::Material::Water, 12, 0.45),
        Particle::moving(vocab::Material::Sand, 40, 0.53),
        Particle::moving(vocab::Material::Air, 8, 0.12),
    ]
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
}

pub struct Zoo {
    pub index: usize,
    /// The chosen exhibit's lattices (two for a twin), and which exhibit they were built for.
    pub runs: Vec<Demo>,
    built: Option<usize>,
    /// The navigator's and the caption's scroll, in pixels, and the drag scrolling one of them.
    scroll: f32,
    dragging: Option<Scroll>,
    /// Seconds since the exhibit was chosen: the turning heading's and the brush's clock.
    time: f32,
    /// What the last tap on a cell did.
    tapped: Option<String>,
    brush: Brush,
    /// The lattice exhibit's drawing (hexagons, bricks, graph) and the cell exhibit's chosen cell.
    mode: usize,
    chosen: usize,
}

/// Where the zoo's parts go.
#[derive(Clone, Copy, Debug, Default)]
pub struct Areas {
    pub nav: Rect,
    /// The lattices' room (split in two for a twin).
    pub lattice: Rect,
    /// The info panel: a band across the bottom of the viewport (none where the exhibit has none).
    pub panel: Rect,
    pub hud: Rect,
    /// The controls: a column on the viewport's right, or upright, a row along its bottom.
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
/// The lines of the particle exhibit's text, per cell.
const PARTICLE_LINES: usize = 10;
/// The info panel's line height, in text heights.
const PANEL_LINE: f32 = 1.45;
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
            Show::Turning => 0,
            Show::Brush => ARROWS,
            _ => 0,
        }
    }

    /// The cell whose neighborhood the renderer lights, if any.
    pub fn focus(&self) -> Option<(i32, i32)> {
        match self.item().show {
            Show::Sim { focus, .. } => focus,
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

    /// The cell exhibit's cells holding a particle, top to bottom: its choices.
    fn substance(&self) -> Vec<(i32, i32)> {
        let mut cells: Vec<(i32, i32)> = CELLS.iter().map(|c| c.address.at()).collect();
        cells.sort_by_key(|&(x, y)| (y, x));
        cells
    }

    /// The buttons under the lattice, when the exhibit has a choice instead of stepping.
    fn choices(&self) -> Vec<String> {
        match self.item().show {
            Show::Lattice => ["Hexagons", "Bricks", "Graph"].map(String::from).to_vec(),
            Show::Cell => self
                .substance()
                .iter()
                .map(|&at| cell_at(at).particle.map_or("Empty", |p| p.material.name()).to_string())
                .collect(),
            Show::Particle => (0..3).map(|x| Address::new(x, 0).to_string()).collect(),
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
        self.brush.cancel();
        self.chosen = 0;
        self.runs = match self.item().show {
            Show::Sim { build, .. } => vec![Demo::of(build())],
            Show::Resolution { build } => vec![Demo::of(build()), Demo::of(build())],
            Show::Turning => vec![Demo::of(b_turning())],
            Show::Lattice | Show::Neighborhood => vec![Demo::of(World::new(SMALL, SMALL))],
            Show::Cell => {
                let held = CELLS.iter().filter_map(|c| c.particle.map(|p| (c.address.at(), p.material.sim())));
                vec![Demo::of(paint(SMALL, SMALL, &held.collect::<Vec<_>>()))]
            }
            Show::Particle => vec![Demo::of(World::new(3, 1))],
            Show::Proposal => {
                let held = proposal_cells().map(|(a, p)| (a.at(), p.material.sim()));
                vec![Demo::of(paint(1, 3, &held))]
            }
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

    /// Lays the zoo out in `screen`. Upright, it is the wide layout turned a quarter clockwise:
    /// the navigator on top, the controls still at the bottom.
    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.75);
        let upright = portrait(s);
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
        // The controls sit with the viewport, clear of the config button's corner. Upright, an
        // exhibit with a panel keeps the controls' row even without controls, for that corner.
        let controls = self.stepped() || !self.choices().is_empty();
        let panel = self.panel_lines() > 0;
        let (viewport, bar) = if !controls && !(upright && panel) {
            (view, Rect::new(view.max(), Vec2::ZERO))
        } else if upright {
            let h = s.em(2.75);
            let w = if controls { (view.size.x - s.em(CONFIG_BUTTON)).max(s.em(10.0)) } else { 0.0 };
            (
                Rect::new(view.min, Vec2::new(view.size.x, view.size.y - h - g)),
                Rect::new(Vec2::new(view.min.x, view.max().y - h), Vec2::new(w, h)),
            )
        } else {
            let w = s.em(7.0);
            let h = (view.size.y - s.em(CONFIG_BUTTON)).max(s.em(10.0));
            (
                Rect::new(view.min, Vec2::new(view.size.x - w - g, view.size.y)),
                Rect::new(Vec2::new(view.max().x - w, view.min.y), Vec2::new(w, h)),
            )
        };
        let line = s.em(caption_text(s) * PANEL_LINE);
        let lines = self.panel_lines();
        let panel_h = if lines == 0 {
            0.0
        } else {
            (lines as f32 * line + s.em(1.0)).min(viewport.size.y * if upright { 0.5 } else { 0.42 })
        };
        // Without a controls column, the band stops short of the config button's corner.
        let panel_w = viewport.size.x - if !upright && !controls { s.em(CONFIG_BUTTON) } else { 0.0 };
        let panel = Rect::new(Vec2::new(viewport.min.x, viewport.max().y - panel_h), Vec2::new(panel_w, panel_h));
        let hud_lines = [CARD, TAP].iter().filter(|&&f| self.overlay() & f != 0).count();
        let hud_h = s.em(1.2) * hud_lines as f32 * caption_text(s);
        let above = panel.min.y - if panel_h > 0.0 { g } else { 0.0 };
        let hud = Rect::new(Vec2::new(viewport.min.x, above - hud_h), Vec2::new(viewport.size.x, hud_h));
        let top = hud.min.y - if hud_h > 0.0 { g * 0.5 } else { 0.0 };
        let lattice = Rect::new(viewport.min, Vec2::new(viewport.size.x, (top - viewport.min.y).max(0.0)));
        Areas { nav, lattice, panel, hud, bar }
    }

    /// How many lines the exhibit's info panel holds (none for most).
    fn panel_lines(&self) -> usize {
        match self.item().show {
            Show::Cell => self.chosen_cell().map_or(0, |at| cell_rows(at).len()),
            Show::Proposal => proposal_rows().len(),
            Show::Particle => PARTICLE_LINES,
            _ => 0,
        }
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
            Show::Cell | Show::Proposal | Show::Particle => inset(r, 0.08),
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
        }
    }

    pub fn drag(&mut self, p: Vec2, a: &Areas, s: Screen) {
        match self.dragging {
            Some(Scroll::Nav(last)) => {
                let room = (rows().len() as f32 * Self::nav_line(s) - a.nav.size.y).max(0.0);
                self.scroll = (self.scroll + last.y - p.y).clamp(0.0, room);
                self.dragging = Some(Scroll::Nav(p));
            }
            None => {}
        }
    }

    pub fn drag_end(&mut self) {
        self.dragging = None;
    }

    /// Draws the navigator, the overlays on the lattices, the info panel, the readouts and the controls.
    pub fn draw(&mut self, shapes: &mut Shapes, a: &Areas, fits: &[Fit], s: Screen) {
        shapes.view = View::PIXELS;
        self.draw_nav(shapes, a, s);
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
            self.draw_cell_panel(shapes, a, s);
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
            Show::Turning => {
                // A sixth of a turn every two seconds, continuously; never exactly at a neighbor.
                let d = vocab::Direction::new((self.time / 12.0 + 1.0 / 24.0).fract());
                let turn = d.turn();
                let [_, ccw, cw] = marks::tripling(TURN, turn);
                let (a, b) = d.shares();
                // Each neighbor's share of the direction, out of 100.
                let label = |at, side: &str, share: vocab::Share| Mark::Text {
                    at,
                    lines: vec![side.into(), share.to_string()],
                    paint: HIGHLIGHT,
                    size: Some(0.34),
                };
                vec![
                    marks::outline(marks::tripling(TURN, turn), HIGHLIGHT),
                    Mark::Heading { at: TURN, turn, paint: Paint::Solid(INK), reach: 3.4 },
                    label(ccw, "CCW", a),
                    label(cw, "CW", b),
                ]
            }
            Show::Cell => {
                let mut out = vec![Mark::Axes { cols: SMALL, rows: SMALL }];
                out.extend(self.chosen_cell().map(|at| marks::outline([at], HIGHLIGHT)));
                out
            }
            Show::Particle => {
                let mut out = vec![Mark::Axes { cols: 3, rows: 1 }];
                for (x, p) in particles().iter().enumerate() {
                    let at = (x as i32, 0);
                    if x == self.chosen {
                        out.push(Mark::Dot { at, paint: Paint::Solid(GOLD), radius: 0.5 });
                    }
                    out.push(Mark::Dot { at, paint: Paint::Solid(p.material.color()), radius: 0.42 });
                }
                for (x, p) in particles().iter().enumerate() {
                    let paint = Paint::Solid(if x == self.chosen { GOLD } else { INK });
                    let turn = p.velocity.direction.turn();
                    out.push(Mark::Heading { at: (x as i32, 0), turn, paint, reach: 0.0 });
                }
                out
            }
            Show::Proposal => {
                vec![
                    Mark::Axes { cols: 1, rows: 3 },
                    Mark::Outline { cells: vec![(0, 1)], paint: Paint::Solid(CYAN), weight: 0.1 },
                    Mark::Outline { cells: vec![(0, 0)], paint: Paint::Solid(GOLD), weight: 0.1 },
                    Mark::Heading {
                        at: (0, 0),
                        turn: proposal_cells()[0].1.velocity.direction.turn(),
                        paint: Paint::Solid(GOLD),
                        reach: 0.0,
                    },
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
    fn draw_cell_panel(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        match (self.item().show, self.chosen_cell()) {
            (Show::Cell, Some(at)) => draw_panel(shapes, a.panel, &cell_rows(at), s),
            (Show::Proposal, _) => draw_panel(shapes, a.panel, &proposal_rows(), s),
            (Show::Particle, _) => self.draw_particle_text(shapes, a.panel, s),
            _ => {}
        }
    }

    /// The particle row as text: each cell by name, and the particle it holds. Where three columns
    /// would be too narrow to read (a phone), only the chosen cell's.
    fn draw_particle_text(&self, shapes: &mut Shapes, r: Rect, s: Screen) {
        shapes.rounded_rect(r.center(), r.size, s.em(0.4), rgb(PANEL));
        let shown: Vec<usize> = if r.size.x < s.em(36.0) { vec![self.chosen] } else { (0..3).collect() };
        let col = r.size.x / shown.len() as f32;
        for (slot, &x) in shown.iter().enumerate() {
            let p = particles()[x];
            let d = p.velocity.direction;
            let ((n1, n2), (s1, s2)) = (d.between(), d.shares());
            let lines: [(usize, String); PARTICLE_LINES] = [
                (0, format!("Cell {}:", Address::new(x as u8, 0))),
                (1, format!("Particle: {p}")),
                (2, format!("Sub-cell position: {}", p.position)),
                (2, "Velocity:".into()),
                (3, format!("Momentum: {}", p.velocity.momentum)),
                (3, "Directionality:".into()),
                (4, format!("{} {s1}", n1.name())),
                (4, format!("{} {s2}", n2.name())),
                (2, format!("Material: {}", p.material.name())),
                (3, format!("Mass: {}", p.mass())),
            ];
            let line = (r.size.y - s.em(1.0)) / lines.len() as f32;
            let size = s.em(caption_text(s)).min(line / 1.3);
            let chosen = x == self.chosen;
            for (i, (level, text)) in lines.iter().enumerate() {
                let left = r.min.x + col * slot as f32 + s.em(0.8) + *level as f32 * size * 0.9;
                let room = r.min.x + col * (slot + 1) as f32 - left - s.em(0.3);
                let y = r.min.y + s.em(0.5) + (i as f32 + 0.5) * line;
                let color = match (chosen, *level) {
                    (true, _) => rgb(GOLD),
                    (false, 0) => rgb(DOC_INK),
                    (false, 1) => rgb(NOTE_INK),
                    _ => rgb(MUTED),
                };
                left_text(shapes, Vec2::new(left, y), size, &fit_text(shapes, text, size, room), color);
            }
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

/// `n` buttons across the bar, or down it where it is a column.
fn chooser(bar: Rect, n: usize, s: Screen) -> Vec<Rect> {
    if n == 0 || bar.size.y <= 0.0 {
        return Vec::new();
    }
    let gap = s.em(0.5);
    if bar.size.y > bar.size.x {
        let h = ((bar.size.y - gap * (n - 1) as f32) / n as f32).min(s.em(2.75));
        return (0..n)
            .map(|i| Rect::new(Vec2::new(bar.min.x, bar.min.y + i as f32 * (h + gap)), Vec2::new(bar.size.x, h)))
            .collect();
    }
    let w = ((bar.size.x - gap * (n - 1) as f32) / n as f32).min(s.em(9.0));
    let total = w * n as f32 + gap * (n - 1) as f32;
    let x0 = bar.min.x + (bar.size.x - total) * 0.5;
    (0..n).map(|i| Rect::new(Vec2::new(x0 + i as f32 * (w + gap), bar.min.y), Vec2::new(w, bar.size.y))).collect()
}

/// What a cell holds, by the doc's names, a row each; sub-rows start with two spaces.
fn cell_rows(at: (i32, i32)) -> Vec<(String, String)> {
    let c = cell_at(at);
    vec![
        ("Position".into(), c.address.to_string()),
        ("Phase".into(), c.phase.to_string()),
        ("Live particles".into(), c.particle.map_or("none".into(), |p| p.to_string())),
        ("Live contracts".into(), "none".into()),
        ("Active Fields".into(), "none".into()),
        ("Seed".into(), c.seed.to_string()),
        ("Published state".into(), "all of the above, to read".into()),
        ("Live state".into(), "all of the above".into()),
    ]
}

/// A panel of name / value rows.
fn draw_panel(shapes: &mut Shapes, r: Rect, rows: &[(String, String)], s: Screen) {
    shapes.rounded_rect(r.center(), r.size, s.em(0.4), rgb(PANEL));
    let pad = s.em(0.7);
    let indent = s.em(0.9);
    let gap = s.em(0.8);
    let room_y = r.size.y - s.em(1.0);
    // Each way of flowing the rows into one, two or three columns gives the text a size: the
    // largest at which, in every column, the rows fit down it and the widest name and value fit
    // side by side. The largest wins.
    let layout = |cols: Vec<Vec<(String, String)>>| {
        let col_w = r.size.x / cols.len() as f32;
        let widths: Vec<(f32, f32)> = cols
            .iter()
            .map(|c| {
                let names = c.iter().map(|(n, _)| shapes.text_width(1.0, n.trim_start())).fold(0.0, f32::max);
                let values = c.iter().map(|(_, v)| shapes.text_width(1.0, v)).fold(0.0, f32::max);
                (names, values)
            })
            .collect();
        let tallest = cols.iter().map(|c| c.len()).max().unwrap_or(1);
        let mut size = s.em(caption_text(s)).min(room_y / tallest as f32 / 1.3);
        for &(names, values) in &widths {
            size = size.min((col_w - 2.0 * pad - gap - indent) / (names + values).max(0.01));
        }
        (size, cols, widths, col_w, tallest)
    };
    let n = rows.len().max(1);
    let (size, cols, widths, col_w, tallest) = (1..=3)
        .map(|k| layout(columns(rows, n.div_ceil(k))))
        .fold(None, |best: Option<(f32, _, _, _, _)>, c| match best {
            Some(b) if b.0 >= c.0 => Some(b),
            _ => Some(c),
        })
        .unwrap();
    let line = (room_y / tallest as f32).min(size * 1.45);
    // Centered in the band.
    let top = r.min.y + (r.size.y - line * tallest as f32) * 0.5;
    for (k, c) in cols.iter().enumerate() {
        let left = r.min.x + col_w * k as f32;
        let split = left + pad + indent + widths[k].0 * size + gap;
        for (i, (name, value)) in c.iter().enumerate() {
            let y = top + (i as f32 + 0.5) * line;
            let sub = name.starts_with("  ");
            let x = left + pad + if sub { indent } else { 0.0 };
            let name = name.trim_start();
            let color = if sub { rgb(MUTED) } else { rgb(DOC_INK) };
            left_text(shapes, Vec2::new(x, y), size, &fit_text(shapes, name, size, split - x - s.em(0.3)), color);
            let room = left + col_w - pad - split;
            left_text(shapes, Vec2::new(split, y), size, &fit_text(shapes, value, size, room), rgb(0x8fd3e6));
        }
    }
}

/// Rows flowed into columns of at most `fit` rows, a row kept with the sub-rows under it (unless
/// they alone overflow a column).
fn columns(rows: &[(String, String)], fit: usize) -> Vec<Vec<(String, String)>> {
    let mut groups: Vec<Vec<(String, String)>> = Vec::new();
    for row in rows {
        match groups.last_mut() {
            Some(g) if row.0.starts_with("  ") => g.push(row.clone()),
            _ => groups.push(vec![row.clone()]),
        }
    }
    let fit = fit.max(groups.iter().map(|g| g.len()).max().unwrap_or(1));
    // Balance: the fewest columns that hold it, then as even as they go.
    let need = |cap: usize| {
        let mut cols = 1;
        let mut used = 0;
        for g in &groups {
            if used + g.len() > cap {
                cols += 1;
                used = 0;
            }
            used += g.len();
        }
        cols
    };
    let n = need(fit);
    let cap = (1..=fit).find(|&c| need(c) <= n).unwrap_or(fit);
    let mut out: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for g in groups {
        if out.last().is_some_and(|c| !c.is_empty() && c.len() + g.len() > cap) {
            out.push(Vec::new());
        }
        out.last_mut().unwrap().extend(g);
    }
    out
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
    fn zoo_text_uses_only_glyphs_the_font_has() {
        let ok = |c: char| (' '..='~').contains(&c) || "×·…".contains(c);
        for i in ITEMS {
            assert!(i.title.chars().all(ok), "{}", i.title);
        }
    }
}
