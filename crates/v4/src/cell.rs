//! Cells, the environment: what one holds and publishes, and its update.

use crate::cone::Senses;
use crate::packet::Locale;
use crate::{Constants, Field, Impact, Kind, Mask, Packet, Pos, Solid};
use std::cmp::Ordering;
use std::sync::Arc;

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
    /// The solids near it, each edge one more boundary field.
    pub solids: Vec<Solid>,
    /// Those, and every place without a cell next to it or a neighbour, which is as solid.
    pub solids_near: Arc<[Solid]>,
    /// The slate in its region: packets that are static, and all alike, so each is only a point.
    pub slate: Vec<Pos>,
    /// That and its neighbours' slate, as it last read them. Slate holds still, so it reads them only when some is
    /// laid or taken away.
    pub slate_near: Arc<[Pos]>,
    /// The colour with the most mass in its density field, published along with it for whoever looks from
    /// outside. No rule reads it.
    pub colour: Option<u32>,
    /// The packets in its region.
    pub cached: Vec<Packet>,
    /// Published feedback, one entry per packet in the cell's field.
    pub feedback: Vec<Feedback>,
    /// The packets it just updated, wherever they are now. The cells whose regions they are in
    /// cache them.
    pub moved: Vec<Packet>,
}

/// Nearer than this, two packets are in the same spot.
const SAME_SPOT: f32 = 0.02;

/// Everything here is worked out from the cell itself, what its neighbours have published, and the
/// constants. That is all it is ever given.
impl Cell {
    /// An empty cell, with a boundary on each side where a neighbour is missing.
    pub fn new(open_sides: impl Iterator<Item = Pos>, constants: &Constants) -> Cell {
        let mut fields = vec![Field::local_density([]), Field::gravity(constants), Field::position()];
        fields.extend(open_sides.map(Field::boundary));
        let (sides, solids, solids_near, slate, slate_near, colour) = Default::default();
        let (cached, feedback, moved) = Default::default();
        Cell {
            phase: 0,
            step: 0,
            sides,
            fields,
            solids,
            solids_near,
            slate,
            slate_near,
            colour,
            cached,
            feedback,
            moved,
        }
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
        cell.with_density()
    }

    /// The cell with neighbours at `sides`, and a boundary wherever one is missing (`open`), out of all the ways
    /// where one could be.
    pub(crate) fn with_sides(&self, sides: Vec<Pos>, open: &[Pos], ways: &[Pos]) -> Cell {
        let edge = |f: &Field| ways.iter().any(|way| *f == Field::boundary(*way));
        let mut fields: Vec<Field> = self.fields.iter().filter(|f| !edge(f)).copied().collect();
        fields.extend(open.iter().map(|way| Field::boundary(*way)));
        let cell = Cell { sides, fields, ..self.clone() };
        let cached = self.cached.iter().map(|p| cell.around(p)).collect();
        Cell { cached, ..cell }
    }

    /// The cell with no packets in its region.
    pub(crate) fn emptied(&self) -> Cell {
        Cell { cached: Vec::new(), ..self.clone() }.with_density()
    }

    /// One more packet in its region, and in its density field.
    pub(crate) fn take(&mut self, p: &Packet) {
        self.cached.push(self.around(p));
        for f in self.fields.iter_mut().filter(|f| f.kind == Kind::Density) {
            *f = f.with(p.mass, p.position);
        }
        self.colour = most(&self.cached);
    }

    /// The cell with everything static around it read again: what it and its neighbours have of slate, and the
    /// places next to them where a cell is missing.
    pub(crate) fn with_static(&self, neighbours: &[Neighbour]) -> Cell {
        let slate = self.and(neighbours).flat_map(|n| n.cell.slate.iter().map(move |p| *p + n.way));
        let open = |c: &'_ Cell| -> Vec<Pos> {
            c.fields.iter().filter(|f| f.kind == Kind::Boundary).map(|f| f.rises).collect()
        };
        let mut missing: Vec<Pos> = Vec::new();
        for n in self.and(neighbours) {
            for p in open(n.cell).into_iter().map(|way| way + n.way) {
                if !missing.iter().any(|q| q.distance(p) < 0.1) {
                    missing.push(p);
                }
            }
        }
        // A region ends halfway to each place around it, one without a cell just as any other. Two of those reach
        // into each other a hair, so that no way leads in between them.
        let ways: Vec<Pos> = self.sides.iter().copied().chain(open(self)).collect();
        let region =
            |p: Pos| Solid { edges: ways.iter().map(|w| Solid::past(p + *w * 0.5005, *w * -1.0).edges[0]).collect() };
        let solids = self.solids.iter().cloned().chain(missing.into_iter().map(region));
        Cell { solids_near: solids.collect(), slate_near: slate.collect(), ..self.clone() }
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
                let mut left = p.left_with(n.way * -1.0);
                if left.energy == 0.0 {
                    left.push = Pos::default();
                }
                if left == Impact::default() {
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
        let around = self.and(neighbours).flat_map(|n| n.cell.cached.iter().map(move |p| (n, p)));
        let sensing = constants.easing > 0.0;
        let own = self.cached.iter().filter(|_| sensing);
        let beside: Vec<Option<Pos>> = own.map(|p| self.beside(neighbours, p, constants)).collect();
        let strays = if sensing { self.strays(neighbours, &beside, constants) } else { Vec::new() };
        let answer = |(n, p): (Neighbour, &Packet)| {
            let (passed, own) = (owed(&n, p), n.way == Pos::default());
            if !p.locale.cells().any(|way| way == n.way * -1.0) {
                let left = || Feedback { from: n.way, packet: *p, passed, ..Feedback::default() };
                return (passed != Impact::default()).then(left);
            }
            // A packet meets the others in its cell's field, not itself.
            let body = constants.transfer.then(|| if own { all.with(p, -1.0) } else { all });
            let mut mask = self.mask(&self.sees(&n, p), own, body);
            if own && sensing {
                let k = self.cached.iter().position(|q| std::ptr::eq(q, p)).expect("it is one of its own");
                mask.senses = self.senses(neighbours, k, &strays, beside[k], constants);
            }
            Some(Feedback { by: Pos::default(), from: n.way, packet: *p, mask: Some(mask), passed })
        };
        Cell { feedback: around.filter_map(answer).collect(), ..self.clone() }
    }

    /// How far from its center of mass one of its packets could be a phase from now. The closest and slowest make the
    /// best natives.
    fn roams(&self, packet: &Packet) -> f32 {
        packet.position.distance(self.density().origin) + packet.velocity().length()
    }

    /// Which packets are strays, in the order this cell has them cached, given those that share a spot with a better
    /// native. The rest are its natives.
    ///
    /// It aims for as much mass as its limit has room for, and picks its natives up to that, the best ones first. One
    /// is a stray when there is no room for all of it with the natives picked already. A packet by itself stays, however
    /// heavy it is. The cell never tries to get denser.
    fn strays(&self, neighbours: &[Neighbour], beside: &[Option<Pos>], constants: &Constants) -> Vec<bool> {
        let mut strays: Vec<bool> = beside.iter().map(Option::is_some).collect();
        let mine = Field::local_density(&self.cached);
        let around: f32 = neighbours.iter().map(|n| n.cell.density().shifted(n.way).at(mine.origin).max(0.0)).sum();
        let room = 3.0 * constants.full * constants.dense - around;
        if mine.value <= room {
            return strays;
        }
        let mut all: Vec<(usize, &Packet)> = self.cached.iter().enumerate().filter(|(k, _)| !strays[*k]).collect();
        all.sort_by(|(_, a), (_, b)| self.roams(a).total_cmp(&self.roams(b)).then(a.lot().total_cmp(&b.lot())));
        let mut kept = 0.0;
        for (k, p) in all {
            strays[k] = kept > 0.0 && kept + p.mass > room;
            kept += if strays[k] { 0.0 } else { p.mass };
        }
        strays
    }

    /// Where the packet is that this one shares a spot with, if that is the better native: two inside each other are
    /// never both natives. Whichever cells they are in, both work it out from the same published state, so exactly one
    /// of the two is a stray.
    fn beside(&self, neighbours: &[Neighbour], packet: &Packet, constants: &Constants) -> Option<Pos> {
        let mine = self.roams(packet);
        let near = |n: Neighbour| {
            let stays = move |q: &&Packet| {
                (q.position + n.way).distance(packet.position) < constants.apart && {
                    let by_lot = n.cell.roams(q).total_cmp(&mine).then_with(|| q.lot().total_cmp(&packet.lot()));
                    by_lot.then(q.twin.cmp(&packet.twin)) == Ordering::Less
                }
            };
            n.cell.cached.iter().find(stays).map(|q| q.position + n.way)
        };
        self.and(neighbours).find_map(near)
    }

    /// What nudges one of its natives: a little field around each of the others closer to it than their set distance,
    /// only in its own mask. The distance goes by mass: at `Constants::spacing` 1, it is how far apart packets are when
    /// they fill a cell to what it has room for, evenly. Strays don't count, they are on their way out.
    fn nudges(&self, k: usize, strays: &[bool], constants: &Constants) -> Vec<Field> {
        let (packet, room) = (&self.cached[k], 3.0 * constants.full * constants.dense);
        let half = |p: &Packet| 0.5 * constants.spacing * (p.mass / room).sqrt();
        let others = self.cached.iter().enumerate().filter(|(n, _)| *n != k && !strays[*n]);
        let nudge = |(_, q): (usize, &Packet)| {
            let far = half(q) + half(packet);
            let value = 3.0 * constants.dense * constants.nudge;
            let near = value > 0.0 && q.position.distance(packet.position) < far;
            near.then(|| Field { value, slope: value / far, origin: q.position, ..Field::local_density([]) })
        };
        others.filter_map(nudge).collect()
    }

    /// What one of its packets senses of the density around it: every density field this cell reads, just as they are,
    /// with the packet in them, and never flattened, however dense it is. Only where that matters: in a place that is too
    /// dense, for a stray, and for a native too close to another.
    fn senses(
        &self,
        neighbours: &[Neighbour],
        k: usize,
        strays: &[bool],
        beside: Option<Pos>,
        constants: &Constants,
    ) -> Option<Senses> {
        let (packet, stray) = (&self.cached[k], strays[k]);
        let nudges = if stray { Vec::new() } else { self.nudges(k, strays, constants) };
        // A native at rest is where it belongs. One on the move still reads which way it gets less dense.
        if !stray && nudges.is_empty() && packet.resting() {
            return None;
        }
        let field = |n: Neighbour| n.cell.density().shifted(n.way);
        let mut fields: Vec<Field> = self.and(neighbours).map(field).filter(|f| f.value > 0.0).collect();
        let here = fields.iter().map(|f| f.at(packet.position).max(0.0)).sum::<f32>() / 3.0;
        let inside = here >= constants.full * constants.dense;
        if !inside && !stray && nudges.is_empty() {
            return None;
        }
        // One more little field, only in this packet's mask: the spot that is taken.
        let taken = 3.0 * constants.dense;
        let spot = |p| Field { value: taken, slope: taken / constants.apart, origin: p, ..Field::local_density([]) };
        fields.extend(beside.map(spot));
        // Which of the strays goes first is between it and those around: the ones that have been strays for longest.
        let most = self.and(neighbours).flat_map(|n| &n.cell.cached).map(|q| q.score).max().unwrap_or(0);
        let priority = (1 + packet.score) as f32 / (1 + most) as f32;
        Some(Senses { stray, priority, fields: fields.into(), nudges: nudges.into() })
    }

    /// The mask this cell gives a packet, positioned from here. `own` if it is one of its own packets.
    fn mask(&self, packet: &Packet, own: bool, body: Option<Body>) -> Mask {
        let gravity = self.fields.iter().filter(|f| f.kind == Kind::Gravity && f.slope != 0.0);
        let impulse = |f: &Field| Impulse { kind: f.kind, momentum: f.rises * -(f.slope * packet.mass) };
        Mask {
            by: Pos::default(),
            solids: if own { self.solids_near.clone() } else { Arc::default() },
            slate: if own { self.slate_near.clone() } else { Arc::default() },
            density: *self.density(),
            senses: None,
            overlays: gravity.map(impulse).collect(),
            body,
        }
    }

    fn update_fields(&self, constants: &Constants) -> Cell {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        if constants.one_to_a_spot {
            one_to_a_spot(&self.cached);
        }
        self.with_density()
    }

    /// The cell with the density field of the packets it caches, and their colour.
    fn with_density(&self) -> Cell {
        let density = Field::local_density(&self.cached);
        let fields = self.fields.iter().map(|f| if f.kind == Kind::Density { density } else { *f }).collect();
        Cell { fields, colour: most(&self.cached), ..self.clone() }
    }

    /// This cell and its neighbours: everything it can read.
    fn and<'a>(&'a self, neighbours: &'a [Neighbour<'a>]) -> impl Iterator<Item = Neighbour<'a>> {
        std::iter::once(Neighbour { way: Pos::default(), cell: self }).chain(neighbours.iter().copied())
    }
}

/// Throws where a cell is about to add up two packets in the same spot, saying where each was the
/// phase before.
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

/// The colour with the most mass in it. On a tie, the greater number, so that the order doesn't matter.
fn most(cached: &[Packet]) -> Option<u32> {
    let mass = |colour: u32| cached.iter().filter(|p| p.colour == colour).map(|p| p.mass).sum::<f32>();
    let colours = cached.iter().map(|p| p.colour);
    colours.max_by(|a, b| mass(*a).total_cmp(&mass(*b)).then(a.cmp(b)))
}

/// Which of two cells is nearer `p`. On a tie the one higher up, then farther left, so that
/// everyone who compares them agrees.
fn nearer(p: Pos, a: &Pos, b: &Pos) -> Ordering {
    let by = |c: &Pos| (c.distance(p), c.y, c.x);
    let (a, b) = (by(a), by(b));
    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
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

/// What a cell tells one packet: its mask, positioned from the cell that says it. Packets have no
/// identity: the entry carries the published state it answers and the way to the cell that published it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feedback {
    /// The way to the cell that says it.
    pub by: Pos,
    pub from: Pos,
    pub packet: Packet,
    /// None from a cell that isn't in the packet's locale any more.
    pub mask: Option<Mask>,
    /// What was left with this cell's field by whatever bounced off it, for this packet's part in it.
    pub passed: Impact,
}

impl Feedback {
    /// The same answer, read from somewhere its cell is `by` away. What it answers stays as it was
    /// published.
    fn shifted(&self, by: Pos) -> Feedback {
        let mask = self.mask.as_ref().map(|m| m.shifted(by));
        Feedback { by: self.by + by, from: self.from + by, mask, ..*self }
    }

    /// The answer of a cell at `position`, with its packet, on the play field.
    pub(crate) fn placed(&self, position: Pos) -> Feedback {
        let all = self.shifted(position);
        Feedback { packet: self.packet.shifted(all.from), ..all }
    }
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

/// Momentum a field grants, and which way: laid over a mask, a linear gradient. Every cell signals the same gravity: the packet counts
/// one kind of impulse once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub kind: Kind,
    pub momentum: Pos,
}
