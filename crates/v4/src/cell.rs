//! Cells, the environment: what one holds and publishes, and its update.

use crate::cone::too_near;
use crate::packet::Locale;
use crate::{Constants, Field, Impact, Kind, Mask, Packet, Pos};
use std::cmp::Ordering;

/// The steps of a cell's update, in order. Each publishes its own part of the cell, so a cell reads
/// the same thing whether or not a neighbour is a step ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Update the cached packets from their feedback, and publish them.
    Packets,
    /// Cache the packets in the region, whichever neighbour published them.
    Cache,
    /// Publish new feedback for each packet in the cell's field.
    Feedback,
    /// Update the cell's fields.
    Fields,
}

pub const STEPS: [Step; 4] = [Step::Packets, Step::Cache, Step::Feedback, Step::Fields];

/// A cell next to another, and the way there: a constant of the lattice, the same for every cell.
#[derive(Clone, Copy)]
pub struct Neighbour<'a> {
    pub way: Pos,
    pub cell: &'a Cell,
}

/// Positions in a cell are readings of its own position field. It has no idea where on the play field it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub phase: u32,
    /// The next step of its update.
    pub step: usize,
    /// The ways to its neighbours. Constant.
    pub sides: Vec<Pos>,
    pub fields: Vec<Field>,
    /// The packets in its region.
    pub cached: Vec<Packet>,
    /// Published feedback, one entry per packet in the cell's field.
    pub feedback: Vec<Feedback>,
    /// The packets it just updated, wherever they are now. The cells whose regions they are in
    /// cache them.
    pub moved: Vec<Packet>,
}

/// How many places along a trajectory a cell checks for an obstruction.
const LOOKS: usize = 12;

/// Nearer than this, two packets are in the same spot.
const SAME_SPOT: f32 = 0.02;

/// Everything here is worked out from the cell itself, what its neighbours have published, and the
/// constants. That is all it is ever given.
impl Cell {
    /// An empty cell, with a boundary on each side where a neighbour is missing.
    pub fn new(open_sides: impl Iterator<Item = Pos>, constants: &Constants) -> Cell {
        let mut fields = vec![Field::local_density([]), Field::gravity(constants), Field::position()];
        fields.extend(open_sides.map(Field::boundary));
        let (sides, cached, feedback, moved) = Default::default();
        Cell { phase: 0, step: 0, sides, fields, cached, feedback, moved }
    }

    pub fn density(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Density).expect("every cell has a density field")
    }

    /// The cell's position field: a packet's position is its reading where the packet is.
    pub fn position(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Position).expect("every cell has a position field")
    }

    /// A packet that `n` published, positioned by this cell's position field instead of `n`'s. The
    /// two read the same point apart by what this one reads at `n`.
    fn sees(&self, n: &Neighbour, packet: &Packet) -> Packet {
        packet.shifted(self.position().pair(n.way))
    }

    /// Check local phases: is every neighbour at least as far along?
    pub fn may_update(&self, neighbours: &[Neighbour]) -> bool {
        neighbours.iter().all(|n| (n.cell.phase, n.cell.step) >= (self.phase, self.step))
    }

    /// The cell after its next step, or nothing if it sleeps because a neighbour is behind it.
    pub fn update(&self, neighbours: &[Neighbour], constants: &Constants) -> Option<Cell> {
        if !self.may_update(neighbours) {
            return None;
        }
        let mut next = match STEPS[self.step] {
            Step::Packets => self.update_packets(neighbours, constants),
            Step::Cache => self.cache_packets(neighbours),
            Step::Feedback => self.publish_feedback(neighbours, constants),
            Step::Fields => self.update_fields(constants),
        };
        next.step += 1;
        if next.step == STEPS.len() {
            next.step = 0;
            next.phase += 1;
        }
        Some(next)
    }

    /// The first state of a cell that packets were just placed in.
    pub fn settle_in(&self, neighbours: &[Neighbour]) -> Cell {
        let sides = neighbours.iter().map(|n| n.way).collect();
        let cell = Cell { sides, ..self.clone() };
        let cached = self.cached.iter().map(|p| cell.around(p)).collect();
        let cell = Cell { cached, ..cell };
        let density = Field::local_density(&cell.cached);
        cell.with_density(density)
    }

    /// One more packet in its region, and in its density field.
    pub(crate) fn take(&mut self, p: &Packet) {
        self.cached.push(self.around(p));
        for f in self.fields.iter_mut().filter(|f| f.kind == Kind::Density) {
            *f = f.with(p.mass, p.position);
        }
    }

    /// Resolves each packet in the region from its feedback, and publishes its new state, wherever
    /// that puts it.
    fn update_packets(&self, neighbours: &[Neighbour], constants: &Constants) -> Cell {
        let resolve = |p: &Packet| p.resolve(&self.feedback_for(neighbours, p), constants);
        Cell { moved: self.cached.iter().map(resolve).collect(), ..self.clone() }
    }

    /// What the cells of a cached packet's locale published for it, read from here. The cell it just
    /// left has an answer for it too, if something bounced off the field it was part of there.
    pub fn feedback_for(&self, neighbours: &[Neighbour], packet: &Packet) -> Vec<Feedback> {
        let read = |n: Neighbour| {
            // To that cell, the packet is in the cell the opposite way.
            let answer = n.cell.feedback.iter().find(|f| f.from == n.way * -1.0 && f.packet == *packet)?;
            Some(answer.shifted(n.way))
        };
        let around = packet.locale.cells().filter_map(|way| self.and(neighbours).find(|n| n.way == way));
        let left = self.and(neighbours).filter(|n| packet.locale.cells().all(|way| way != n.way));
        around.chain(left).filter_map(read).collect()
    }

    /// Caches the packets positioned in this cell's region, out of what it and its neighbours
    /// published. Every cell works from the same published state, so the one a packet left stops
    /// caching it in the same phase that the one it entered starts.
    fn cache_packets(&self, neighbours: &[Neighbour]) -> Cell {
        let published = self.and(neighbours).flat_map(|n| n.cell.moved.iter().map(move |p| (n, p)));
        let mine = published.filter(|(n, p)| n.cell.region(p.position) == n.way * -1.0);
        let mut cached: Vec<Packet> = mine.map(|(n, p)| self.around(&self.sees(&n, p))).collect();
        for k in 0..cached.len() {
            let p = cached[k];
            let same = |q: &&Packet| (q.mass, q.position, q.momentum) == (p.mass, p.position, p.momentum);
            cached[k].twin = cached[..k].iter().filter(same).count() as u32;
        }
        Cell { cached, ..self.clone() }
    }

    /// Completes every exchange with its field. The packets it and its neighbours just published say
    /// what they bounced off; where that was this cell's field, what they left there goes to the
    /// packets that made it, by mass, so that they move as the one body the field stands for. A packet
    /// that bounced off a field it was part of bounced off the others in it.
    fn pass_on(&self, neighbours: &[Neighbour]) -> Vec<Impact> {
        let mut passed = vec![Impact::default(); self.moved.len()];
        let all: f32 = self.moved.iter().map(|p| p.mass).sum();
        for n in self.and(neighbours) {
            for (k, p) in n.cell.moved.iter().enumerate() {
                let left = p.left_with(n.way * -1.0);
                if left.energy == 0.0 {
                    continue;
                }
                let itself = |q: usize| n.way == Pos::default() && q == k;
                let others = if n.way == Pos::default() { all - p.mass } else { all };
                for (q, mine) in self.moved.iter().enumerate().filter(|(q, _)| !itself(*q)) {
                    passed[q] = passed[q] + left * (mine.mass / others);
                }
            }
        }
        passed
    }

    /// Which of the packets this cell just published is the one that the cell `way` caches as `packet`.
    fn published(&self, way: Pos, packet: &Packet) -> Option<usize> {
        let seen = self.position().pair(way * -1.0);
        let same = |p: &Packet| {
            let p = p.shifted(seen);
            Packet { locale: packet.locale, bounces: packet.bounces, twin: packet.twin, ..p } == *packet
        };
        let mut all = self.moved.iter().enumerate().filter(|(_, p)| same(p)).map(|(k, _)| k);
        let first = all.next();
        if packet.twin == 0 { first } else { all.nth(packet.twin as usize - 1).or(first) }
    }

    /// The way from this cell to the one whose region `p` is in: itself, or a neighbour. Everyone
    /// asks it of the cell that published `p`, so rounding can't make two of them disagree.
    fn region(&self, p: Pos) -> Pos {
        let near = self.sides.iter().copied().min_by(|a, b| nearer(p, a, b));
        near.filter(|way| nearer(p, way, &Pos::default()).is_lt()).unwrap_or_default()
    }

    /// The packet with its locale: this cell and the two neighbours around the packet with it.
    fn around(&self, p: &Packet) -> Packet {
        let mut near = self.sides.clone();
        near.sort_by(|a, b| nearer(p.position, a, b));
        let second = near.first().copied();
        // The third is adjacent to the second; in a column, where none is, it is the one beyond.
        let adjacent = |at: &&Pos| second.is_some_and(|s| at.distance(s) < 1.1);
        let rest = near.get(1..).unwrap_or_default();
        let third = rest.iter().find(adjacent).or(rest.first()).copied();
        Packet { locale: Locale([Some(Pos::default()), second, third]), bounces: Default::default(), ..*p }
    }

    /// Feedback for every packet that has this cell in its locale, and for those that were part of its
    /// field when something bounced off it.
    pub fn publish_feedback(&self, neighbours: &[Neighbour], constants: &Constants) -> Cell {
        let passed = if constants.transfer { self.pass_on(neighbours) } else { Vec::new() };
        let owed = |n: &Neighbour, p: &Packet| {
            let some = passed.iter().any(|by| *by != Impact::default());
            some.then(|| self.published(n.way, p)).flatten().map_or(Impact::default(), |k| passed[k])
        };
        let all = self.cached.iter().fold(Body::default(), |all, p| all.with(p, 1.0));
        let around = self.and(neighbours).flat_map(|n| n.cell.cached.iter().enumerate().map(move |(k, p)| (n, k, p)));
        let answer = |(n, k, p): (Neighbour, usize, &Packet)| {
            let (passed, own) = (owed(&n, p), n.way == Pos::default());
            if !p.locale.cells().any(|way| way == n.way * -1.0) {
                let left = || Feedback { from: n.way, packet: *p, passed, ..Feedback::default() };
                return (passed != Impact::default()).then(left);
            }
            let slide = if own { self.slide(neighbours, p, k, constants) } else { None };
            // A packet meets the others in its cell's field, not itself.
            let body = constants.transfer.then(|| if own { all.with(p, -1.0) } else { all });
            let others = self.others(own.then_some(k));
            let rest = self.feedback(neighbours, &self.sees(&n, p), &others, constants);
            let mask = (constants.cone > 0.0).then(|| self.mask(&self.sees(&n, p), others));
            Some(Feedback { from: n.way, packet: *p, slide, body, passed, mask, ..rest })
        };
        Cell { feedback: around.filter_map(answer).collect(), ..self.clone() }
    }

    /// Feedback for a packet, positioned from here.
    fn feedback(
        &self,
        neighbours: &[Neighbour],
        packet: &Packet,
        others: &[(Pos, Pos)],
        constants: &Constants,
    ) -> Feedback {
        // A side ends where the cell's region does: past that it is another cell's to answer.
        let mine = |c: &Constraint| self.holds(c.point);
        let mut constraints: Vec<Constraint> =
            self.fields.iter().filter_map(|f| boundary(f, packet)).filter(mine).collect();
        constraints.extend(self.too_dense(neighbours, packet, packet, constants));
        let others = others.iter().map(|(is, will)| (Pos::default(), *is, *will));
        constraints.extend(too_near(others, packet, constants.room));
        let gravity = self.fields.iter().filter(|f| f.kind == Kind::Gravity && f.slope != 0.0);
        let impulses =
            gravity.map(|f| Impulse { kind: f.kind, momentum: f.rises * -(f.slope * packet.mass) }).collect();
        Feedback { constraints, impulses, ..Feedback::default() }
    }

    /// Where each packet cached here is, and where it means to be, but for number `own`.
    fn others(&self, own: Option<usize>) -> Vec<(Pos, Pos)> {
        let others = self.cached.iter().enumerate().filter(|(k, _)| own != Some(*k));
        others.map(|(_, p)| (p.position, p.intention)).collect()
    }

    /// What this cell cuts out of a packet's cone, the packet positioned from here.
    fn mask(&self, packet: &Packet, others: Vec<(Pos, Pos)>) -> Mask {
        Mask {
            by: Pos::default(),
            sides: self.sides.clone(),
            edges: self.fields.iter().filter(|f| f.kind == Kind::Boundary).copied().collect(),
            density: met_by(packet, Pos::default(), *self.density()),
            others,
        }
    }

    /// How packet `number` of this cell goes on from where it is stopped. An obstruction refuses
    /// only the part of the movement heading into it: the rest is along it, until something else is
    /// in the way.
    fn slide(&self, neighbours: &[Neighbour], packet: &Packet, number: usize, constants: &Constants) -> Option<Slide> {
        // The other packets of the locale.
        let around = |way: Pos| {
            let own = (way == Pos::default()).then_some(number);
            let others = self.read(neighbours, way).map_or(Vec::new(), |c| c.others(own));
            others.into_iter().map(move |(is, will)| (way, is + way, will + way))
        };
        let others: Vec<(Pos, Pos, Pos)> = packet.locale.cells().flat_map(around).collect();
        // Only what the movement heads into can stop it, not what it is moving along.
        let met = |leg: &Packet, least: f32| {
            let way = (leg.intention - leg.position).unit();
            let read = |n: &Neighbour| {
                let seen = leg.shifted(n.way * -1.0);
                let sides = n.cell.fields.iter().filter_map(move |f| boundary(f, &seen));
                let theirs = sides.filter(|c| n.cell.holds(c.point)).map(|c| c.shifted(n.way));
                theirs.collect::<Vec<_>>()
            };
            let sides = self.and(neighbours).flat_map(|n| read(&n));
            let all = sides.chain(self.too_dense(neighbours, packet, leg, constants));
            let all = all.chain(too_near(others.iter().copied(), leg, constants.room));
            first_met(all.filter(|c| c.toward.dot(way) > least))
        };
        let stopped = met(packet, 0.0);
        let from = stopped.first()?.point;
        let rest = packet.intention - from;
        // Along one of them, where that doesn't head into another: between two there may be no way on.
        let beside = |c: &Constraint| rest - c.toward * rest.dot(c.toward).max(0.0);
        let clear = |way: &Pos| stopped.iter().all(|c| way.dot(c.toward) <= 1e-3 * way.length());
        let ways = stopped.iter().map(beside).filter(|way| way.length() > 1e-6 && clear(way));
        let along = ways.max_by(|a, b| a.length().total_cmp(&b.length()))?;
        let leg = Packet { position: from, intention: from + along, ..*packet };
        let next = met(&leg, 1e-3);
        Some(Slide { to: next.first().map_or(leg.intention, |c| c.point), stopped: next })
    }

    /// Where the packet's trajectory `leg` would enter, or go deeper into, somewhere too dense, by the
    /// fields of its locale that this cell can read. Each field that is part of it there refuses the
    /// way toward its own origin; the way out is always open. A packet meets the others' density: its
    /// own mass is left out.
    fn too_dense(
        &self,
        neighbours: &[Neighbour],
        packet: &Packet,
        leg: &Packet,
        constants: &Constants,
    ) -> Vec<Constraint> {
        let read = |way: Pos| self.read(neighbours, way).map(|c| (way, met_by(packet, way, c.density().shifted(way))));
        let known: Vec<(Pos, Field)> = packet.locale.cells().filter_map(read).collect();
        first_too_dense(&known, leg, constants.dense)
    }

    fn update_fields(&self, constants: &Constants) -> Cell {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        if constants.one_to_a_spot {
            one_to_a_spot(&self.cached);
        }
        let density = Field::local_density(&self.cached);
        self.with_density(density)
    }

    fn with_density(&self, density: Field) -> Cell {
        let fields = self.fields.iter().map(|f| if f.kind == Kind::Density { density } else { *f }).collect();
        Cell { fields, ..self.clone() }
    }

    /// Whether `p` is in the region, its edge included: no farther than halfway to any neighbour,
    /// nor past a boundary.
    fn holds(&self, p: Pos) -> bool {
        inside(p, Pos::default(), &self.sides, self.fields.iter().filter(|f| f.kind == Kind::Boundary))
    }

    /// This cell and its neighbours: everything it can read.
    fn and<'a>(&'a self, neighbours: &'a [Neighbour<'a>]) -> impl Iterator<Item = Neighbour<'a>> {
        std::iter::once(Neighbour { way: Pos::default(), cell: self }).chain(neighbours.iter().copied())
    }

    /// The cell that way, if this one can read it.
    fn read<'a>(&'a self, neighbours: &'a [Neighbour<'a>], way: Pos) -> Option<&'a Cell> {
        self.and(neighbours).find(|n| n.way == way).map(|n| n.cell)
    }
}

/// Throws where a cell is about to add up two packets in the same spot, saying where each was the
/// phase before: the model never means to lead there.
fn one_to_a_spot(cached: &[Packet]) {
    for (k, a) in cached.iter().enumerate() {
        if let Some(b) = cached[k + 1..].iter().find(|b| b.position.distance(a.position) < SAME_SPOT) {
            let from = |p: &Packet| {
                let was = p.position - p.outcome.covered;
                format!("mass {} came from ({:.3}, {:.3})", p.mass, was.x, was.y)
            };
            panic!("two packets in one spot, phase {}: {}, {}, to {:?}", a.phase, from(a), from(b), a.position);
        }
    }
}

/// Which of two cells is nearer `p`. On a tie the one higher up, then farther left, so that
/// everyone who compares them agrees.
fn nearer(p: Pos, a: &Pos, b: &Pos) -> Ordering {
    let by = |c: &Pos| (c.distance(p), c.y, c.x);
    let (a, b) = (by(a), by(b));
    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
}

/// Where `leg` would first enter, or go deeper into, somewhere too dense, by these fields. Each that is
/// part of it there refuses the way toward its own origin.
pub(crate) fn first_too_dense(known: &[(Pos, Field)], leg: &Packet, limit: f32) -> Vec<Constraint> {
    let path = leg.intention - leg.position;
    let density = |t: f32| {
        let at = leg.position + path * t;
        known.iter().map(|(_, field)| field.at(at).max(0.0)).sum::<f32>() / 3.0
    };
    let looks = (0..=LOOKS).map(|k| k as f32 / LOOKS as f32);
    for (before, here) in looks.clone().zip(looks.skip(1)) {
        if density(here) <= limit {
            continue;
        }
        // Where it starts being too dense, or right away if it already is.
        let (mut clear, mut blocked) = (before, here);
        for _ in 0..if density(before) <= limit { 12 } else { 0 } {
            let mid = (clear + blocked) * 0.5;
            if density(mid) > limit { blocked = mid } else { clear = mid }
        }
        let point = leg.position + path * clear;
        let refuses = |&(cell, field): &(Pos, Field)| {
            // Right on a field's origin no way leads toward it: what is left there is rounding.
            let there = field.origin - point;
            let toward = if there.length() > 1e-4 { there.unit() } else { Pos::default() };
            let ahead = field.at(point + path * (blocked - clear)) > 0.0 && toward.dot(path) > 0.0;
            ahead.then_some(Constraint { obstruction: Obstruction::Density(cell), point, toward, along: clear })
        };
        let all: Vec<Constraint> = known.iter().filter_map(refuses).collect();
        if !all.is_empty() {
            return all;
        }
    }
    Vec::new()
}

/// Whether `p` is in the region of the cell at `cell`, its edge included.
pub(crate) fn inside<'a>(p: Pos, cell: Pos, sides: &[Pos], mut edges: impl Iterator<Item = &'a Field>) -> bool {
    let slack = 1e-3;
    sides.iter().all(|way| (p - cell).dot(*way) <= 0.5 + slack) && edges.all(|f| f.at(p) <= 1.0 + slack)
}

/// The density field of the cell that `way` as `packet` meets it: with its own mass left out, if it is
/// part of it. The fields a cell reads are a phase old, so its mass is in them where it was then.
fn met_by(packet: &Packet, way: Pos, field: Field) -> Field {
    let was = packet.position - packet.outcome.covered;
    let home = packet.locale.cells().min_by(|a, b| nearer(was, a, b));
    if home == Some(way) { field.without(packet.mass, was) } else { field }
}

/// Where the packet's trajectory meets a boundary field's edge, at the value 1.
pub(crate) fn boundary(field: &Field, packet: &Packet) -> Option<Constraint> {
    let (from, to) = (field.at(packet.position), field.at(packet.intention));
    if field.kind != Kind::Boundary || to <= 1.0 || to <= from {
        return None;
    }
    let along = ((1.0 - from) / (to - from)).clamp(0.0, 1.0);
    let point = packet.position + (packet.intention - packet.position) * along;
    Some(Constraint { obstruction: Obstruction::Boundary, point, toward: field.rises, along })
}

/// The hard constraints that hold: every one at the first point on the trajectory where any does.
/// Several cells may report the same one.
pub(crate) fn first_met(all: impl Iterator<Item = Constraint>) -> Vec<Constraint> {
    let all: Vec<Constraint> = all.collect();
    let first = all.iter().map(|c| c.along).fold(f32::INFINITY, f32::min);
    let mut out: Vec<Constraint> = Vec::new();
    for c in all.iter().filter(|c| c.along <= first + 1e-4) {
        if !out.iter().any(|o| o.obstruction == c.obstruction && o.toward.dot(c.toward) > 0.99) {
            out.push(*c);
        }
    }
    out
}

/// What a cell tells one packet: every obstruction it finds on the packet's trajectory, and every
/// impulse, positioned from the cell that says it. Packets have no identity: the entry carries the
/// published state it answers and the way to the cell that published it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feedback {
    /// The way to the cell that says it.
    pub by: Pos,
    pub from: Pos,
    pub packet: Packet,
    pub constraints: Vec<Constraint>,
    /// From the cell caching it: how it goes on along what stops it.
    pub slide: Option<Slide>,
    pub impulses: Vec<Impulse>,
    /// What it cuts out of the packet's cone, if packets have one.
    pub mask: Option<Mask>,
    /// What this cell's density field stands for, to this packet. None if it stands as firm as a
    /// boundary.
    pub body: Option<Body>,
    /// What was left with this cell's field by whatever bounced off it, for this packet's part in it.
    pub passed: Impact,
}

impl Feedback {
    /// The same answer, read from somewhere its cell is `by` away. What it answers stays as it was
    /// published.
    fn shifted(&self, by: Pos) -> Feedback {
        let constraints = self.constraints.iter().map(|c| c.shifted(by)).collect();
        let slide = self
            .slide
            .as_ref()
            .map(|s| Slide { to: s.to + by, stopped: s.stopped.iter().map(|c| c.shifted(by)).collect() });
        let mask = self.mask.as_ref().map(|m| m.shifted(by));
        Feedback { by: self.by + by, from: self.from + by, constraints, slide, mask, ..self.clone() }
    }

    /// The answer of a cell at `position`, with its packet, on the play field.
    pub(crate) fn placed(&self, position: Pos) -> Feedback {
        let all = self.shifted(position);
        Feedback { packet: self.packet.shifted(all.from), ..all }
    }
}

/// The rest of a packet's movement, along whatever stopped it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    pub to: Pos,
    /// What stops it there, if anything does.
    pub stopped: Vec<Constraint>,
}

/// A hard constraint: the point where a field starts to constrain, and the direction from there
/// toward the field's origin, which is the way in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub obstruction: Obstruction,
    pub point: Pos,
    pub toward: Pos,
    /// How far along the trajectory the point is, 0 to 1.
    pub along: f32,
}

/// What a density field stands for: the packets making it, taken as one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub mass: f32,
    /// Their momentum, together.
    pub momentum: Pos,
}

impl Body {
    /// With this packet in it, or without it.
    fn with(self, p: &Packet, sign: f32) -> Body {
        let mass = self.mass + p.mass * sign;
        if mass > 1e-3 { Body { mass, momentum: self.momentum + p.momentum * sign } } else { Body::default() }
    }
}

impl Constraint {
    pub(crate) fn shifted(self, by: Pos) -> Constraint {
        let obstruction = match self.obstruction {
            Obstruction::Density(way) => Obstruction::Density(way + by),
            edge => edge,
        };
        Constraint { obstruction, point: self.point + by, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Obstruction {
    /// The play field's boundary.
    Boundary,
    /// The density field of the cell this way.
    Density(Pos),
}

/// Momentum a field grants, and which way. Every cell signals the same gravity: the packet counts
/// one kind of impulse once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub kind: Kind,
    pub momentum: Pos,
}
