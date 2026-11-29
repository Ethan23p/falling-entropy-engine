//! The energy books, by cause, in half units (see `physics`). Every update reports what it moved and
//! why; the world sums them. Causes either change the total (energy entering or leaving the lattice's
//! books) or convert within it (motion into free-flowing energy). The total must equal what entered:
//! `World::unexplained` is the difference, and an invariant holds it at zero.

use std::ops::AddAssign;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ledger {
    /// Height turned into motion by falls, less motion turned into height by climbs. Within the
    /// total: gravity converts, it doesn't add.
    pub gravity: i64,
    /// Into or out of the total. Air that appeared in the wake of air moving into vacuum: its motion
    /// and its height.
    pub spawned: i64,
    /// What placing and erasing particles from outside added, net (the brush, scenes, tests).
    pub brush: i64,
    /// Energy the books owed cells that they didn't hold: created by the books (a bug when not 0).
    pub shortfall: i64,
    /// Within the total: motion into free-flowing energy. Drag on moves.
    pub drag: i64,
    /// The speed limit and rounding on moves: motion gravity offered that the particle didn't take.
    pub limit: i64,
    /// Deflections, net: inelastic hits, the speed limit, rounding (negative where rounding gave).
    pub impact: i64,
    /// Air a substantial particle displaced.
    pub displaced: i64,
    /// Motion a deflected particle gave up coming to rest.
    pub settled: i64,
    /// Motion impulses asked of a particle that nothing paid for: never existed, so it changes
    /// nothing, but it's motion the sim refused.
    pub trimmed: i64,
}

impl Ledger {
    /// What entered the total, net: the total should be exactly this.
    pub fn entered(&self) -> i64 {
        self.spawned + self.brush + self.shortfall
    }

    /// Motion turned to free-flowing energy, net.
    pub fn heated(&self) -> i64 {
        self.drag + self.limit + self.impact + self.displaced + self.settled
    }
}

impl AddAssign for Ledger {
    fn add_assign(&mut self, o: Ledger) {
        self.gravity += o.gravity;
        self.spawned += o.spawned;
        self.brush += o.brush;
        self.shortfall += o.shortfall;
        self.drag += o.drag;
        self.limit += o.limit;
        self.impact += o.impact;
        self.displaced += o.displaced;
        self.settled += o.settled;
        self.trimmed += o.trimmed;
    }
}
