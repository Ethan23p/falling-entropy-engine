//! Every cell, and how one updates.

use crate::cell::{Cell, Constraint, Feedback, Impulse, Ledger, Moved, Obstruction, STEPS, Source, Step};
use crate::{Field, Kind, Packet, Physics, Pos, Resolved};

/// How many places along a trajectory a cell checks for an obstruction.
const LOOKS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Universe {
    pub physics: Physics,
    pub cells: Vec<Cell>,
}

/// What a cell knows of density: its own field and its neighbours'.
pub struct Known<'a> {
    universe: &'a Universe,
    cells: Vec<usize>,
}

impl Known<'_> {
    /// The local density at `p`: the average of the density fields of the three cells nearest it.
    /// One the cell doesn't know counts as nothing.
    pub fn local_density(&self, p: Pos) -> f32 {
        self.parts(p).map(|(_, d)| d).sum::<f32>() / 3.0
    }

    /// The density each known cell nearest `p` gives it.
    pub fn parts(&self, p: Pos) -> impl Iterator<Item = (usize, f32)> + '_ {
        let locale = self.universe.physics.space.locale(p);
        let known = locale.into_iter().filter(|i| self.cells.contains(i));
        known.map(move |i| (i, self.universe.cells[i].density().density(p)))
    }
}

impl Universe {
    /// A universe at phase 0 holding `packets`, its fields and feedback already published.
    pub fn new(physics: Physics, packets: &[Packet]) -> Universe {
        let space = physics.space;
        let mut cells: Vec<Cell> = (0..space.len())
            .map(|i| {
                let position = space.spot(i);
                let mut fields = vec![
                    Field::local_density(position, []),
                    Field::gravity(position, &physics),
                    Field::position(position),
                ];
                fields.extend(Field::boundaries(i, &physics));
                Cell {
                    position,
                    phase: 0,
                    step: 0,
                    fields,
                    cached: Vec::new(),
                    feedback: Vec::new(),
                    moved: Vec::new(),
                    presses: Vec::new(),
                    owed: Pos::default(),
                    ledger: Ledger::default(),
                }
            })
            .collect();
        for p in packets {
            cells[space.region(p.position)].cached.push(*p);
        }
        let mut u = Universe { physics, cells };
        for i in 0..u.cells.len() {
            u.update_fields(i);
        }
        for i in 0..u.cells.len() {
            u.publish_feedback(i);
        }
        u
    }

    /// Check local phases: may cell `i` take its next step, or is a neighbour behind it?
    pub fn may_update(&self, i: usize) -> bool {
        let at = |i: usize| (self.cells[i].phase, self.cells[i].step);
        self.physics.space.neighbours(i).all(|n| at(n) >= at(i))
    }

    /// Cell `i` takes the next step of its update, or sleeps while a neighbour is behind it.
    /// Returns whether it took one.
    pub fn update(&mut self, i: usize) -> bool {
        if !self.may_update(i) {
            return false;
        }
        match STEPS[self.cells[i].step] {
            Step::Packets => self.update_packets(i),
            Step::Cache => self.cache_packets(i),
            Step::Feedback => self.publish_feedback(i),
            Step::Fields => self.update_fields(i),
        }
        let cell = &mut self.cells[i];
        cell.step += 1;
        if cell.step == STEPS.len() {
            cell.step = 0;
            cell.phase += 1;
        }
        true
    }

    /// Every cell takes one step.
    pub fn step(&mut self) {
        for i in 0..self.cells.len() {
            self.update(i);
        }
    }

    /// Every cell takes a whole phase.
    pub fn advance(&mut self) {
        for _ in STEPS {
            self.step();
        }
    }

    /// The feedback published for `packet` by the cells in its locale, nearest first.
    pub fn feedback_for(&self, packet: &Packet) -> Vec<(usize, &Feedback)> {
        let mine = |f: &&Feedback| f.packet == *packet;
        let locale = self.physics.space.locale(packet.position);
        locale.into_iter().filter_map(|i| self.cells[i].feedback.iter().find(mine).map(|f| (i, f))).collect()
    }

    /// Works out a packet's next state from its published feedback.
    pub fn resolve(&self, packet: &Packet) -> Resolved {
        let feedback: Vec<&Feedback> = self.feedback_for(packet).into_iter().map(|(_, f)| f).collect();
        packet.resolve(&feedback, &self.physics)
    }

    /// What cell `i` knows: itself and its neighbours.
    pub fn known(&self, i: usize) -> Known<'_> {
        let cells = std::iter::once(i).chain(self.physics.space.neighbours(i)).collect();
        Known { universe: self, cells }
    }

    fn update_packets(&mut self, i: usize) {
        let resolved: Vec<Resolved> = self.cells[i].cached.iter().map(|p| self.resolve(p)).collect();
        let cell = &mut self.cells[i];
        for r in &resolved {
            cell.ledger.add(&r.ledger);
        }
        cell.moved = resolved.into_iter().map(|r| Moved { packet: r.packet, press: r.press }).collect();
    }

    fn cache_packets(&mut self, i: usize) {
        let space = self.physics.space;
        let mut here: Vec<Moved> = Vec::new();
        for &n in &self.known(i).cells {
            here.extend(self.cells[n].moved.iter().filter(|m| space.region(m.packet.position) == i));
        }
        let cell = &mut self.cells[i];
        // A press outlives its packet: it was already pressed.
        cell.presses = here.iter().filter_map(|m| m.press).collect();
        for m in here.iter().skip(self.physics.capacity) {
            cell.ledger.destroyed += m.packet.momentum();
            cell.ledger.lost += 1;
        }
        here.truncate(self.physics.capacity);
        cell.cached = here.into_iter().map(|m| m.packet).collect();
    }

    fn publish_feedback(&mut self, i: usize) {
        // What was pressed into this cell's density field is owed to the packets it stands for.
        let known = self.known(i);
        let mut owed = self.cells[i].owed;
        for press in known.cells.iter().flat_map(|&n| &self.cells[n].presses).filter(|p| p.cell == i) {
            owed += press.momentum;
        }
        let mass: f32 = self.cells[i].cached.iter().map(|p| p.mass).sum();
        let (share, mut left) = if mass > 0.0 { (owed * (1.0 / mass), Pos::default()) } else { (Pos::default(), owed) };

        let mut feedback = Vec::new();
        for &n in &known.cells {
            for p in &self.cells[n].cached {
                if !self.physics.space.locale(p.position).contains(&i) {
                    continue;
                }
                let mut f = self.feedback(i, p);
                for push in f.impulses.iter().filter(|m| m.source == Source::Density) {
                    left -= push.momentum;
                }
                if n == i && share != Pos::default() {
                    f.impulses.push(Impulse { source: Source::Pressed, momentum: share * p.mass });
                }
                feedback.push(f);
            }
        }
        let cell = &mut self.cells[i];
        cell.feedback = feedback;
        cell.owed = left;
    }

    /// Cell `i`'s feedback for one packet: the first thing in its way, and the pushes of the cell's
    /// own fields.
    pub fn feedback(&self, i: usize, packet: &Packet) -> Feedback {
        Feedback { packet: *packet, constraint: self.constraint(i, packet), impulses: self.impulses(i, packet) }
    }

    /// The first obstruction along the packet's trajectory, as far as cell `i` knows.
    fn constraint(&self, i: usize, packet: &Packet) -> Option<Constraint> {
        let walls = self.cells[i].fields.iter().filter(|f| f.kind == Kind::Boundary);
        let wall = walls.filter_map(|f| boundary(f, packet)).reduce(|a, b| if b.along < a.along { b } else { a });
        match (wall, self.too_dense(i, packet)) {
            (Some(a), Some(b)) => Some(if b.along < a.along { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// Where the packet's trajectory would first climb past its physical limit. Going down the
    /// gradient is always allowed, however dense it is.
    fn too_dense(&self, i: usize, packet: &Packet) -> Option<Constraint> {
        let path = packet.trajectory();
        if path == Pos::default() {
            return None;
        }
        let limit = self.physics.limit(packet.mass);
        let known = self.known(i);
        let density = |t: f32| known.local_density(packet.position + path * t);
        let mut before = (0.0, density(0.0));
        for k in 1..=LOOKS {
            let here = (k as f32 / LOOKS as f32, density(k as f32 / LOOKS as f32));
            if here.1 > limit && here.1 > before.1 + limit * 1e-6 {
                let (mut clear, mut blocked) = (before.0, here.0);
                if before.1 <= limit {
                    for _ in 0..12 {
                        let mid = (clear + blocked) * 0.5;
                        if density(mid) > limit { blocked = mid } else { clear = mid }
                    }
                }
                let point = packet.position + path * clear;
                let (cell, toward) = self.steepest(&known, point, path.unit());
                let mass: f32 = self.cells[cell].cached.iter().map(|p| p.mass).sum();
                let mut momentum = Pos::default();
                for p in &self.cells[cell].cached {
                    momentum += p.momentum();
                }
                let velocity = momentum * (1.0 / mass.max(f32::MIN_POSITIVE));
                let obstruction = Obstruction::Density(cell);
                return Some(Constraint { obstruction, point, toward, along: clear, mass, velocity });
            }
            before = here;
        }
        None
    }

    /// Of the density fields around `point`, the one rising most along `way`, and the direction
    /// from the point toward its origin.
    fn steepest(&self, known: &Known, point: Pos, way: Pos) -> (usize, Pos) {
        let mut best = (0.0, self.physics.space.region(point), way);
        for (i, density) in known.parts(point) {
            let field = self.cells[i].density();
            let toward = (field.origin - point).unit();
            let rise = field.slope * way.dot(toward);
            if density > 0.0 && rise > best.0 {
                best = (rise, i, toward);
            }
        }
        (best.1, best.2)
    }

    /// The pushes of cell `i`'s own fields on the packet. Three cells speak to every packet, so each
    /// gives a third of what all three share.
    fn impulses(&self, i: usize, packet: &Packet) -> Vec<Impulse> {
        let mut out = Vec::new();
        for field in &self.cells[i].fields {
            match field.kind {
                Kind::Gravity if field.slope != 0.0 => {
                    let momentum = field.rises * (-field.slope * packet.mass / 3.0);
                    out.push(Impulse { source: Source::Gravity, momentum });
                }
                Kind::Density => {
                    // Redistribution: past its limit, a packet is eased down each field's gradient,
                    // toward a speed in proportion to how far past it is (its own size in a phase at
                    // most). One already leaving that fast needs no push.
                    let limit = self.physics.limit(packet.mass);
                    let local = self.known(i).local_density(packet.position);
                    let part = field.density(packet.position) / 3.0;
                    let away = (packet.position - field.origin).unit();
                    if local > limit && part > 0.0 && away != Pos::default() {
                        let ease = self.physics.ease((local - limit) / limit);
                        let short = (ease - packet.velocity.dot(away)).clamp(0.0, ease);
                        let momentum = away * (packet.mass * short * part / local);
                        out.push(Impulse { source: Source::Density, momentum });
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn update_fields(&mut self, i: usize) {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        let cell = &mut self.cells[i];
        let density = Field::local_density(cell.position, &cell.cached);
        for f in cell.fields.iter_mut().filter(|f| f.kind == Kind::Density) {
            *f = density;
        }
    }

    /// The local density at `p`, as an observer who can read every cell sees it.
    pub fn local_density(&self, p: Pos) -> f32 {
        self.physics.space.locale(p).into_iter().map(|i| self.cells[i].density().density(p)).sum::<f32>() / 3.0
    }

    pub fn packets(&self) -> impl Iterator<Item = &Packet> {
        self.cells.iter().flat_map(|c| &c.cached)
    }

    /// Every cell's books together.
    pub fn ledger(&self) -> Ledger {
        let mut all = Ledger::default();
        for c in &self.cells {
            all.add(&c.ledger);
        }
        all
    }

    /// All the momentum there is, at the end of a phase: what packets carry, what fields owe them,
    /// and what published feedback is about to hand over (gravity's grant counts once it's taken).
    pub fn momentum(&self) -> Pos {
        let mut sum = Pos::default();
        for c in &self.cells {
            sum += c.owed;
            for p in &c.cached {
                sum += p.momentum();
            }
            for i in c.feedback.iter().flat_map(|f| &f.impulses).filter(|i| i.source != Source::Gravity) {
                sum += i.momentum;
            }
        }
        sum
    }
}

/// Where the packet's trajectory meets a boundary field's hard edge, at the value 1.
fn boundary(field: &Field, packet: &Packet) -> Option<Constraint> {
    let (from, to) = (field.at(packet.position), field.at(packet.intention));
    if to <= 1.0 || to <= from {
        return None;
    }
    let along = ((1.0 - from) / (to - from)).clamp(0.0, 1.0);
    let point = packet.position + packet.trajectory() * along;
    Some(Constraint {
        obstruction: Obstruction::Boundary,
        point,
        toward: field.rises,
        along,
        mass: f32::INFINITY,
        velocity: Pos::default(),
    })
}
