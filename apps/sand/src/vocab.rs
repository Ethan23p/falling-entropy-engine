//! The explainer's vocabulary: each thing the doc names, as a type that can hold only what the
//! doc allows, and that says itself one way everywhere it appears. The zoo's exhibits are built
//! from these, not from the simulation, so what they show is the doc's model.

use std::fmt;

use sim::Dir;

/// A cell's address on the lattice, like a spreadsheet's: a row's letter, then a column's number.
/// A1 is the top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    pub col: u8,
    pub row: u8,
}

impl Address {
    pub const fn new(col: u8, row: u8) -> Address {
        Address { col, row }
    }

    /// Where the lattice draws it: column and row.
    pub fn at(self) -> (i32, i32) {
        (self.col as i32, self.row as i32)
    }

    /// The row's letter.
    pub fn letter(row: u8) -> char {
        (b'A' + row) as char
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}", Address::letter(self.row), self.col + 1)
    }
}

/// A particle's mass (0+).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mass(pub u8);

impl fmt::Display for Mass {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A material: the one place each is defined. For now a material is its name and its mass, from
/// the doc's list of constants; mass is all that tells particles apart. The list is the doc's,
/// whole, though the exhibits don't yet use every one.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Vacuum,
    Air,
    Water,
    Sand,
    Slate,
    Bedrock,
}

impl Material {
    pub fn name(self) -> &'static str {
        match self {
            Material::Vacuum => "Vacuum",
            Material::Air => "Air",
            Material::Water => "Water",
            Material::Sand => "Sand",
            Material::Slate => "Slate",
            Material::Bedrock => "Bedrock",
        }
    }

    pub fn mass(self) -> Mass {
        Mass(match self {
            Material::Vacuum => 0,
            Material::Air => 1,
            Material::Water => 2,
            Material::Sand => 3,
            Material::Slate => 4,
            Material::Bedrock => 5,
        })
    }

    /// The simulation's material the lattice is painted with.
    pub fn sim(self) -> sim::Material {
        match self {
            Material::Vacuum => sim::Material::Vacuum,
            Material::Air => sim::Material::Air,
            Material::Water => sim::Material::Water,
            Material::Sand => sim::Material::Sand,
            Material::Slate => sim::Material::Slate,
            Material::Bedrock => sim::Material::Bedrock,
        }
    }

    /// The color it is drawn in.
    pub fn color(self) -> u32 {
        crate::marks::material_color(self.sim())
    }
}

/// How fast a particle goes: 0 to the max speed, 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Momentum(u8);

impl Momentum {
    pub const MAX: u8 = 100;

    pub const fn new(p: u8) -> Momentum {
        Momentum(if p > Self::MAX { Self::MAX } else { p })
    }
}

impl fmt::Display for Momentum {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// One of a cell's six neighbors, by its direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbor {
    Up,
    UpRight,
    DownRight,
    Down,
    DownLeft,
    UpLeft,
}

impl Neighbor {
    /// Clockwise from up.
    pub const ALL: [Neighbor; 6] =
        [Neighbor::Up, Neighbor::UpRight, Neighbor::DownRight, Neighbor::Down, Neighbor::DownLeft, Neighbor::UpLeft];

    pub fn name(self) -> &'static str {
        match self {
            Neighbor::Up => "up",
            Neighbor::UpRight => "up-right",
            Neighbor::DownRight => "down-right",
            Neighbor::Down => "down",
            Neighbor::DownLeft => "down-left",
            Neighbor::UpLeft => "up-left",
        }
    }

    pub fn dir(self) -> Dir {
        Dir::ALL[Neighbor::ALL.iter().position(|&n| n == self).unwrap()]
    }
}

/// A direction: turns clockwise from up. It never points precisely at one neighbor, so it always
/// lies between two, which complete the tripling with its origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction(f32);

/// A share out of 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share(pub u8);

impl fmt::Display for Share {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Direction {
    /// Off any neighbor's exact direction by at least a little.
    pub fn new(turn: f32) -> Direction {
        let t = turn.rem_euclid(1.0);
        let off = (t * 6.0).fract();
        Direction(if off < 1e-3 { t + 1e-3 } else { t })
    }

    pub fn turn(self) -> f32 {
        self.0
    }

    /// The two neighbors it lies between: the counterclockwise one, then the clockwise one.
    pub fn between(self) -> (Neighbor, Neighbor) {
        let k = (self.0 * 6.0) as usize % 6;
        (Neighbor::ALL[k], Neighbor::ALL[(k + 1) % 6])
    }

    /// Each of the two neighbors' share of it, out of 100: the closer it points to one, the more
    /// that one holds.
    pub fn shares(self) -> (Share, Share) {
        let f = (self.0 * 6.0).fract();
        let ccw = (100.0 * (1.0 - f)).round().clamp(1.0, 99.0) as u8;
        (Share(ccw), Share(100 - ccw))
    }
}

/// Where a particle sits within its cell. At the early stages, cells simply hold one particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubCell {
    Centered,
}

impl fmt::Display for SubCell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SubCell::Centered => write!(f, "centered"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Velocity {
    pub momentum: Momentum,
    pub direction: Direction,
}

/// An individual physics body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub material: Material,
    pub position: SubCell,
    pub velocity: Velocity,
}

impl Particle {
    /// A particle at rest, centered.
    pub const fn of(material: Material) -> Particle {
        Particle {
            material,
            position: SubCell::Centered,
            velocity: Velocity { momentum: Momentum::new(0), direction: Direction(0.5 / 6.0) },
        }
    }

    pub fn moving(material: Material, momentum: u8, turn: f32) -> Particle {
        Particle {
            material,
            position: SubCell::Centered,
            velocity: Velocity { momentum: Momentum::new(momentum), direction: Direction::new(turn) },
        }
    }

    pub fn mass(self) -> Mass {
        self.material.mass()
    }
}

/// A particle, by what tells it apart: its mass, then its material.
impl fmt::Display for Particle {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "mass {}, {}", self.mass(), self.material.name())
    }
}

/// The count of phases a cell has completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phase(pub u32);

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A cell's seed: its randomness, this cell, this phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seed(pub u16);

impl fmt::Display for Seed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04x}", self.0)
    }
}

/// A position on the lattice, and all the in-place state it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub address: Address,
    pub phase: Phase,
    /// Its live particle: at the early stages, cells hold one, or none.
    pub particle: Option<Particle>,
    pub seed: Seed,
}

/// What a proposal's target commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commitment {
    /// Its capacity for one particle.
    Capacity(Address),
}

/// When a proposal's verdict is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// In the origin's evaluate stage.
    InEvaluate(Address),
}

/// The IF of a proposal: a test of a cell's live state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    /// The cell's particle's mass is below this.
    MassBelow(Address, Mass),
}

impl Condition {
    /// Whether it holds, given what a cell holds.
    pub fn met(self, holds: impl Fn(Address) -> Option<Particle>) -> bool {
        match self {
            Condition::MassBelow(a, m) => holds(a).is_none_or(|p| p.mass() < m),
        }
    }

    pub fn cell(self) -> Address {
        match self {
            Condition::MassBelow(a, _) => a,
        }
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Condition::MassBelow(a, m) => write!(f, "{a}'s mass < {m}"),
        }
    }
}

/// The THEN of a proposal: a change to live state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The particle in the first cell moves to the second.
    Transfers(Address, Address),
    /// The particle in the first cell becomes energy in the second.
    BecomesEnergy(Address, Address),
    /// The particle in the cell turns away from the target.
    TurnsAway(Address),
    /// Some of the first cell's energy goes to the second.
    EnergyTo(Address, Address),
}

impl fmt::Display for Effect {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Effect::Transfers(a, b) => write!(f, "{a}'s particle transfers to {b}"),
            Effect::BecomesEnergy(a, b) => write!(f, "{a}'s particle becomes energy in {b}"),
            Effect::TurnsAway(a) => write!(f, "{a}'s particle turns away"),
            Effect::EnergyTo(a, b) => write!(f, "some of {a}'s energy goes to {b}"),
        }
    }
}

/// Which way a proposal goes, and what follows from each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    Deflection,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Outcome::Accepted => write!(f, "accepted"),
            Outcome::Deflection => write!(f, "deflection"),
        }
    }
}

/// A negotiation between cells: directed, from an origin to its target(s), authored by a target.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub origin: Address,
    pub cw: Option<Address>,
    pub ccw: Option<Address>,
    pub author: Address,
    pub committed: Commitment,
    pub verdict: Verdict,
    pub conditions: Vec<Condition>,
    pub effects: Vec<(Outcome, Vec<Effect>)>,
}

/// An address, or nil.
pub fn or_nil(a: Option<Address>) -> String {
    a.map_or("nil".into(), |a| a.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocab_addresses_read_like_a_spreadsheet() {
        assert_eq!(Address::new(0, 0).to_string(), "A1");
        assert_eq!(Address::new(1, 0).to_string(), "A2");
        assert_eq!(Address::new(0, 2).to_string(), "C1");
    }

    #[test]
    fn vocab_a_particle_reads_as_its_mass_and_material() {
        assert_eq!(Particle::of(Material::Sand).to_string(), "mass 3, Sand");
    }

    #[test]
    fn vocab_momentum_saturates_at_the_max_speed() {
        assert_eq!(Momentum::new(250), Momentum::new(100));
    }

    #[test]
    fn vocab_a_direction_lies_between_two_neighbors_whose_shares_make_100() {
        let d = Direction::new(0.53);
        assert_eq!(d.between(), (Neighbor::Down, Neighbor::DownLeft));
        let (a, b) = d.shares();
        assert_eq!(a.0 as u32 + b.0 as u32, 100);
        assert!(a.0 > b.0, "0.53 is nearer down than down-left");
        assert_eq!(Direction::new(0.5).between(), (Neighbor::Down, Neighbor::DownLeft));
    }

    #[test]
    fn vocab_neighbors_follow_the_lattice() {
        assert_eq!(Neighbor::ALL.map(|n| n.dir()), Dir::ALL);
    }
}
