//! The physics distribution for kinetic Margolus blocks: material constants, which transfers are
//! viable, and what a physical move does to a particle and the energy around it. Data and pure
//! functions only; a cell's state changes only in its own update (`update`).
//!
//! Energy is counted in half units, so kinetic energy (½·m·|v|²) is the integer `m * momentum²`.
//! A cell's free-flowing energy is counted in the same units.

use super::State;
use super::velocity::{AXIAL, HEADINGS, MAX_MOMENTUM, SECTOR, Velocity, dot2, eased, isqrt64};
use crate::{Dir, Material};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Physics {
    /// Gravity: the energy a unit of mass gains falling half a cell (loses rising), in half units.
    /// The same for every mass, so squared momentum gains `gravity` per half-cell of drop.
    pub gravity: u32,
    /// The share of momentum a physical interaction keeps, in 256ths. The rest is drag, and its
    /// energy becomes free-flowing energy in the origin and the target.
    pub drag: u32,
    /// Each material's mass, indexed by `Material as usize`.
    pub mass: [u32; 6],
}

impl Default for Physics {
    fn default() -> Self {
        let mut mass = [0; 6];
        // The doc's constants: 0 vacuum, 1 air, 2 water, 3 sand, 4 slate, 5 bedrock.
        for (m, v) in [
            (Material::Vacuum, 0),
            (Material::Air, 1),
            (Material::Water, 2),
            (Material::Sand, 3),
            (Material::Slate, 4),
            (Material::Bedrock, 5),
        ] {
            mass[m as usize] = v;
        }
        Physics { gravity: 100, drag: 250, mass }
    }
}

/// What a physical move does: what the origin holds after, the particle as it arrives, and the
/// free-flowing energy each side gains.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub left: State,
    pub arrived: Velocity,
    pub origin_gain: u32,
    pub target_gain: u32,
    /// The height gravity turned into motion (negative: motion into height); the motion drag, and the
    /// speed limit with rounding, kept; and what the target's air held, displaced.
    pub gravity: i64,
    pub drag: u32,
    pub limit: u32,
    pub displaced: u32,
}

impl Physics {
    pub fn mass(&self, m: Material) -> u32 {
        self.mass[m as usize].min(16)
    }

    /// A particle's kinetic energy, in half units.
    pub fn kinetic(&self, m: Material, v: Velocity) -> u32 {
        if m.moves() { self.mass(m) * v.momentum as u32 * v.momentum as u32 } else { 0 }
    }

    /// Whether a cell holding `holding` has capacity: its mass is below 2 and it isn't static.
    pub fn has_capacity(&self, holding: Material) -> bool {
        !holding.is_static() && self.mass(holding) < 2
    }

    /// Whether a particle of `m` can transfer into a cell holding `holding`. So far: a substantial
    /// particle into any cell with capacity (the air it displaces becomes energy in the origin), and
    /// air into vacuum (the origin spawns an identical air).
    pub fn transfers(&self, m: Material, holding: Material) -> bool {
        m.moves() && self.has_capacity(holding) && (m.is_substantial() || holding == Material::Vacuum)
    }

    /// A move toward `d` drops this many half-cells (negative: rises). Columns alternate half a cell,
    /// so a diagonal step changes height by half a cell, a vertical one by a whole.
    pub fn drop(d: Dir) -> i64 {
        match d {
            Dir::Down => 2,
            Dir::DownLeft | Dir::DownRight => 1,
            Dir::UpLeft | Dir::UpRight => -1,
            Dir::Up => -2,
        }
    }

    /// A particle's potential energy at `height` half-cells above the floor, in half units:
    /// `mass * gravity * height`. Static particles never fall, and hold none.
    pub fn potential(&self, m: Material, height: i64) -> i64 {
        if m.moves() { (self.mass(m) * self.gravity) as i64 * height } else { 0 }
    }

    /// A velocity's vertical part (scaled by `SECTOR`, positive down) and the rest, its horizontal
    /// part.
    fn split(v: Velocity) -> (i64, (i64, i64)) {
        let (q, r) = v.vector();
        let (nq, nr) = AXIAL[Dir::Down as usize];
        let a = dot2((q as i64, r as i64), (nq as i64, nr as i64)) / 2;
        (a, (q as i64 - a * nq as i64, r as i64 - a * nr as i64))
    }

    /// Whether a particle of `m` moving at `v` can make the move toward `d`: any move down, and a
    /// climb while its motion pays for the height (`gravity` per half-cell, per unit of mass). A
    /// step up and a step down are the lattice's way of carrying any motion that isn't straight
    /// along a neighbor, a level one included, so a climb is paid from the motion as a whole, not
    /// only its rising part. A particle that can't climb has reached its apex.
    pub fn climbs(&self, _m: Material, v: Velocity, d: Dir) -> bool {
        let drop = Self::drop(d);
        drop > 0 || (v.momentum as i64).pow(2) >= self.gravity as i64 * -drop
    }

    /// Gravity on a move toward `d`: height turns into motion (or, on a climb, motion into height),
    /// `gravity * drop` of squared momentum, the same for every mass. Only the vertical part of the
    /// velocity changes; the horizontal part is kept, as a projectile's. Returns the velocity, and the
    /// kinetic energy the speed limit and rounding kept from it (half units).
    pub fn fall(&self, m: Material, v: Velocity, d: Dir, lean_cw: bool) -> (Velocity, u32) {
        let drop = Self::drop(d);
        let p0 = v.momentum as i64;
        let p2 = (p0 * p0 + self.gravity as i64 * drop).max(0);
        let s = SECTOR as i64;
        let (a0, mut h) = Self::split(v);
        let hh = dot2(h, h) / 2;
        // The vertical part keeps its own direction; gravity changes only its size, a step down
        // adding to it and a step up taking from it. A particle moving level has none, and a step
        // down gives it some, downward. A step up the vertical part can't pay for comes out of the
        // level part, leaving the particle level.
        let up_or_down = if a0 != 0 { a0.signum() } else { drop.signum() };
        let a2 = p2 * s * s - hh;
        let a = if a2 >= 0 {
            isqrt64(a2) * up_or_down
        } else {
            let (have, want) = (isqrt64(hh).max(1), isqrt64(p2 * s * s));
            h = (h.0 * want / have, h.1 * want / have);
            0
        };
        let (nq, nr) = AXIAL[Dir::Down as usize];
        let heading =
            Velocity::of_vector((h.0 + a * nq as i64) as i32, (h.1 + a * nr as i64) as i32, v.heading, lean_cw).heading;
        let raw = isqrt64(p2).min(MAX_MOMENTUM as i64) as u32;
        let p = eased(p0 as u32, raw);
        let kept = self.mass(m) as i64 * (p2 - (p * p) as i64);
        (Velocity { heading, momentum: p as u8 }, kept as u32)
    }

    /// A physical move of `origin`'s particle toward `d`, into `target`, which stands `height`
    /// half-cells above the floor. Gravity turns height into motion, or motion into height (`fall`);
    /// then drag takes its share of momentum. What the speed limit, rounding and drag keep from the
    /// motion is split between origin and target as free-flowing energy. An air particle displaced
    /// from the target becomes energy in the origin, its height's energy with it. `lean_cw` breaks a
    /// heading that lands precisely on a neighbor.
    pub fn moved(&self, origin: &State, d: Dir, target: &State, height: i64, lean_cw: bool) -> Move {
        let m = origin.material;
        let (fallen, limit) = self.fall(m, origin.velocity, d, lean_cw);
        let kept = fallen.momentum as u32 * self.drag.min(256) / 256;
        let arrived = Velocity { momentum: kept as u8, ..fallen };
        let drag = self.kinetic(m, fallen) - self.kinetic(m, arrived);
        let lost = drag + limit;
        let displaced = if target.material == Material::Air {
            self.kinetic(Material::Air, target.velocity) + self.potential(Material::Air, height) as u32
        } else {
            0
        };
        let left = if m == Material::Air && target.material == Material::Vacuum {
            // Air into vacuum: an identical air spawns in the origin.
            State { proposal: None, ..*origin }
        } else {
            State { material: Material::Vacuum, velocity: Velocity::down(lean_cw), proposal: None, ..*origin }
        };
        Move {
            left,
            arrived,
            origin_gain: lost / 2 + displaced,
            target_gain: lost - lost / 2,
            gravity: self.mass(m) as i64 * self.gravity as i64 * Self::drop(d),
            drag,
            limit,
            displaced,
        }
    }
}

/// What a deflection does to each side: the change to its velocity (axial units, scaled by
/// `SECTOR`), and its share of the energy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Deflection {
    pub origin_dv: (i32, i32),
    pub target_dv: (i32, i32),
    /// Each side's share of the energy: the change in its kinetic energy this deflection assumes,
    /// plus the free-flowing energy it gains. The two always sum to zero.
    pub origin_share: i64,
    pub target_share: i64,
}

impl Physics {
    /// A rejected proposal: the origin's particle deflects off its target toward `d`. One rule, two
    /// variables. Momentum is exchanged along the line between the two cells, by their mass ratio: a
    /// heavier origin carries on and pushes the target ahead of it (propagate), equal masses hand it
    /// over, a lighter origin rebounds (deflect). A static target (`None`) is infinite mass: the
    /// origin reflects. The bounce of the lighter side sets how much of the closing motion comes back,
    /// and the same share of the sideways slide passes (the rest is grip). Motion the bounce doesn't
    /// return becomes free-flowing energy, split between origin and target. `leans` breaks a velocity
    /// landing precisely on a neighbor, for the origin and the target.
    pub fn deflected(&self, origin: &State, d: Dir, target: Option<&State>, leans: (bool, bool)) -> Deflection {
        // The mass gradient: a heavier particle at rest has offered its momentum on and chills. It is
        // inert to a lighter one, which reflects off it as off something static. Either way round.
        // At rest: its motion couldn't lift it half a cell (squared momentum below `gravity`).
        let inert = |a: &State, b: &State| {
            (a.velocity.momentum as u32).pow(2) < self.gravity && self.mass(a.material) > self.mass(b.material)
        };
        if let Some(t) = target
            && inert(origin, t)
        {
            let x = self.deflected(t, d.opposite(), None, (leans.1, leans.0));
            return Deflection { target_dv: x.origin_dv, target_share: x.origin_share, ..Deflection::default() };
        }
        let target = target.filter(|t| !inert(t, origin));
        let n = AXIAL[d as usize];
        let v1 = origin.velocity.vector();
        let v2 = target.map_or((0, 0), |t| t.velocity.vector());
        // Normal components, scaled: a unit step's own dot2 is 2.
        let w = |v: (i32, i32)| (v.0 as i64, v.1 as i64);
        let (u1, u2) = (dot2(w(v1), w(n)) / 2, dot2(w(v2), w(n)) / 2);
        let closing = u1 - u2;
        if closing <= 0 {
            return Deflection::default();
        }
        let m1 = self.mass(origin.material).max(1) as i64;
        // The lighter side's bounce; a static target is the heavier side.
        let lighter = match target {
            Some(t) if self.mass(t.material) < self.mass(origin.material) => t.material,
            _ => origin.material,
        };
        let e = self.bounce(lighter) as i64;
        // Sideways parts: what's left of each velocity off the line between the cells.
        let side = |v: (i32, i32), u: i64| (v.0 as i64 - u * n.0 as i64, v.1 as i64 - u * n.1 as i64);
        let (t1, t2) = (side(v1, u1), side(v2, u2));
        let slide = (t1.0 - t2.0, t1.1 - t2.1);
        // Each side's change in normal velocity and in sideways velocity (per unit mass, scaled).
        let ((j1, f1), (j2, f2)) = match target {
            None => ((closing * (256 + e) / 256, (slide.0 * (256 - e) / 256, slide.1 * (256 - e) / 256)), (0, (0, 0))),
            Some(t) => {
                let m2 = self.mass(t.material).max(1) as i64;
                // The impulse, in momentum: the reduced mass m1 m2 / (m1 + m2) times (1 + e) of the
                // closing speed; grip's, the reduced mass times its share of the slide.
                let j = m1 * m2 * (256 + e) * closing / (256 * (m1 + m2));
                let k = |s: i64| m1 * m2 * (256 - e) * s / (256 * (m1 + m2));
                let f = (k(slide.0), k(slide.1));
                ((j / m1, (f.0 / m1, f.1 / m1)), (j / m2, (f.0 / m2, f.1 / m2)))
            }
        };
        let origin_dv = ((-j1 * n.0 as i64 - f1.0) as i32, (-j1 * n.1 as i64 - f1.1) as i32);
        let target_dv = ((j2 * n.0 as i64 + f2.0) as i32, (j2 * n.1 as i64 + f2.1) as i32);
        let ke = |m: Material, v: Velocity| self.kinetic(m, v) as i64;
        let o_change = ke(origin.material, origin.velocity.impelled(origin_dv.0, origin_dv.1, leans.0))
            - ke(origin.material, origin.velocity);
        let t_change = target.map_or(0, |t| {
            ke(t.material, t.velocity.impelled(target_dv.0, target_dv.1, leans.1)) - ke(t.material, t.velocity)
        });
        // What the bounce didn't return, split between the two; against a static target, all the
        // origin's.
        let lost = -(o_change + t_change);
        let (origin_gain, target_gain) = match target {
            Some(_) => (lost / 2, lost - lost / 2),
            None => (lost, 0),
        };
        Deflection { origin_dv, target_dv, origin_share: o_change + origin_gain, target_share: t_change + target_gain }
    }

    /// A material's bounce, in 256ths: the share of closing motion a deflection gives back, and the
    /// share of the sideways slide it lets pass. A function of mass for now (a material constant
    /// later): `256 - 12 (mass - 1)(mass - 2)`. Air and water are elastic, sand grips, slate and
    /// bedrock more so.
    pub fn bounce(&self, m: Material) -> u32 {
        let m = self.mass(m);
        256u32.saturating_sub(12 * m.saturating_sub(1) * m.saturating_sub(2))
    }

    /// Gravity on a particle that can't move: if both its targets are climbs its motion can't pay
    /// for, and one of them has room, it has reached its apex and its rise turns over, its speed
    /// kept (none, for a particle that arrived with nothing left), as a ball tossed up comes back
    /// down. Packed in (no room), its rise is a push still to
    /// pass on, and it keeps it.
    pub fn apex(&self, m: Material, v: Velocity, room: [bool; 2]) -> Velocity {
        let climbs = [v.ccw(), v.cw()].map(|d| self.climbs(m, v, d));
        if climbs.iter().any(|&c| c) || !room.iter().any(|&r| r) {
            return v;
        }
        let h = (HEADINGS as i32 / 2 - v.heading as i32).rem_euclid(HEADINGS as i32);
        Velocity { heading: h as u16, ..v }
    }

    /// The closing speed of `o` on `t`, along the step `d` from `o` to `t`, scaled: positive when
    /// they approach.
    pub fn closing(&self, o: Velocity, t: Velocity, d: Dir) -> i64 {
        let n = AXIAL[d as usize];
        let w = |v: (i32, i32)| (v.0 as i64, v.1 as i64);
        (dot2(w(o.vector()), w(n)) - dot2(w(t.vector()), w(n))) / 2
    }
}
