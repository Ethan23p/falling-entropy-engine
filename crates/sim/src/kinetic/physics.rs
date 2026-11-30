//! The physics distribution for kinetic Margolus blocks: material constants, which transfers are
//! viable, and what a physical move does to a particle and the energy around it. Data and pure
//! functions only; a cell's state changes only in its own update (`update`).
//!
//! Energy is counted in half units, so kinetic energy (½·m·|v|²) is the integer `m * momentum²`.
//! A cell's free-flowing energy is counted in the same units.

use super::State;
use super::velocity::{AXIAL, MAX_MOMENTUM, SECTOR, Velocity, dot2, eased, isqrt64};
use crate::{Dir, Material};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Physics {
    /// Gravity: the energy a unit of mass gains falling half a cell (loses rising), in half units.
    /// The same for every mass, so squared momentum gains `gravity` per half-cell of drop.
    pub gravity: u32,
    /// The share of momentum a physical interaction keeps, in 256ths. The rest is drag, and its
    /// energy becomes free-flowing energy in the origin and the target.
    pub drag: u32,
    /// The share of a push, in 256ths, a light particle passes to a particle of its own mass when it
    /// deflects off it. Light matter juggles momentum: instead of handing the whole push on and
    /// stopping dead, the origin passes this much and turns back with the rest of the energy.
    pub pass: u32,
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
        Physics { gravity: 100, drag: 250, pass: 128, mass }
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
    /// climb only while its rising motion pays for the height (`gravity` per half-cell, per unit of
    /// mass). A particle that can't climb has reached its apex.
    pub fn climbs(&self, _m: Material, v: Velocity, d: Dir) -> bool {
        let drop = Self::drop(d);
        if drop > 0 {
            return true;
        }
        let (a, _) = Self::split(v);
        let s = SECTOR as i64;
        a < 0 && a * a >= self.gravity as i64 * -drop * s * s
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
        let (_, h) = Self::split(v);
        let hh = dot2(h, h) / 2;
        let a = isqrt64((p2 * s * s - hh).max(0)) * drop.signum();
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
    /// A rejected proposal: the origin's particle deflects off its target toward `d`. Momentum is
    /// exchanged along the line between the two cells (the sideways part is kept), by their mass
    /// ratio: equal masses pass it through, a heavier origin pushes the target on, a lighter one
    /// rebounds. A static target (`None`) is infinite mass: the origin reflects. Drag takes its share
    /// of the closing momentum, and the energy lost is split between origin and target. `leans` breaks
    /// a velocity landing precisely on a neighbor, for the origin and the target.
    pub fn deflected(&self, origin: &State, d: Dir, target: Option<&State>, leans: (bool, bool)) -> Deflection {
        // A heavier particle at rest is inert to a lighter one: the lighter one's push does nothing to
        // it, and it deflects as off something static. Either way round: an inert origin closed on by
        // a lighter target is a static wall to that target.
        if let Some(t) = target
            && origin.velocity.momentum == 0
            && self.mass(origin.material) > self.mass(t.material)
        {
            let x = self.deflected(t, d.opposite(), None, (leans.1, leans.0));
            return Deflection {
                origin_dv: (0, 0),
                target_dv: x.origin_dv,
                origin_share: 0,
                target_share: x.origin_share,
            };
        }
        let target =
            target.filter(|t| !(t.velocity.momentum == 0 && self.mass(t.material) > self.mass(origin.material)));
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
        let slip = |m: Material| self.slip(m) as i64;
        let e = match target {
            // The lighter side governs: a heavy particle hitting a light one hands its momentum to
            // the light one's slipperiness, and a light one bounces off a heavy one by its own.
            Some(t) => match self.mass(origin.material).cmp(&self.mass(t.material)) {
                std::cmp::Ordering::Less => slip(origin.material),
                std::cmp::Ordering::Greater => slip(t.material),
                std::cmp::Ordering::Equal => (slip(origin.material) + slip(t.material)) / 2,
            },
            None => slip(origin.material),
        };
        let g = 256 - e;
        // Sideways parts: what's left of each velocity off the line between the cells.
        let side = |v: (i32, i32), u: i64| (v.0 as i64 - u * n.0 as i64, v.1 as i64 - u * n.1 as i64);
        let (t1, t2) = (side(v1, u1), side(v2, u2));
        let slide = (t1.0 - t2.0, t1.1 - t2.1);
        let m1 = self.mass(origin.material).max(1) as i64;
        let ((j1, f1), (j2, f2)) = match target {
            // Infinite mass: the origin's normal part reverses, scaled by the bounce, and grip takes
            // its share of the slide.
            None => ((closing * (256 + e) / 256, (slide.0 * g / 256, slide.1 * g / 256)), (0, (0, 0))),
            Some(t) => {
                let m2 = self.mass(t.material).max(1) as i64;
                // The impulse, in momentum: m1 m2 (1 + e) closing / (m1 + m2); grip's, the same
                // reduced mass times its share of the slide.
                let j = m1 * m2 * (256 + e) * closing / (256 * (m1 + m2));
                let k = |s: i64| m1 * m2 * g * s / (256 * (m1 + m2));
                let f = (k(slide.0), k(slide.1));
                let light = m1 == m2 && self.slip(origin.material) == 256;
                match self.redirected(u1, u2, j / m2) {
                    // Light on light: the origin is redirected, not stopped. The target takes `pass`
                    // of the push; the origin turns back along the line with the energy left over.
                    Some((j1, j2)) if light => ((j1, (f.0 / m1, f.1 / m1)), (j2, (f.0 / m2, f.1 / m2))),
                    _ => ((j / m1, (f.0 / m1, f.1 / m1)), (j / m2, (f.0 / m2, f.1 / m2))),
                }
            }
        };
        // A heavy particle offers its momentum to a lighter one and goes still along the line: what
        // forward motion the hit left it passes on too, its energy carried by the target.
        let (j1, j2) = match target {
            Some(t) if self.mass(t.material) < self.mass(origin.material) && u1 - j1 > 0 => {
                let m2 = self.mass(t.material).max(1) as i64;
                let (u1a, u2a) = (u1 - j1, u2 + j2);
                let u2b = isqrt64(u2a * u2a + m1 * u1a * u1a / m2).max(u2a);
                (u1, u2b - u2)
            }
            _ => (j1, j2),
        };
        let origin_dv = ((-j1 * n.0 as i64 - f1.0) as i32, (-j1 * n.1 as i64 - f1.1) as i32);
        let target_dv = ((j2 * n.0 as i64 + f2.0) as i32, (j2 * n.1 as i64 + f2.1) as i32);
        let ke = |m: Material, v: Velocity| self.kinetic(m, v) as i64;
        let o_change = ke(origin.material, origin.velocity.impelled(origin_dv.0, origin_dv.1, leans.0))
            - ke(origin.material, origin.velocity);
        let t_change = target.map_or(0, |t| {
            ke(t.material, t.velocity.impelled(target_dv.0, target_dv.1, leans.1)) - ke(t.material, t.velocity)
        });
        // What drag took, split between the two; against a static target, all the origin's.
        let lost = -(o_change + t_change);
        let (origin_gain, target_gain) = match target {
            Some(_) => (lost / 2, lost - lost / 2),
            None => (lost, 0),
        };
        Deflection { origin_dv, target_dv, origin_share: o_change + origin_gain, target_share: t_change + target_gain }
    }

    /// A deflection between equal masses that redirects the origin: the target's normal part gains
    /// `pass` of the full push `push`; the origin's normal part turns back with what energy is left.
    /// Returns the normal impulses (per unit mass) on origin and target, or none where the origin
    /// would not come away from the target.
    fn redirected(&self, u1: i64, u2: i64, push: i64) -> Option<(i64, i64)> {
        let j2 = push * self.pass.min(256) as i64 / 256;
        let u2_after = u2 + j2;
        let left = u1 * u1 + u2 * u2 - u2_after * u2_after;
        let u1_after = -isqrt64(left.max(0));
        (left >= 0 && u1_after < u2_after).then_some((u1 - u1_after, j2))
    }

    /// How slippery a particle is, in 256ths: the share of closing momentum a deflection gives back
    /// (its bounce, `e`), and the share of the sideways slide it lets pass (the rest is grip). Mass
    /// stands in for it: `256 - (256 - drag) * 2 (mass - 1)(mass - 2)`. Air and water are
    /// elastic (water keeps its jostle), sand gripping.
    pub fn slip(&self, m: Material) -> u32 {
        let loss = 256 - self.drag.min(256);
        let m = self.mass(m);
        let k = 2 * m.saturating_sub(1) * m.saturating_sub(2);
        256u32.saturating_sub(loss * k)
    }

    /// The rest point: a deflected particle whose motion couldn't lift it half a cell (squared
    /// momentum below `gravity`) settles with its heading down, leaning the side `lean_cw` picks.
    pub fn settled(&self, v: Velocity, lean_cw: bool) -> Velocity {
        if (v.momentum as u32).pow(2) >= self.gravity { v } else { Velocity::down(lean_cw) }
    }

    /// The closing speed of `o` on `t`, along the step `d` from `o` to `t`, scaled: positive when
    /// they approach.
    pub fn closing(&self, o: Velocity, t: Velocity, d: Dir) -> i64 {
        let n = AXIAL[d as usize];
        let w = |v: (i32, i32)| (v.0 as i64, v.1 as i64);
        (dot2(w(o.vector()), w(n)) - dot2(w(t.vector()), w(n))) / 2
    }
}
