//! The lattice of cells, two published states each (one per phase parity), and the synchronizer:
//! a cell updates once each of its neighbors has reached its phase, reading their state of that
//! phase, so cells may update in any order.

use super::update::next;
use super::velocity::Velocity;
use super::{Ledger, Physics, SALT_SEED, State};
use crate::{Dir, Material, hash, neighbor};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct World {
    width: i32,
    height: i32,
    cells: Vec<[State; 2]>,
    phases: Vec<u32>,
    pub physics: Physics,
    /// Measurements, summed over every update so far.
    pub leaks: u64,
    pub moves: u64,
    pub deflections: u64,
    /// The energy books, by cause, summed over every update and every placement so far.
    pub ledger: Ledger,
}

impl World {
    /// An empty lattice: vacuum. Each cell's seed starts from its position; cells never see it.
    pub fn new(width: i32, height: i32) -> World {
        let mut cells = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let seed = hash(x, y, 0, SALT_SEED);
                let s = State {
                    material: Material::Vacuum,
                    velocity: Velocity::down(seed & 1 == 1),
                    energy: 0,
                    seed,
                    proposal: None,
                };
                cells.push([s, s]);
            }
        }
        let phases = vec![0; (width * height) as usize];
        World {
            width,
            height,
            cells,
            phases,
            physics: Physics::default(),
            leaks: 0,
            moves: 0,
            deflections: 0,
            ledger: Ledger::default(),
        }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    fn index(&self, x: i32, y: i32) -> usize {
        (y * self.width + x) as usize
    }

    pub fn phase(&self, x: i32, y: i32) -> u32 {
        self.phases[self.index(x, y)]
    }

    /// What the cell published at its current phase.
    pub fn cell(&self, x: i32, y: i32) -> State {
        let i = self.index(x, y);
        self.cells[i][(self.phases[i] & 1) as usize]
    }

    pub fn material(&self, x: i32, y: i32) -> Material {
        self.cell(x, y).material
    }

    /// Places a fresh particle of `m` (vacuum erases), at rest, intending down; the cell keeps its
    /// seed and its free-flowing energy.
    pub fn paint(&mut self, x: i32, y: i32, m: Material) {
        let mut s = self.cell(x, y);
        s.material = m;
        s.velocity = Velocity::down(s.seed & 2 == 2);
        s.proposal = None;
        self.put(x, y, s);
    }

    /// Overwrites the cell's current published state. Energy it adds or removes is the brush's.
    pub fn put(&mut self, x: i32, y: i32, s: State) {
        self.ledger.brush += self.held(&s, x, y) - self.held(&self.cell(x, y), x, y);
        let i = self.index(x, y);
        let p = (self.phases[i] & 1) as usize;
        self.cells[i][p] = s;
    }

    /// Updates one cell if no neighbor is behind it. Returns whether it advanced.
    pub fn update(&mut self, x: i32, y: i32) -> bool {
        let i = self.index(x, y);
        let phase = self.phases[i];
        let p = (phase & 1) as usize;
        let mut seen = [State::BEDROCK; 6];
        for d in Dir::ALL {
            let (nx, ny) = neighbor(x, y, d);
            if !self.in_bounds(nx, ny) {
                continue;
            }
            let n = self.index(nx, ny);
            if self.phases[n] < phase {
                return false;
            }
            seen[d as usize] = self.cells[n][p];
        }
        let (s, report) = next(self.cells[i][p], &seen, &self.physics, self.height_of(x, y));
        self.cells[i][1 - p] = s;
        self.phases[i] = phase + 1;
        self.leaks += report.leak as u64;
        self.moves += report.received as u64;
        self.deflections += report.deflected as u64;
        self.ledger += report.ledger;
        true
    }

    /// One phase for every cell, row by row (any order gives the same result).
    pub fn step(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                self.update(x, y);
            }
        }
    }

    /// One phase for every cell, in the order `order` gives, repeating passes until all advanced.
    pub fn step_in(&mut self, order: &[(i32, i32)]) {
        let target = self.phase(0, 0) + 1;
        while order.iter().any(|&(x, y)| self.phase(x, y) < target) {
            for &(x, y) in order {
                if self.phase(x, y) < target {
                    self.update(x, y);
                }
            }
        }
    }

    pub fn count(&self, m: Material) -> usize {
        (0..self.height).map(|y| (0..self.width).filter(|&x| self.material(x, y) == m).count()).sum()
    }

    /// Total energy, in half units: every particle's kinetic and potential energy plus every cell's
    /// free-flowing energy.
    pub fn energy(&self) -> u64 {
        let mut total = 0i64;
        for y in 0..self.height {
            for x in 0..self.width {
                total += self.held(&self.cell(x, y), x, y);
            }
        }
        total as u64
    }

    /// The potential energy alone.
    pub fn potential(&self) -> u64 {
        let mut total = 0i64;
        for y in 0..self.height {
            for x in 0..self.width {
                total += self.physics.potential(self.material(x, y), self.height_of(x, y));
            }
        }
        total as u64
    }

    /// Total momentum, `mass * velocity` summed as axial vectors (scaled by `SECTOR`).
    pub fn momentum(&self) -> (i64, i64) {
        let mut total = (0i64, 0i64);
        for y in 0..self.height {
            for x in 0..self.width {
                let s = self.cell(x, y);
                if s.material.moves() {
                    let (q, r) = s.velocity.vector();
                    let m = self.physics.mass(s.material) as i64;
                    total = (total.0 + m * q as i64, total.1 + m * r as i64);
                }
            }
        }
        total
    }

    /// How high a cell stands above the floor, in half-cells: odd columns sit half a cell lower.
    pub fn height_of(&self, x: i32, y: i32) -> i64 {
        (2 * (self.height - 1 - y) + 1 - (x & 1)) as i64
    }

    /// What a cell's state holds: its particle's kinetic and potential energy, and its free-flowing
    /// energy.
    fn held(&self, s: &State, x: i32, y: i32) -> i64 {
        s.energy as i64
            + self.physics.kinetic(s.material, s.velocity) as i64
            + self.physics.potential(s.material, self.height_of(x, y))
    }

    /// The total less what the ledger says entered it: energy no cause accounts for. Zero when the
    /// books are honest.
    pub fn unexplained(&self) -> i64 {
        self.energy() as i64 - self.ledger.entered()
    }

    /// The free-flowing energy alone.
    pub fn free_energy(&self) -> u64 {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .map(|(x, y)| self.cell(x, y).energy as u64)
            .sum()
    }
}
