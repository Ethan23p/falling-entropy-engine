//! Every cell, and which ones are neighbours. It gives each cell its neighbours and nothing else: the
//! rules are in `cell`. Where a cell sits is known here, never there.

use crate::cell::{Cell, Feedback, Neighbour, STEPS};
use crate::density::{Share, saturation, still};
use crate::{Constants, Field, Map, Packet, Physics, Pos, Solid};

/// The farthest from its center that a packet a cell caches can get to in a phase, and a little: a cell has the
/// solids that near.
const NEAR: f32 = 2.2;

#[derive(Clone, Debug, PartialEq)]
pub struct Universe {
    pub physics: Physics,
    pub cells: Vec<Cell>,
    /// Where there is no cell: a wall. The cells around it have a boundary there, as at the edge of the play field.
    walls: Vec<bool>,
    /// The solids, positioned on the play field. Each cell has those near it.
    solids: Vec<Solid>,
}

impl Universe {
    /// A universe at phase 0 holding `packets`, positioned on the play field.
    pub fn new(physics: Physics, packets: &[Packet]) -> Universe {
        let space = physics.space;
        let place = |p: &Packet| (space.region(p.position), p.shifted(space.spot(space.region(p.position)) * -1.0));
        Universe::holding(physics, packets.iter().map(place))
    }

    /// A universe at phase 0 holding `packets`, each positioned from the center of the cell it is
    /// in. Its fields and feedback are already published.
    pub fn holding(physics: Physics, packets: impl IntoIterator<Item = (usize, Packet)>) -> Universe {
        let cell = |i| Cell::new(physics.space.open_sides(i), &physics.constants);
        let (cells, walls) = ((0..physics.space.len()).map(cell).collect(), vec![false; physics.space.len()]);
        let mut u = Universe { physics, cells, walls, solids: Vec::new() };
        for (i, p) in packets {
            u.cells[i].cached.push(p);
        }
        u.cells = (0..u.cells.len()).map(|i| u.cells[i].settle_in(&u.neighbours(i))).collect();
        u.read_static((0..u.cells.len()).collect());
        u
    }

    pub fn is_wall(&self, i: usize) -> bool {
        self.walls[i]
    }

    /// Takes cells out of the play field (true) or puts them back (false), between two phases. A place without
    /// a cell is a wall. Nothing new holds there: each neighbour gets the boundary field that it has
    /// wherever a neighbour is missing. A cell that caches packets stays.
    pub fn set_walls(&mut self, places: impl IntoIterator<Item = (usize, bool)>) {
        let mut changed = Vec::new();
        for (i, wall) in places {
            if self.walls[i] != wall && self.cells[i].cached.is_empty() {
                self.walls[i] = wall;
                changed.push(i);
            }
        }
        if changed.is_empty() {
            return;
        }
        let space = self.physics.space;
        let mut around: Vec<usize> =
            changed.iter().flat_map(|&i| std::iter::once(i).chain(space.neighbours(i))).collect();
        around.sort_unstable();
        around.dedup();
        for &i in &around {
            let missing = |n: &Option<usize>| n.is_none_or(|n| self.walls[n]);
            let (open, sides): (Vec<_>, Vec<_>) = space.sides(i).partition(|(_, n)| missing(n));
            let ways = |all: Vec<(Pos, Option<usize>)>| all.into_iter().map(|(way, _)| way).collect::<Vec<_>>();
            self.cells[i] = self.cells[i].with_sides(ways(sides), &ways(open), space.lattice.ways());
        }
        // There is no slate where there is no cell.
        for &i in around.iter().filter(|&&i| self.walls[i]) {
            self.cells[i].slate.clear();
        }
        self.read_static(around);
    }

    /// Takes away every packet that these cells cache, between two phases.
    pub fn empty(&mut self, places: impl IntoIterator<Item = usize>) {
        let mut any = false;
        for i in places.into_iter().filter(|&i| !self.cells[i].cached.is_empty()).collect::<Vec<_>>() {
            self.cells[i] = self.cells[i].emptied();
            any = true;
        }
        if any {
            self.answer_again();
        }
    }

    /// Changes the constants every cell shares, between two phases.
    pub fn tune(&mut self, constants: Constants) {
        if constants == self.physics.constants {
            return;
        }
        self.physics.constants = constants;
        let gravity = Field::gravity(&constants);
        for f in self.cells.iter_mut().flat_map(|c| &mut c.fields).filter(|f| f.kind == gravity.kind) {
            *f = gravity;
        }
        self.answer_again();
    }

    /// Drops one more packet in, positioned on the play field, between two phases. It is there as if
    /// its cell had had it all along.
    pub fn pour(&mut self, packet: &Packet) {
        let i = self.physics.space.region(packet.position);
        let packet = packet.shifted(self.physics.space.spot(i) * -1.0);
        let phase = self.cells[i].phase;
        self.cells[i].take(&Packet { phase, ..packet });
        // Only the cells of its locale have anything new to say.
        let around: Vec<usize> = std::iter::once(i).chain(self.physics.space.neighbours(i)).collect();
        let constants = &self.physics.constants;
        let again = |&n: &usize| (n, self.cells[n].publish_feedback(&self.neighbours(n), constants));
        for (n, cell) in around.iter().map(again).collect::<Vec<_>>() {
            self.cells[n] = cell;
        }
    }

    /// Lays a straight surface across the play field through `point`, with `out` the way into it.
    pub fn lay(&mut self, point: Pos, out: Pos) {
        self.set_solids([self.solids.clone(), vec![Solid::past(point, out)]].concat());
    }

    /// Takes away the solid laid last.
    pub fn lift(&mut self) {
        let mut solids = self.solids.clone();
        solids.pop();
        self.set_solids(solids);
    }

    pub fn solids(&self) -> &[Solid] {
        &self.solids
    }

    /// Puts these solids on the play field in place of the ones it has, between two phases. Each cell gets the
    /// gradients of those near it, from where it sits.
    pub fn set_solids(&mut self, solids: Vec<Solid>) {
        if solids == self.solids {
            return;
        }
        for i in 0..self.cells.len() {
            let spot = self.physics.space.spot(i);
            let near = solids.iter().filter(|s| s.depth(spot) > -NEAR);
            self.cells[i].solids = near.map(|s| s.shifted(spot * -1.0)).collect();
        }
        self.solids = solids;
        self.read_static((0..self.cells.len()).collect());
    }

    /// Whether `p` is in one of the solids, or in slate.
    pub fn is_solid(&self, p: Pos) -> bool {
        self.solids.iter().any(|s| s.depth(p) > 0.0) || self.slate_at(p) >= 1.0
    }

    /// Lays static packets of slate here, between two phases.
    pub fn lay_slate(&mut self, at: &[Pos]) {
        let space = self.physics.space;
        let mut changed = Vec::new();
        for p in at {
            let i = space.region(*p);
            if space.holds(i, *p) && !self.walls[i] {
                self.cells[i].slate.push(*p - space.spot(i));
                changed.push(i);
            }
        }
        self.read_static(changed);
    }

    /// Takes away the slate in these cells, between two phases.
    pub fn clear_slate(&mut self, places: impl IntoIterator<Item = usize>) {
        let mut changed: Vec<usize> = places.into_iter().filter(|&i| !self.cells[i].slate.is_empty()).collect();
        changed.dedup();
        for &i in &changed {
            self.cells[i].slate.clear();
        }
        self.read_static(changed);
    }

    /// The cells around these read what is static around them again.
    fn read_static(&mut self, changed: Vec<usize>) {
        if changed.is_empty() {
            return;
        }
        let mut around: Vec<usize> =
            changed.iter().flat_map(|&i| std::iter::once(i).chain(self.physics.space.neighbours(i))).collect();
        around.sort_unstable();
        around.dedup();
        for i in around {
            self.cells[i] = self.cells[i].with_static(&self.neighbours(i));
        }
        self.answer_again();
    }

    /// Every static packet of slate, positioned on the play field.
    pub fn slate(&self) -> impl Iterator<Item = Pos> + '_ {
        let on = |(i, c): (usize, &'_ Cell)| {
            let spot = self.physics.space.spot(i);
            c.slate.iter().map(|p| *p + spot).collect::<Vec<_>>()
        };
        self.cells.iter().enumerate().flat_map(on)
    }

    /// Whether there is slate this near `p`, no farther than a cell.
    pub fn slate_within(&self, p: Pos, far: f32) -> bool {
        let i = self.physics.space.region(p);
        let from = p - self.physics.space.spot(i);
        self.cells[i].slate_near.iter().any(|q| q.distance(from) < far)
    }

    /// How dense slate makes `p`: solid from 1.
    pub fn slate_at(&self, p: Pos) -> f32 {
        let i = self.physics.space.region(p);
        let (from, blur) = (p - self.physics.space.spot(i), self.physics.constants.blur.max(1e-3));
        self.cells[i].slate_near.iter().map(|q| (1.0 - q.distance(from) / blur).max(0.0)).sum()
    }

    /// Every cell answers its packets again, by the fields it has now.
    fn answer_again(&mut self) {
        let constants = &self.physics.constants;
        self.cells =
            (0..self.cells.len()).map(|i| self.cells[i].publish_feedback(&self.neighbours(i), constants)).collect();
    }

    /// What cell `i` can read besides itself: each neighbour, and the way there.
    fn neighbours(&self, i: usize) -> Vec<Neighbour<'_>> {
        let there = |(way, n): (Pos, Option<usize>)| {
            let n = n.filter(|&n| !self.walls[n] && !self.walls[i])?;
            Some(Neighbour { way, cell: &self.cells[n] })
        };
        self.physics.space.sides(i).filter_map(there).collect()
    }

    /// Check local phases: may cell `i` take its next step, or is a neighbour behind it?
    pub fn may_update(&self, i: usize) -> bool {
        self.cells[i].may_update(&self.neighbours(i))
    }

    /// Cell `i` takes the next step of its update, or sleeps while a neighbour is behind it.
    /// Returns whether it took one.
    pub fn update(&mut self, i: usize) -> bool {
        let next = self.cells[i].update(&self.neighbours(i), &self.physics.constants);
        let took = next.is_some();
        if let Some(next) = next {
            self.cells[i] = next;
        }
        took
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

    // For looking at the universe from outside. No cell uses these.

    /// Every packet, positioned on the play field.
    pub fn packets(&self) -> impl Iterator<Item = Packet> + '_ {
        let on = |(i, c): (usize, &'_ Cell)| {
            let spot = self.physics.space.spot(i);
            c.cached.iter().map(|p| p.shifted(spot)).collect::<Vec<_>>()
        };
        self.cells.iter().enumerate().flat_map(on)
    }

    /// The local density at `p`: the average of the density fields of the three cells nearest it, each counting
    /// for nothing where it has fallen to 0.
    pub fn local_density(&self, p: Pos) -> f32 {
        let space = &self.physics.space;
        let at = |i: usize| self.cells[i].density().at(p - space.spot(i)).max(0.0);
        space.locale(p).into_iter().map(at).sum::<f32>() / 3.0
    }

    /// How saturated `p` is, by every field that meets there: no packet gets farther in where this is over 1. A packet
    /// meets a little less, since its own mass doesn't count.
    pub fn saturation(&self, p: Pos) -> f32 {
        let space = &self.physics.space;
        let i = space.region(p);
        let constants = &self.physics.constants;
        let cells = space.locale(p).into_iter();
        let mut all: Vec<Share> = cells
            .map(|c| Share::of_cell(space.spot(c) - p, self.cells[c].density().shifted(space.spot(c) - p), constants))
            .collect();
        all.extend(still(&self.cells[i].solids_near, &self.cells[i].slate_near, space.spot(i) - p, constants));
        saturation(&all, Pos::default())
    }

    /// The feedback cell `i` reads for its packet `n`, nearest cell first.
    pub fn feedback_for(&self, i: usize, n: usize) -> Vec<Feedback> {
        self.cells[i].feedback_for(&self.neighbours(i), &self.cells[i].cached[n])
    }

    /// Everything on the play field.
    pub fn map(&self) -> Map {
        Map::of(self)
    }
}
