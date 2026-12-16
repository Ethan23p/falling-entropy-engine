//! The zoo (a mode of the doc's View, opened with `?demo`): the entities of the grid and sub-cell
//! model (`v3::grid`), each property with an exhibit of its own, drawn straight from that data.
//!
//! One focal point at a time. The viewport fills the top; the bottom fifth is a strip holding the
//! menu and the panel side by side, with one text size.
//! - The menu is a tree: every entity with its properties. Selecting an entity shows it on the
//!   lattice; selecting a property shows how that property is represented inside the entity.
//! - The panel scrolls (drag it). It holds what's selected, the zoo's note, and the data of one
//!   instance (tap a cell or a packet to pick it), pointing at it with one line.
//!
//! Packets have no identity: the zoo keeps its own list of them, as an observer would, and the
//! grid caches them from it.

use std::cell::{Cell, RefCell};

use engine::glam::Vec2;
use engine::{Input, Pointer, Screen, Shapes, rgba};
use v3::Pos;
use v3::colour::PALETTE;
use v3::grid::{AIR, DISTANCE, FIELDS, GRAVITY, Grid, MAX_SPEED, Packet, Physics, SAND};

use crate::overlay::{self, BACKDROP, INK, MUTED, NOTE_INK, PANEL, SURFACE};
use crate::view::Rect;

/// Every item of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Cell,
    CellPosition,
    CellPhase,
    CellFields,
    CellCached,
    CellFeedback,
    Packet,
    PacketMass,
    PacketPosition,
    PacketVelocity,
    PacketIntention,
    PacketColour,
    PacketPhase,
    Vacuum,
    Field,
    Physics,
    PhysicsSpace,
    PhysicsConstants,
    PhysicsBoundaries,
}

struct Entry {
    item: Item,
    /// 0 for an entity, 1 for its properties.
    depth: u8,
    /// The plan's words.
    name: &'static str,
    /// The menu's label.
    short: &'static str,
    /// The zoo's own note.
    note: &'static str,
}

const fn e(item: Item, depth: u8, name: &'static str, short: &'static str, note: &'static str) -> Entry {
    Entry { item, depth, name, short, note }
}

const TREE: &[Entry] = &[
    e(
        Item::Cell,
        0,
        "Cell",
        "Cell",
        "A place on the lattice. The selected cell's hexagon (its region) is lit, its six neighbours outlined. Tap a cell to pick it.",
    ),
    e(
        Item::CellPosition,
        1,
        "position",
        "position",
        "Constant. The lattice's rows run across; its columns zigzag down through offset rows. The cell's place is read off both, beside its x, y.",
    ),
    e(
        Item::CellPhase,
        1,
        "phase",
        "phase",
        "The badge on every cell. Move the phase slider: at each phase, every cell gives feedback, steps its packets, then caches.",
    ),
    e(
        Item::CellFields,
        1,
        "fields",
        "fields",
        "The cell's value of each field: gravity (its height) and distance (cells from the source). Tap a cell to make it the distance field's source.",
    ),
    e(
        Item::CellCached,
        1,
        "cached packets",
        "cached",
        "The packets whose position lies in the cell's hexagon, at full colour; every other packet dimmed.",
    ),
    e(
        Item::CellFeedback,
        1,
        "published feedback",
        "feedback",
        "For each packet intending into the cell, the cell's share of gravity's impulse: its weight at the intention, times mass, toward down. Arrows drawn 8 times longer.",
    ),
    e(
        Item::Packet,
        0,
        "Packet",
        "Packet",
        "A loose package of data, with a location independent of any cell. The selected packet loops across the lattice; the hexagon caching it is tinted, handing off as it goes. Tap a packet to pick it.",
    ),
    e(
        Item::PacketMass,
        1,
        "mass",
        "mass",
        "Air is 1, sand is 2, drawn by size. The arrows are gravity's impulse, which scales with mass, so each changes velocity alike (impulse over mass). Drawn 8 times longer.",
    ),
    e(
        Item::PacketPosition,
        1,
        "sub-cell position",
        "position",
        "The packet in the triangle holding it, a line to each corner cell, thick by that cell's weight (the weights sum to 1). Drag the packet and the weights shift.",
    ),
    e(
        Item::PacketVelocity,
        1,
        "velocity",
        "velocity",
        "Magnitude and direction, per phase. The ring is max speed: one cell spacing per phase.",
    ),
    e(
        Item::PacketIntention,
        1,
        "intention",
        "intention",
        "A ghost where the packet intends to be next phase, with the intention's 3 nearest cells lit: the cells that give it feedback.",
    ),
    e(Item::PacketColour, 1, "colour", "colour", "The packet's colour, ringed in the palette's cycle."),
    e(
        Item::PacketPhase,
        1,
        "phase",
        "phase",
        "The badge on the packet, beside the badges of its 3 nearest cells. A packet steps inside its caching cell's step.",
    ),
    e(
        Item::Vacuum,
        0,
        "Vacuum",
        "Vacuum",
        "How we explicitly refer to nothing: hatched, every cell caching no packet.",
    ),
    e(
        Item::Field,
        0,
        "Field",
        "Field",
        "The distance field: 0 at the source cell, counting up by 1 per cell away, spreading one cell per phase (move the phase slider). Shading is the value; one arrow per triangle points down its slope. Tap a cell to move the source.",
    ),
    e(
        Item::Physics,
        0,
        "Physics",
        "Physics",
        "Space, constants and boundaries: the play field within its outer boundary.",
    ),
    e(
        Item::PhysicsSpace,
        1,
        "space",
        "space",
        "The same lattice two ways, in turn: hexagons, each cell's region, for ownership; triangles between cell centres, for feedback.",
    ),
    e(
        Item::PhysicsConstants,
        1,
        "constants",
        "constants",
        "Capacity: the most packets a cell can cache. The bar fills with the selected cell's cached packets.",
    ),
    e(Item::PhysicsBoundaries, 1, "boundaries", "boundaries", "The outer boundary, lit."),
];

const ENTITIES: [Item; 5] = [Item::Cell, Item::Packet, Item::Vacuum, Item::Field, Item::Physics];
/// Feedback and gravity impulses are drawn this many times longer than they are.
const IMPULSE_SCALE: f32 = 8.0;
/// How many phases of the update cycle the slider holds.
const PHASES: usize = 3;

/// The instance whose data the panel holds: a cell, or a packet by the zoo's own count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Instance {
    Cell(usize),
    Packet(usize),
}

pub struct Zoo3 {
    /// The grid and packets shown: the phase the slider is on.
    grid: Grid,
    /// The zoo's list of packets, as shown.
    packets: Vec<Packet>,
    /// The packets at the start, and the grid and packets after each phase of the update cycle.
    start: Vec<Packet>,
    frames: Vec<(Grid, Vec<Packet>)>,
    /// The phase the slider is on: 0 is the start.
    scrub: usize,
    /// The distance field's source cell.
    source: usize,
    selected: Item,
    cell: usize,
    packet: usize,
    instance: Instance,
    time: f32,
    /// When the Packet exhibit began its loop.
    loop_start: f32,
    /// The tappable chips (menu) as last drawn.
    hits: RefCell<Vec<(Rect, Item)>>,
    scroll: f32,
    content: Cell<f32>,
    dragging: Option<f32>,
    /// Is a drag moving the selected packet?
    moving: bool,
    /// Is a drag moving the phase slider?
    scrubbing: bool,
}

/// Where everything sits this frame.
#[derive(Clone, Copy)]
pub struct Areas {
    pub view: Rect,
    pub menu: Rect,
    panel: Rect,
    /// The phase slider, above the menu.
    scrub: Rect,
    /// The one text size of the strip.
    size: f32,
    /// Sim units to pixels.
    scale: f32,
    origin: Vec2,
}

impl Default for Zoo3 {
    fn default() -> Self {
        Zoo3::build()
    }
}

impl Zoo3 {
    fn build() -> Zoo3 {
        let grid = Grid::new(Physics::new(4, 4));
        let start = scene();
        let source = grid.at(1, 1).unwrap_or(0);
        let cell = grid.region(start[5].position);
        let mut zoo = Zoo3 {
            grid,
            packets: start.clone(),
            start,
            frames: Vec::new(),
            scrub: 0,
            source,
            selected: Item::Cell,
            cell,
            packet: 2,
            instance: Instance::Cell(cell),
            time: 0.0,
            loop_start: 0.0,
            hits: RefCell::new(Vec::new()),
            scroll: 0.0,
            content: Cell::new(0.0),
            dragging: None,
            moving: false,
            scrubbing: false,
        };
        zoo.record();
        zoo
    }

    /// Runs the update cycle for every phase the slider holds, from the start, and shows the
    /// phase the slider is on. The zoo follows each packet by working out its step as its cell
    /// does.
    fn record(&mut self) {
        let mut grid = Grid::new(self.grid.physics);
        grid.cache(&self.start);
        grid.give_feedback();
        let mut packets = self.start.clone();
        self.frames = vec![(grid.clone(), packets.clone())];
        for _ in 0..PHASES {
            packets = packets.iter().map(|p| grid.step_packet(p)).collect();
            grid.pass(self.source);
            self.frames.push((grid.clone(), packets.clone()));
        }
        self.show();
    }

    /// Shows the phase the slider is on.
    fn show(&mut self) {
        let (grid, packets) = self.frames[self.scrub].clone();
        self.grid = grid;
        self.packets = packets;
    }
}

/// Air and sand scattered over the lattice, three sand crowded into one cell.
fn scene() -> Vec<Packet> {
    let sand = PALETTE[0];
    let air = PALETTE[2];
    let list: [(u8, f32, f32, f32, f32); 9] = [
        (SAND, 0.4, 0.3, 0.15, 0.05),
        (SAND, 2.2, 0.35, -0.1, 0.0),
        (AIR, 1.3, 1.2, 0.2, -0.1),
        (AIR, 3.1, 1.5, -0.15, 0.1),
        (SAND, 0.9, 2.2, 0.1, -0.15),
        (SAND, 2.4, 0.8, 0.05, 0.05),
        (SAND, 2.62, 0.92, -0.05, 0.0),
        (SAND, 2.45, 1.04, 0.0, -0.1),
        (AIR, 3.2, 2.5, -0.1, -0.15),
    ];
    list.iter()
        .map(|&(mass, x, y, vx, vy)| {
            Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), if mass == SAND { sand } else { air })
        })
        .collect()
}

fn entry(item: Item) -> &'static Entry {
    TREE.iter().find(|t| t.item == item).expect("item in tree")
}

/// The entity an item belongs to (an entity belongs to itself).
fn entity_of(item: Item) -> Item {
    let i = TREE.iter().position(|t| t.item == item).expect("item in tree");
    TREE[..=i].iter().rev().find(|t| t.depth == 0).expect("an entity").item
}

/// An entity's items below it, in order.
fn children(entity: Item) -> Vec<Item> {
    let i = TREE.iter().position(|t| t.item == entity).expect("entity in tree");
    TREE[i + 1..].iter().take_while(|t| t.depth > 0).map(|t| t.item).collect()
}

fn pt(p: Pos) -> String {
    format!("{:.2}, {:.2}", p.x, p.y)
}

fn to_screen(a: &Areas, p: Pos) -> Vec2 {
    a.origin + Vec2::new(p.x, p.y) * a.scale
}

fn to_sim(a: &Areas, p: Vec2) -> Pos {
    let q = (p - a.origin) / a.scale;
    Pos::new(q.x, q.y)
}

/// A hexagon's corner `k` (0..6) around `c`, its region one cell spacing across its flat sides.
fn hex_corner(c: Vec2, scale: f32, k: usize) -> Vec2 {
    let angle = std::f32::consts::FRAC_PI_6 + k as f32 * std::f32::consts::FRAC_PI_3;
    c + Vec2::from_angle(angle) * (scale / 3f32.sqrt())
}

/// A cell's hexagon, filled: three bands across it, at 0, 60 and 120 degrees. Opaque, so the
/// bands' overlaps don't show.
fn hex_fill(shapes: &mut Shapes, c: Vec2, scale: f32, color: u32) {
    let band = Vec2::new(scale, scale / 3f32.sqrt());
    for k in 0..3 {
        shapes.rect(c, band, rgba(color, 1.0)).rotate(k as f32 * std::f32::consts::FRAC_PI_3);
    }
}

fn hex_outline(shapes: &mut Shapes, c: Vec2, scale: f32, width: f32, color: [f32; 4]) {
    for k in 0..6 {
        overlay::line(shapes, hex_corner(c, scale, k), hex_corner(c, scale, k + 1), width, color);
    }
}

/// `text` broken into lines no wider than `width`.
fn wrap(shapes: &Shapes, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().expect("a line");
        let candidate = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if shapes.text_width(size, &candidate) > width && !last.is_empty() {
            lines.push(word.to_string());
        } else {
            *last = candidate;
        }
    }
    lines
}

impl Zoo3 {
    fn entity(&self) -> Item {
        entity_of(self.selected)
    }

    fn on(&self, item: Item) -> bool {
        self.selected == item
    }

    /// The grid caches the zoo's packets again, and gives feedback for them.
    fn recache(&mut self) {
        for p in &mut self.packets {
            p.intention = p.position + p.velocity;
        }
        self.grid.cache(&self.packets);
        self.grid.give_feedback();
    }

    fn cell_name(&self, i: usize) -> String {
        let c = &self.grid.cells[i];
        format!("r{} c{}", c.row, c.column)
    }

    fn packet_name(&self, p: &Packet) -> String {
        format!("{} at {}", p.matter(), pt(p.position))
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        if self.on(Item::Packet) && !self.moving {
            let j = self.packet;
            // A figure eight around where the packet started, starting there.
            let t = (self.time - self.loop_start) * 0.5;
            let (lo, hi) = self.grid.physics.boundary;
            let home = self.frames[self.scrub].1[j].position;
            let p = home + Pos::new(t.sin() * 0.7, (t * 2.0).sin() * 0.3);
            self.packets[j].position = Pos::new(p.x.clamp(lo.x + 0.2, hi.x - 0.2), p.y.clamp(lo.y + 0.2, hi.y - 0.2));
            self.recache();
        }
    }

    pub fn areas(&self, s: Screen) -> Areas {
        let g = s.em(0.5);
        let portrait = s.size.y > s.size.x;
        let strip_h = (s.size.y * 0.2).max(s.em(7.5));
        let width = s.size.x - 2.0 * g;
        let top = s.size.y - g - strip_h;
        let menu_w = (width - g) * if portrait { 0.5 } else { 0.42 };
        let menu = Rect::new(Vec2::new(g, top), Vec2::new(menu_w, strip_h));
        let panel = Rect::new(Vec2::new(g * 2.0 + menu_w, top), Vec2::new(width - g - menu_w, strip_h));
        let size = (strip_h / 7.0).clamp(s.em(0.5), s.em(1.1));
        let scrub_h = s.em(2.6);
        let scrub_w = if portrait { width } else { menu_w };
        let scrub = Rect::new(Vec2::new(g, top - g - scrub_h), Vec2::new(scrub_w, scrub_h));
        let view = Rect::new(Vec2::splat(g), Vec2::new(width, scrub.min.y - 2.0 * g));
        // Fit the outer boundary, with room for the row and column labels.
        let (lo, hi) = self.grid.physics.boundary;
        let (lo, hi) = (Vec2::new(lo.x - 0.6, lo.y - 0.6), Vec2::new(hi.x + 0.2, hi.y + 0.2));
        let scale = (view.size.x / (hi.x - lo.x)).min(view.size.y / (hi.y - lo.y));
        let origin = view.center() - (lo + hi) * 0.5 * scale;
        Areas { view, menu, panel, scrub, size, scale, origin }
    }

    pub fn tap(&mut self, p: Vec2, a: &Areas) {
        if a.scrub.contains(p) {
            self.scrub_to(p.x, a);
            return;
        }
        let hit = self.hits.borrow().iter().find(|(r, _)| r.contains(p)).map(|h| h.1);
        if let Some(item) = hit {
            self.select(item);
            return;
        }
        if !a.view.contains(p) {
            return;
        }
        if let Some(j) = self.packet_at(a, p) {
            if self.selected == Item::Packet && j != self.packet {
                self.show();
                self.loop_start = self.time;
            }
            self.packet = j;
            self.instance = Instance::Packet(j);
            if self.entity() != Item::Packet {
                self.select(Item::Packet);
            }
            self.scroll = 0.0;
            return;
        }
        let q = to_sim(a, p);
        let (lo, hi) = self.grid.physics.boundary;
        if q.x < lo.x || q.y < lo.y || q.x > hi.x || q.y > hi.y {
            return;
        }
        let i = self.grid.region(q);
        self.cell = i;
        self.instance = Instance::Cell(i);
        if matches!(self.selected, Item::Field | Item::CellFields) {
            self.source = i;
            self.record();
        }
        if !matches!(self.entity(), Item::Cell | Item::Field | Item::Physics | Item::Vacuum) {
            self.selected = Item::Cell;
        }
        self.scroll = 0.0;
    }

    pub fn pointer(&mut self, _p: Pointer, _a: &Areas) {}

    /// Dragging in the panel scrolls it; dragging a packet (with its position selected) moves it.
    pub fn drag(&mut self, input: Input, a: &Areas) {
        match input {
            Input::DragStart(p) if a.panel.contains(p) => self.dragging = Some(p.y),
            Input::DragStart(p) if a.scrub.contains(p) => {
                self.scrubbing = true;
                self.scrub_to(p.x, a);
            }
            Input::Drag(p) if self.scrubbing => self.scrub_to(p.x, a),
            Input::DragEnd(_) if self.scrubbing => self.scrubbing = false,
            Input::DragStart(p) if a.view.contains(p) && self.entity() == Item::Packet => {
                if let Some(j) = self.packet_at(a, p) {
                    self.packet = j;
                    self.instance = Instance::Packet(j);
                    self.moving = true;
                }
            }
            Input::Drag(p) if self.moving => {
                let (lo, hi) = self.grid.physics.boundary;
                let q = to_sim(a, p);
                let q = Pos::new(q.x.clamp(lo.x + 0.05, hi.x - 0.05), q.y.clamp(lo.y + 0.05, hi.y - 0.05));
                // Moving a packet moves it at the start; every phase after follows from there.
                self.start[self.packet].position = q;
                self.start[self.packet].intention = q + self.start[self.packet].velocity;
                self.scrub = 0;
                self.record();
            }
            Input::DragEnd(_) if self.moving => self.moving = false,
            Input::Drag(p) => {
                if let Some(last) = self.dragging {
                    let room = (self.content.get() - a.panel.size.y).max(0.0);
                    self.scroll = (self.scroll - (p.y - last)).clamp(0.0, room);
                    self.dragging = Some(p.y);
                }
            }
            Input::DragEnd(_) => self.dragging = None,
            _ => {}
        }
    }

    /// The slider's track: where its stops lie, left to right.
    fn scrub_track(&self, a: &Areas) -> (f32, f32) {
        let pad = a.size * 5.5;
        (a.scrub.min.x + pad, a.scrub.max().x - a.size * 1.6)
    }

    /// Moves the slider to the stop nearest `x`, and shows that phase.
    fn scrub_to(&mut self, x: f32, a: &Areas) {
        let (left, right) = self.scrub_track(a);
        let t = ((x - left) / (right - left)).clamp(0.0, 1.0);
        let k = (t * PHASES as f32).round() as usize;
        if k != self.scrub {
            self.scrub = k;
            self.loop_start = self.time;
            self.show();
        }
    }

    /// The phase slider: a stop for the start and for each phase after it.
    fn draw_scrubber(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let r = a.scrub;
        shapes.rounded_rect(r.center(), r.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let (left, right) = self.scrub_track(a);
        let y = r.center().y - s.em(0.25);
        let size = a.size;
        shapes.text(Vec2::new(r.min.x + size * 2.4, r.center().y), size * 0.8, "phase", rgba(MUTED, 1.0));
        overlay::line(shapes, Vec2::new(left, y), Vec2::new(right, y), s.em(0.08), rgba(MUTED, 0.7));
        let lit = overlay::pulse(self.time);
        let stop = |k: usize| left + (right - left) * k as f32 / PHASES as f32;
        overlay::line(shapes, Vec2::new(left, y), Vec2::new(stop(self.scrub), y), s.em(0.1), rgba(lit, 0.9));
        for k in 0..=PHASES {
            let x = stop(k);
            let on = k == self.scrub;
            let (radius, color) = if on { (s.em(0.42), lit) } else { (s.em(0.24), MUTED) };
            shapes
                .circle(Vec2::new(x, y), radius, rgba(if on { color } else { PANEL }, 1.0))
                .outline(s.em(0.06), rgba(color, 1.0));
            let label = if k == 0 { "start".to_string() } else { k.to_string() };
            shapes.text(Vec2::new(x, y + s.em(0.85)), size * 0.75, &label, rgba(if on { INK } else { MUTED }, 1.0));
        }
    }

    fn select(&mut self, item: Item) {
        if entity_of(item) != self.entity() {
            self.scroll = 0.0;
        }
        // Leaving the Packet exhibit puts the looping packet back where it started.
        if self.selected == Item::Packet && item != Item::Packet {
            self.show();
        }
        if item == Item::Packet && self.selected != Item::Packet {
            self.loop_start = self.time;
        }
        self.selected = item;
        self.instance = match entity_of(item) {
            Item::Packet => Instance::Packet(self.packet),
            _ => Instance::Cell(self.cell),
        };
    }

    fn packet_at(&self, a: &Areas, p: Vec2) -> Option<usize> {
        let reach = (a.scale * 0.25).max(a.size * 1.4);
        (0..self.packets.len())
            .map(|j| (j, to_screen(a, self.packets[j].position).distance(p)))
            .filter(|&(_, d)| d < reach)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(j, _)| j)
    }

    fn radius(&self, a: &Areas, p: &Packet) -> f32 {
        (0.07 + 0.045 * p.mass as f32) * a.scale
    }

    pub fn draw(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        shapes.rect(s.size * 0.5, s.size, rgba(BACKDROP, 1.0));
        self.draw_space(shapes, a, s);
        self.draw_boundary(shapes, a, s);
        self.draw_axes(shapes, a, s);
        self.draw_field(shapes, a, s);
        self.draw_cells(shapes, a, s);
        self.draw_packets(shapes, a, s);
        self.draw_packet_exhibit(shapes, a, s);
        self.hits.borrow_mut().clear();
        self.draw_scrubber(shapes, a, s);
        let size = self.strip_size(shapes, a);
        self.draw_menu(shapes, a, s, size);
        self.draw_panel(shapes, a, s, size);
    }

    /// The lattice: hexagons, or triangles in Space's second half.
    fn draw_space(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let g = &self.grid;
        let triangles_turn = self.on(Item::PhysicsSpace) && (self.time / 2.5) as u32 % 2 == 1;
        let line = s.em(0.04);
        for (i, cell) in g.cells.iter().enumerate() {
            let c = to_screen(a, cell.position);
            let mut fill = overlay::mix(BACKDROP, SURFACE, 0.55);
            if self.on(Item::Field) {
                let v = cell.fields[DISTANCE];
                fill = if v.is_finite() {
                    overlay::mix(0x4a86d8, 0x161a22, (v / 6.0).min(1.0))
                } else {
                    overlay::mix(BACKDROP, SURFACE, 0.3)
                };
            }
            if (self.on(Item::Cell) || self.on(Item::CellCached)) && i == self.cell {
                fill = overlay::mix(SURFACE, overlay::pulse(self.time), 0.35);
            }
            if self.on(Item::Packet) && i == g.region(self.packets[self.packet].position) {
                fill = overlay::mix(SURFACE, self.packets[self.packet].colour, 0.4);
            }
            if !triangles_turn {
                hex_fill(shapes, c, a.scale * 0.97, fill);
            }
            if self.on(Item::Vacuum) && cell.cached.is_empty() {
                // Hatching: chords of the hexagon's inner circle.
                let r = a.scale * 0.42;
                for k in -2..=2 {
                    let off = k as f32 * r * 0.4;
                    let half = (r * r - off * off).max(0.0).sqrt();
                    let n = Vec2::new(1.0, -1.0).normalize();
                    let along = Vec2::new(1.0, 1.0).normalize();
                    overlay::line(
                        shapes,
                        c + n * off - along * half,
                        c + n * off + along * half,
                        line,
                        rgba(MUTED, 0.5),
                    );
                }
            }
        }
        if triangles_turn {
            for t in g.triangles() {
                for k in 0..3 {
                    let (p, q) = (g.cells[t[k]].position, g.cells[t[(k + 1) % 3]].position);
                    overlay::line(shapes, to_screen(a, p), to_screen(a, q), line * 1.5, rgba(NOTE_INK, 0.55));
                }
            }
        } else if self.on(Item::PhysicsSpace) {
            for cell in &g.cells {
                hex_outline(shapes, to_screen(a, cell.position), a.scale, line * 1.5, rgba(NOTE_INK, 0.55));
            }
        }
        if self.on(Item::PhysicsSpace) {
            let label = if triangles_turn { "triangles: feedback" } else { "hexagons: ownership" };
            let at = Vec2::new(a.view.center().x, a.view.min.y + s.em(0.7));
            shapes.text(at, s.em(0.9), label, rgba(NOTE_INK, 1.0));
        }
        // The selected cell's neighbours, outlined.
        if self.on(Item::Cell) {
            let l = overlay::pulse(self.time);
            for j in g.neighbours(self.cell) {
                hex_outline(shapes, to_screen(a, g.cells[j].position), a.scale * 0.9, s.em(0.06), rgba(l, 0.7));
            }
        }
    }

    fn draw_boundary(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let (lo, hi) = self.grid.physics.boundary;
        let (p, q) = (to_screen(a, lo), to_screen(a, hi));
        let lit = matches!(self.selected, Item::Physics | Item::PhysicsBoundaries);
        let (color, width) =
            if lit { (rgba(overlay::pulse(self.time), 0.9), s.em(0.14)) } else { (rgba(MUTED, 0.5), s.em(0.05)) };
        shapes.rect((p + q) * 0.5, q - p, rgba(0, 0.0)).outline(width, color);
    }

    /// Position's axes: the rows across, the columns zigzagging down; the selected cell's own lit.
    fn draw_axes(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.on(Item::CellPosition) {
            return;
        }
        let g = &self.grid;
        let sel = &g.cells[self.cell];
        let (rows, columns) = (g.physics.rows as i64, g.physics.columns as i64);
        let lit = overlay::pulse(self.time);
        let (lo, hi) = g.physics.boundary;
        for r in 0..rows {
            let y = g.cells[g.at(r, 0).unwrap_or(0)].position.y;
            let own = r == sel.row;
            let color = if own { rgba(lit, 0.9) } else { rgba(MUTED, 0.35) };
            let (p, q) = (to_screen(a, Pos::new(lo.x, y)), to_screen(a, Pos::new(hi.x, y)));
            overlay::line(shapes, p, q, s.em(if own { 0.08 } else { 0.03 }), color);
            let ink = if own { lit } else { MUTED };
            shapes.text(p - Vec2::new(a.scale * 0.3, 0.0), s.em(0.7), &format!("r{r}"), rgba(ink, 1.0));
        }
        for c in 0..columns {
            let own = c == sel.column;
            let color = if own { rgba(lit, 0.9) } else { rgba(MUTED, 0.35) };
            let mut last: Option<Vec2> = None;
            for r in 0..rows {
                let p = to_screen(a, g.cells[g.at(r, c).unwrap_or(0)].position);
                if let Some(l) = last {
                    overlay::line(shapes, l, p, s.em(if own { 0.08 } else { 0.03 }), color);
                }
                last = Some(p);
            }
            let top = to_screen(a, Pos::new(g.cells[g.at(0, c).unwrap_or(0)].position.x, lo.y))
                - Vec2::new(0.0, a.scale * 0.25);
            let ink = if own { lit } else { MUTED };
            shapes.text(top, s.em(0.7), &format!("c{c}"), rgba(ink, 1.0));
        }
        let at = to_screen(a, sel.position) + Vec2::new(a.scale * 0.15, -a.scale * 0.42);
        let text = format!("r{} c{}  ·  {}", sel.row, sel.column, pt(sel.position));
        overlay::chip(shapes, at, &text, s.em(0.75), INK, Some(lit));
    }

    /// The distance field's slope, one arrow per triangle, pointing down it (toward the source).
    fn draw_field(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if !self.on(Item::Field) {
            return;
        }
        let g = &self.grid;
        for t in g.triangles() {
            let slope = g.slope(t, DISTANCE);
            if slope.length() < 1e-4 {
                continue;
            }
            let centre = t.iter().fold(Pos::new(0.0, 0.0), |acc, &i| acc + g.cells[i].position) * (1.0 / 3.0);
            let down = slope * (-0.22 / slope.length());
            let (p, q) = (to_screen(a, centre - down), to_screen(a, centre + down));
            overlay::arrow(shapes, p, q, s.em(0.05), rgba(NOTE_INK, 0.7));
        }
        for cell in &g.cells {
            let v = cell.fields[DISTANCE];
            let text = if v.is_finite() { format!("{v:.0}") } else { "·".into() };
            shapes.text(to_screen(a, cell.position), s.em(0.75), &text, rgba(INK, 0.9));
        }
        let c = to_screen(a, g.cells[self.source].position);
        let l = overlay::pulse(self.time);
        shapes.circle(c, a.scale * 0.3, rgba(l, 0.0)).outline(s.em(0.1), rgba(l, 0.9));
    }

    /// Each cell as a point; badges, values and feedback where their property is selected.
    fn draw_cells(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let g = &self.grid;
        let lit = overlay::pulse(self.time);
        let near: Vec<usize> = match self.selected {
            Item::PacketIntention => g.nearest(self.packets[self.packet].intention).to_vec(),
            Item::PacketPhase => g.nearest(self.packets[self.packet].position).to_vec(),
            _ => Vec::new(),
        };
        for (i, cell) in g.cells.iter().enumerate() {
            let c = to_screen(a, cell.position);
            if self.on(Item::Field) {
                continue;
            }
            let point = if near.contains(&i) { rgba(lit, 1.0) } else { rgba(INK, 0.35) };
            shapes.circle(c, s.em(0.12), point);
            if self.on(Item::CellPhase) || (self.on(Item::PacketPhase) && near.contains(&i)) {
                let ready = g.ready(i);
                let tint = if ready { Some(NOTE_INK) } else { None };
                overlay::badge(
                    shapes,
                    c,
                    &cell.phase.to_string(),
                    s.em(0.75),
                    if i == self.cell { Some(lit) } else { tint },
                );
            }
            if near.contains(&i) && self.on(Item::PacketIntention) {
                shapes.circle(c, a.scale * 0.2, rgba(lit, 0.0)).outline(s.em(0.08), rgba(lit, 0.9));
                let ghost = to_screen(a, self.packets[self.packet].intention);
                overlay::line(shapes, c, ghost, s.em(0.04), rgba(lit, 0.6));
            }
        }
        let sel = &g.cells[self.cell];
        let c = to_screen(a, sel.position);
        if self.on(Item::CellFields) {
            let gravity = format!("gravity {:.2}", sel.fields[GRAVITY]);
            let d = sel.fields[DISTANCE];
            let distance = if d.is_finite() { format!("distance {d:.0}") } else { "distance ·".into() };
            let size = s.em(0.75);
            let at = c + Vec2::new(a.scale * 0.2, -size * 0.9);
            overlay::chip(shapes, at, &gravity, size, INK, Some(lit));
            overlay::chip(shapes, at + Vec2::new(0.0, size * 1.7), &distance, size, INK, Some(lit));
            let src = to_screen(a, g.cells[self.source].position);
            shapes.circle(src, a.scale * 0.3, rgba(NOTE_INK, 0.0)).outline(s.em(0.06), rgba(NOTE_INK, 0.8));
        }
        if self.on(Item::CellFeedback) {
            for f in &sel.feedback {
                let from = to_screen(a, f.position);
                overlay::line(shapes, c, from, s.em(0.04), rgba(lit, 0.5));
                let to = to_screen(a, f.position + f.impulse * IMPULSE_SCALE);
                overlay::arrow(shapes, from, to, s.em(0.08), rgba(0xff8a2a, 1.0));
                let label = format!("{:.2}", f.weight);
                let side = if from.x >= c.x { 1.0 } else { -1.0 };
                overlay::badge(shapes, to + Vec2::new(side * s.em(1.2), 0.0), &label, s.em(0.6), Some(lit));
            }
        }
        if self.on(Item::PhysicsConstants) {
            // A bar beside the selected cell, filling with its cached packets against capacity.
            let n = sel.cached.len();
            let cap = g.physics.capacity;
            let size = Vec2::new(a.scale * 1.6, s.em(0.6));
            let at = c + Vec2::new(0.0, -a.scale * 0.7);
            shapes.rounded_rect(at, size, size.y * 0.5, rgba(PANEL, 0.95)).outline(s.em(0.05), rgba(MUTED, 0.8));
            let w = size.x * n as f32 / cap as f32;
            let fill_c = at - Vec2::new((size.x - w) * 0.5, 0.0);
            shapes.rounded_rect(fill_c, Vec2::new(w.max(size.y * 0.2), size.y), size.y * 0.5, rgba(lit, 1.0));
            shapes.text(at + Vec2::new(0.0, -s.em(0.9)), s.em(0.7), &format!("{n} of {cap}"), rgba(INK, 1.0));
            hex_outline(shapes, c, a.scale, s.em(0.08), rgba(lit, 0.9));
        }
    }

    fn draw_packets(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        let g = &self.grid;
        let lit = overlay::pulse(self.time);
        let in_cell = &g.cells[self.cell].cached;
        for (j, p) in self.packets.iter().enumerate() {
            let c = to_screen(a, p.position);
            let r = self.radius(a, p);
            let dim = (self.on(Item::CellCached) && !in_cell.contains(p))
                || (self.entity() == Item::Packet && j != self.packet && !self.on(Item::PacketMass));
            let alpha = if dim { 0.25 } else { 0.95 };
            let disc = shapes.circle(c, r, rgba(p.colour, alpha));
            if self.entity() == Item::Packet && j == self.packet {
                disc.outline(s.em(0.08), rgba(lit, 1.0));
            }
            if self.on(Item::PacketMass) {
                shapes.text(c, r * 1.1, &p.mass.to_string(), rgba(BACKDROP, 1.0));
                let total = p.mass as f32 * g.physics.gravity;
                let to = to_screen(a, p.position + Pos::new(0.0, total * IMPULSE_SCALE));
                overlay::arrow(shapes, c + Vec2::new(0.0, r), to + Vec2::new(0.0, r), s.em(0.07), rgba(0xff8a2a, 1.0));
            }
        }
    }

    /// The selected packet's property exhibits.
    fn draw_packet_exhibit(&self, shapes: &mut Shapes, a: &Areas, s: Screen) {
        if self.entity() != Item::Packet {
            return;
        }
        let g = &self.grid;
        let p = &self.packets[self.packet];
        let c = to_screen(a, p.position);
        let lit = overlay::pulse(self.time);
        match self.selected {
            Item::PacketPosition => {
                let (n, w) = g.weights(p.position);
                let corners = n.map(|i| to_screen(a, g.cells[i].position));
                for k in 0..3 {
                    let q = corners[k];
                    // The triangle's edges.
                    overlay::line(shapes, q, corners[(k + 1) % 3], s.em(0.03), rgba(MUTED, 0.6));
                    overlay::line(shapes, c, q, s.em(0.04) + s.em(0.3) * w[k], rgba(lit, 0.85));
                    let at = q + (q - c).normalize_or_zero() * s.em(1.0);
                    overlay::badge(shapes, at, &format!("{:.2}", w[k]), s.em(0.7), Some(lit));
                }
                shapes.circle(c, self.radius(a, p), rgba(p.colour, 1.0)).outline(s.em(0.08), rgba(lit, 1.0));
            }
            Item::PacketVelocity => {
                let ring = MAX_SPEED * a.scale;
                shapes.circle(c, ring, rgba(NOTE_INK, 0.06)).outline(s.em(0.05), rgba(NOTE_INK, 0.7));
                shapes.text(c + Vec2::new(0.0, -ring - s.em(0.6)), s.em(0.65), "max speed", rgba(NOTE_INK, 1.0));
                overlay::arrow(shapes, c, to_screen(a, p.position + p.velocity), s.em(0.1), rgba(lit, 1.0));
            }
            Item::PacketIntention => {
                let ghost = to_screen(a, p.intention);
                overlay::line(shapes, c, ghost, s.em(0.04), rgba(MUTED, 0.7));
                shapes.circle(ghost, self.radius(a, p), rgba(p.colour, 0.25)).outline(s.em(0.06), rgba(p.colour, 0.9));
            }
            Item::PacketColour => {
                // The palette's cycle, top left of the view, the packet's colour ringed.
                let size = s.em(1.0);
                let mut x = a.view.min.x + size * 1.2;
                let y = a.view.min.y + size * 1.2;
                for (k, &colour) in PALETTE.iter().enumerate() {
                    let at = Vec2::new(x, y);
                    let swatch = shapes.circle(at, size * 0.5, rgba(colour, 1.0));
                    if colour == p.colour {
                        swatch.outline(s.em(0.1), rgba(lit, 1.0));
                        overlay::line(shapes, at + Vec2::new(0.0, size * 0.6), c, s.em(0.04), rgba(lit, 0.5));
                    }
                    let next = Vec2::new(x + size * 1.6, y);
                    if k + 1 < PALETTE.len() {
                        overlay::arrow(
                            shapes,
                            at + Vec2::new(size * 0.6, 0.0),
                            next - Vec2::new(size * 0.6, 0.0),
                            s.em(0.05),
                            rgba(MUTED, 0.8),
                        );
                    }
                    x = next.x;
                }
                // The last colour is taken over by the first: the cycle's return, beneath the row.
                let (first, last) = (a.view.min.x + size * 1.2, x - size * 1.6);
                let low = y + size * 0.95;
                let ink = rgba(MUTED, 0.8);
                overlay::line(shapes, Vec2::new(last, y + size * 0.6), Vec2::new(last, low), s.em(0.05), ink);
                overlay::line(shapes, Vec2::new(last, low), Vec2::new(first, low), s.em(0.05), ink);
                overlay::arrow(shapes, Vec2::new(first, low), Vec2::new(first, y + size * 0.6), s.em(0.05), ink);
            }
            Item::PacketPhase => {
                let at = c + Vec2::new(self.radius(a, p) * 1.3, -self.radius(a, p) * 1.3);
                overlay::badge(shapes, at, &p.phase.to_string(), s.em(0.75), Some(lit));
            }
            _ => {}
        }
    }

    /// The menu as a tree at text size `size`: each entity on the left, its properties flowing
    /// beside it. None if it overflows the bucket.
    fn menu_layout(&self, shapes: &Shapes, m: Rect, size: f32, strict: bool) -> Option<Vec<(Rect, Item)>> {
        let pad = size * 0.7;
        let gap = size * 0.4;
        let h = size * 1.6;
        let width = |item: Item| shapes.text_width(size, entry(item).short) + size * 1.1;
        let column = ENTITIES.iter().map(|e| width(*e)).fold(0.0, f32::max);
        let (left, right) = (m.min.x + pad, m.max().x - pad);
        let indent = left + column + gap * 2.0;
        let mut chips = Vec::new();
        let mut y = m.min.y + pad + h * 0.5;
        for &entity in &ENTITIES {
            chips.push((Rect::new(Vec2::new(left, y - h * 0.5), Vec2::new(width(entity), h)), entity));
            let mut x = indent;
            for item in children(entity) {
                let w = width(item);
                if x > indent && x + w > right {
                    x = indent;
                    y += h + gap * 0.6;
                }
                if strict && indent + w > right {
                    return None;
                }
                chips.push((Rect::new(Vec2::new(x, y - h * 0.5), Vec2::new(w, h)), item));
                x += w + gap;
            }
            if strict && y + h * 0.5 > m.max().y - pad * 0.4 {
                return None;
            }
            y += h + gap * 1.4;
        }
        Some(chips)
    }

    /// The strip's one text size: the largest that fits the menu's tree in its bucket.
    fn strip_size(&self, shapes: &Shapes, a: &Areas) -> f32 {
        let mut size = a.size;
        while size > a.size * 0.25 && self.menu_layout(shapes, a.menu, size, true).is_none() {
            size *= 0.94;
        }
        size
    }

    fn draw_menu(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let m = a.menu;
        shapes.rounded_rect(m.center(), m.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let entity = self.entity();
        let chips = self
            .menu_layout(shapes, m, size, true)
            .or_else(|| self.menu_layout(shapes, m, size, false))
            .unwrap_or_default();
        let mut hits = self.hits.borrow_mut();
        for (r, item) in chips {
            let is_entity = ENTITIES.contains(&item);
            let in_focus = entity_of(item) == entity;
            let fill = if is_entity && in_focus { SURFACE } else { PANEL };
            let chip = shapes.rounded_rect(r.center(), r.size, size * 0.4, rgba(fill, 1.0));
            match () {
                _ if item == self.selected => chip.outline(size * 0.12, rgba(overlay::pulse(self.time), 1.0)),
                _ if is_entity && in_focus => chip.outline(size * 0.08, rgba(NOTE_INK, 0.85)),
                _ => chip.outline(size * 0.05, rgba(MUTED, 0.5)),
            };
            let ink = if in_focus || item == self.selected { INK } else { MUTED };
            shapes.text(r.center(), size, entry(item).short, rgba(ink, 1.0));
            hits.push((r, item));
        }
    }

    /// The subject instance: what to call it, and where it is.
    fn subject(&self) -> (String, Pos) {
        match self.instance {
            Instance::Cell(i) => (format!("Cell {}", self.cell_name(i)), self.grid.cells[i].position),
            Instance::Packet(j) => {
                let p = &self.packets[j];
                let matter = if p.mass == SAND { "Sand" } else { "Air" };
                (format!("{matter} packet at {}", pt(p.position)), p.position)
            }
        }
    }

    /// The instance's data, row by row: the item each row shows, its label, its chips.
    fn rows(&self) -> Vec<(Item, &'static str, Vec<String>)> {
        let g = &self.grid;
        match self.entity() {
            Item::Packet => {
                let p = &self.packets[self.packet];
                let (n, w) = g.weights(p.position);
                let speed = p.velocity.length();
                let angle = p.velocity.y.atan2(p.velocity.x).to_degrees();
                vec![
                    (Item::PacketMass, "mass", vec![p.mass.to_string(), p.matter().into()]),
                    (
                        Item::PacketPosition,
                        "sub-cell position",
                        vec![pt(p.position), format!("in cell {}", self.cell_name(g.region(p.position)))],
                    ),
                    (
                        Item::PacketPosition,
                        "weights",
                        (0..3).map(|k| format!("{} {:.2}", self.cell_name(n[k]), w[k])).collect(),
                    ),
                    (
                        Item::PacketVelocity,
                        "velocity",
                        vec![
                            format!("magnitude {speed:.2}"),
                            format!("direction {angle:.0}°"),
                            format!("max {MAX_SPEED:.0}"),
                        ],
                    ),
                    (
                        Item::PacketIntention,
                        "intention",
                        std::iter::once(pt(p.intention))
                            .chain(g.nearest(p.intention).iter().map(|&i| self.cell_name(i)))
                            .collect(),
                    ),
                    (Item::PacketColour, "colour", vec![format!("#{:06x}", p.colour)]),
                    (Item::PacketPhase, "phase", vec![p.phase.to_string()]),
                ]
            }
            Item::Vacuum => {
                let empty = g.cells.iter().filter(|c| c.cached.is_empty()).count();
                vec![(Item::Vacuum, "nothing in", vec![format!("{empty} of {} cells", g.cells.len())])]
            }
            Item::Field => {
                let mut rows: Vec<(Item, &'static str, Vec<String>)> =
                    FIELDS.iter().map(|f| (Item::Field, f.name, vec![f.meaning.to_string()])).collect();
                rows.push((Item::Field, "source", vec![self.cell_name(self.source)]));
                rows
            }
            Item::Physics => {
                let ph = &g.physics;
                vec![
                    (
                        Item::PhysicsSpace,
                        "space",
                        vec![
                            format!("{} by {} cells", ph.columns, ph.rows),
                            format!("density {:.0} per unit", ph.density),
                        ],
                    ),
                    (
                        Item::PhysicsConstants,
                        "constants",
                        vec![format!("capacity {}", ph.capacity), format!("gravity {:.2}", ph.gravity)],
                    ),
                    (
                        Item::PhysicsBoundaries,
                        "boundaries",
                        vec![format!("outer, {} to {}", pt(ph.boundary.0), pt(ph.boundary.1))],
                    ),
                ]
            }
            _ => {
                let c = &g.cells[self.cell];
                let d = c.fields[DISTANCE];
                vec![
                    (Item::CellPosition, "position", vec![self.cell_name(self.cell), pt(c.position)]),
                    (
                        Item::CellPhase,
                        "phase",
                        vec![c.phase.to_string(), if g.ready(self.cell) { "ready" } else { "waiting" }.into()],
                    ),
                    (
                        Item::CellFields,
                        "fields",
                        vec![
                            format!("gravity {:.2}", c.fields[GRAVITY]),
                            if d.is_finite() { format!("distance {d:.0}") } else { "distance ·".into() },
                        ],
                    ),
                    (Item::CellCached, "cached packets", c.cached.iter().map(|p| self.packet_name(p)).collect()),
                    (
                        Item::CellFeedback,
                        "published feedback",
                        c.feedback
                            .iter()
                            .map(|f| format!("weight {:.2}: {:.3} down", f.weight, f.impulse.length()))
                            .collect(),
                    ),
                ]
            }
        }
    }

    fn draw_panel(&self, shapes: &mut Shapes, a: &Areas, s: Screen, size: f32) {
        let p = a.panel;
        shapes.rounded_rect(p.center(), p.size, s.em(0.5), rgba(PANEL, 0.94)).outline(s.em(0.05), rgba(MUTED, 0.4));
        let pad = size * 0.8;
        let mut f = Flow {
            left: p.min.x + pad,
            right: p.max().x - pad,
            top: p.min.y + pad * 0.4,
            bottom: p.max().y - pad * 0.4,
            y: p.min.y + pad + size * 0.5 - self.scroll,
            size,
        };
        let start = f.y;
        let sel = entry(self.selected);
        let (subject, at) = self.subject();
        let title = match self.entity() {
            Item::Vacuum | Item::Field | Item::Physics if sel.depth == 0 => sel.name.to_string(),
            Item::Physics => format!("Physics  >  {}", sel.name),
            _ if sel.depth == 0 => subject,
            _ => format!("{subject}  >  {}", sel.name),
        };
        f.text(shapes, &title, size, INK);
        f.y += size * 0.2;
        for line in wrap(shapes, sel.note, size * 0.85, f.right - f.left) {
            f.text(shapes, &line, size * 0.85, NOTE_INK);
        }
        f.y += size * 0.5;
        let mut rows = self.rows();
        if let Some(k) = rows.iter().position(|r| r.0 == self.selected) {
            let row = rows.remove(k);
            rows.insert(0, row);
        }
        for (item, label, items) in &rows {
            let lit = (*item == self.selected).then(|| overlay::pulse(self.time));
            f.tags(shapes, label, items, lit);
        }
        self.content.set(f.y - start + pad * 1.5);
        let content = self.content.get();
        if content > p.size.y {
            let track = p.size.y - pad;
            let bar = track * p.size.y / content;
            let y = p.min.y + pad * 0.5 + (track - bar) * self.scroll / (content - p.size.y);
            let x = p.max().x - pad * 0.35;
            overlay::line(shapes, Vec2::new(x, y), Vec2::new(x, y + bar), size * 0.2, rgba(MUTED, 0.6));
        }
        // One line from the panel to its instance (none for the entities with no one instance).
        if !matches!(self.entity(), Item::Vacuum | Item::Field)
            && !matches!(self.selected, Item::Physics | Item::PhysicsSpace | Item::PhysicsBoundaries)
        {
            let subject = to_screen(a, at);
            let edge = p.min.y - s.em(0.25);
            let color = rgba(overlay::pulse(self.time), 0.5);
            overlay::pointer(shapes, subject, Vec2::new(p.min.x, edge), Vec2::new(p.max().x, edge), s.em(0.05), color);
        }
    }
}

/// The panel's content, laid out top to bottom; anything outside `top..bottom` isn't drawn.
struct Flow {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// The middle of the next line.
    y: f32,
    size: f32,
}

impl Flow {
    fn shows(&self, y: f32, h: f32) -> bool {
        y - h * 0.5 >= self.top && y + h * 0.5 <= self.bottom
    }

    fn text(&mut self, shapes: &mut Shapes, text: &str, size: f32, ink: u32) {
        if self.shows(self.y, size) {
            let w = shapes.text_width(size, text);
            shapes.text(Vec2::new(self.left + w * 0.5, self.y), size, text, rgba(ink, 1.0));
        }
        self.y += size * 1.3;
    }

    /// A label and its chips, wrapping before `right`.
    fn tags(&mut self, shapes: &mut Shapes, label: &str, items: &[String], lit: Option<u32>) {
        let size = self.size;
        let h = size * 1.7;
        let label_w = shapes.text_width(size * 0.8, label);
        if self.shows(self.y, size) {
            shapes.text(Vec2::new(self.left + label_w * 0.5, self.y), size * 0.8, label, rgba(MUTED, 1.0));
        }
        let start = self.left + label_w + size * 0.5;
        let mut x = start;
        let empty = ["none".to_string()];
        let shown = if items.is_empty() { &empty[..] } else { items };
        for item in shown {
            let w = shapes.text_width(size, item) + size * 0.9;
            if x > start && x + w > self.right {
                x = start;
                self.y += h;
            }
            if self.shows(self.y, size * 1.45) {
                let ink = if items.is_empty() { MUTED } else { INK };
                overlay::chip(shapes, Vec2::new(x, self.y), item, size, ink, lit);
            }
            x += w + size * 0.3;
        }
        self.y += h;
    }
}
