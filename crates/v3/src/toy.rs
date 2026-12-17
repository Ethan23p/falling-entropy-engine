//! The toy column: a column a packet wide and 20 high, the smallest place to watch packets fall and
//! come to rest. One rule set, in Ethan's words (12/17):
//!
//! - **Momentum is a quantity, and it can be transferred.** Gravity grants each packet some every
//!   phase. Momentum only leaves by burning into energy.
//! - **Drag (v3.15, deflect and propagate):** a packet intends to move by all it holds (at most one
//!   cell a phase); moving costs [`DRAG`] of the momentum that moved it, burned. So falling speeds up
//!   until drag burns gravity's grant.
//! - **Deflect:** what a boundary's hard constraint refuses comes back to the packet reflected,
//!   less a burn that grows with mass ([`keep`]). So the physics is sharp.
//! - **Propagate:** a halt by a neighbouring packet splits the refused momentum by mass, like an
//!   elastic collision (equal masses hand it all over, a light one bounces off a heavy one); each side
//!   keeps [`keep`] of its share. A pulse goes down a stack a packet a phase, reflects off the
//!   boundary and cancels against the weight coming down; what's left comes back up. Water carries it
//!   back, sand absorbs it.
//!
//! Heights are measured up from the floor; momentum is signed, positive pointing down. A packet of mass `m` holding
//! momentum `p` intends to move `p / m` cell spacings a phase. The column is a stack of cells, one per
//! unit of height; the bottom cell holds the boundary (its surface at height 0). Each cell reads
//! only published state: packets' positions, intentions and the transfers handed to them.
//!
//! **The strip:** the same line laid on its side ([`Column::strip`]): packets in a row between two
//! walls, gravity across the row (held by the floor, so it adds nothing along it), and sideways
//! pushes instead: a throw (starting momentum) or a steady push each phase ([`Column::push`]).
//! There "height" is the distance from the left wall, and positive momentum points left.

/// One phase of gravity's grant (per unit mass: every packet falls alike).
pub const GRAVITY: f32 = 0.12;
/// Drag: the share of the momentum that moves a packet which burns into energy (vacuum treated as
/// air). Falling speeds up until drag burns gravity's grant each phase.
pub const DRAG: f32 = 0.15;
/// Burn per unit mass in a deflection or propagation: a packet keeps `1 - BURN × mass` of what
/// comes back to it or is handed to it (sand 2: 0.9, water 1: 0.95, air 0.5: 0.975).
pub const BURN: f32 = 0.05;
/// At most one cell spacing a phase; what a packet holds past that stays held.
pub const MAX_SPEED: f32 = 1.0;
/// A packet's radius: two packets touch at twice this.
pub const RADIUS: f32 = 0.25;
/// Masses (Ethan's values).
pub const AIR: f32 = 0.5;
pub const WATER: f32 = 1.0;
pub const SAND: f32 = 2.0;

/// The share of deflected or propagated momentum a packet of this mass keeps.
pub fn keep(mass: f32) -> f32 {
    (1.0 - BURN * mass).max(0.0)
}

/// A packet in the column: its height (of its centre), the momentum it holds (downward), its mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    pub height: f32,
    pub momentum: f32,
    pub mass: f32,
}

/// What a phase did to one packet, published by the cell holding it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// How far it moved (down).
    pub moved: f32,
    /// The momentum a hard constraint refused (down).
    pub refused: f32,
    /// Of that, what came back to it (deflected) and what propagated into the packet that halted it.
    pub deflected: f32,
    pub to_packet: f32,
    /// Momentum it burned into energy this phase (drag, deflection, propagation), as a magnitude.
    pub burned: f32,
}

/// The column: its packets (bottom first), the momentum handed between them, and the books.
#[derive(Clone, Debug)]
pub struct Column {
    pub height: f32,
    pub packets: Vec<Packet>,
    /// Momentum propagated into packets last phase, waiting to be taken up (by packet index).
    pub handed: Vec<f32>,
    /// What each packet did last phase.
    pub last: Vec<Step>,
    /// The books, over all phases (signed, down positive): momentum granted (gravity, pushes), taken
    /// by the boundary, burned into energy. What the packets hold (and is waiting for them) is the
    /// rest.
    pub granted: f32,
    pub boundary: f32,
    pub burned: f32,
    /// The energy the burns made (magnitudes), over all phases.
    pub energy: f32,
    pub phase: u32,
    /// Gravity's grant each phase, along the line (0 on a strip).
    pub gravity: f32,
    /// A steady push on each packet each phase, per unit mass (positive: down, or left).
    pub push: Vec<f32>,
}

impl Column {
    /// A column `height` high with water packets at rest at these heights.
    pub fn new(height: f32, at: &[f32]) -> Column {
        Column::made(height, &at.iter().map(|&h| (h, 0.0, WATER)).collect::<Vec<_>>())
    }

    /// A column of packets `(height, momentum, mass)`.
    pub fn made(height: f32, at: &[(f32, f32, f32)]) -> Column {
        let mut packets: Vec<Packet> =
            at.iter().map(|&(h, m, mass)| Packet { height: h, momentum: m * mass, mass }).collect();
        packets.sort_by(|a, b| a.height.total_cmp(&b.height));
        let n = packets.len();
        Column {
            height,
            packets,
            handed: vec![0.0; n],
            last: vec![Step::default(); n],
            granted: 0.0,
            boundary: 0.0,
            burned: 0.0,
            energy: 0.0,
            phase: 0,
            gravity: GRAVITY,
            push: vec![0.0; n],
        }
    }

    /// The momentum the packets hold, and that waits for them.
    pub fn held(&self) -> f32 {
        self.packets.iter().map(|p| p.momentum).sum::<f32>() + self.handed.iter().sum::<f32>()
    }

    /// Whether the books close: granted plus what was there at the start = held + boundary + burned.
    pub fn books(&self, start: f32) -> f32 {
        self.granted + start - (self.held() + self.boundary + self.burned)
    }

    /// A column like [`Column::new`] whose packets start with these speeds (thrown; positive is
    /// down).
    pub fn thrown(height: f32, at: &[(f32, f32)]) -> Column {
        Column::made(height, &at.iter().map(|&(h, v)| (h, v, WATER)).collect::<Vec<_>>())
    }

    /// A strip `length` long: packets in a row between two walls with these positions and starting
    /// speeds (thrown; positive is left), and no gravity along it.
    pub fn strip(length: f32, at: &[(f32, f32)]) -> Column {
        Column { gravity: 0.0, ..Column::thrown(length, at) }
    }

    /// One phase, for every cell alike (each packet's cell reads only published state):
    /// 1. gravity grants momentum, and the packet takes up what was propagated into it;
    /// 2. the packet intends to move by all it holds (its speed, at most [`MAX_SPEED`]);
    /// 3. its cell gives feedback: the hard constraint ahead (a boundary's surface, or the
    ///    neighbouring packet where that one is foreseen to end), the move it approves;
    /// 4. the packet moves, and drag burns [`DRAG`] of the momentum that moved it; the refused
    ///    momentum deflects and propagates: off a boundary it all comes back reflected; against a
    ///    packet it splits by mass like an elastic collision (equal masses hand it all over, a light
    ///    one bounces off a heavy one); each side keeps [`keep`] of its share and burns the rest.
    pub fn pass(&mut self) {
        let n = self.packets.len();
        let (low, high) = (RADIUS, self.height - RADIUS);
        // 1-2: take up, intend (published).
        let held: Vec<f32> = (0..n)
            .map(|k| {
                let p = &self.packets[k];
                p.momentum + p.mass * (self.gravity + self.push[k]) + self.handed[k]
            })
            .collect();
        let travel: Vec<f32> = (0..n).map(|k| (held[k] / self.packets[k].mass).clamp(-MAX_SPEED, MAX_SPEED)).collect();
        let intention: Vec<f32> =
            self.packets.iter().zip(&travel).map(|(p, &d)| (p.height - d).clamp(low, high)).collect();
        // Where each packet is foreseen to end, read from published state: its intention, held by
        // where its own neighbour is now (a packet can't end inside the one it's moving toward).
        let foreseen_down: Vec<f32> = (0..n)
            .map(|k| intention[k].max(if k > 0 { self.packets[k - 1].height + 2.0 * RADIUS } else { low }))
            .collect();
        let foreseen_up: Vec<f32> = (0..n)
            .map(|k| intention[k].min(if k + 1 < n { self.packets[k + 1].height - 2.0 * RADIUS } else { high }))
            .collect();
        self.granted += self.packets.iter().zip(&self.push).map(|(p, f)| p.mass * (self.gravity + f)).sum::<f32>();
        let masses: Vec<f32> = self.packets.iter().map(|p| p.mass).collect();
        // 3-4: feedback, the move, deflection and propagation.
        let mut handed = vec![0.0; n];
        for (k, p) in self.packets.iter_mut().enumerate() {
            let m = p.mass;
            let wanted = p.height - travel[k];
            let below = if k > 0 { foreseen_down[k - 1] + 2.0 * RADIUS } else { f32::MIN };
            let above = if k + 1 < n { foreseen_up[k + 1] - 2.0 * RADIUS } else { f32::MAX };
            let at = if travel[k] >= 0.0 {
                wanted.max(low).max(below).min(p.height)
            } else {
                wanted.min(high).min(above).max(p.height)
            };
            let moved = p.height - at;
            let mut step = Step { moved, ..Step::default() };
            // Drag on the momentum that moved it.
            let drag = DRAG * m * moved;
            let mut momentum = held[k] - drag;
            self.burned += drag;
            step.burned += drag.abs();
            // A halt refuses all the packet holds past what moved it (not only its one phase's
            // travel): the whole momentum deflects and propagates.
            let halted = (wanted - at).abs() > 1e-9;
            let refused = if halted { held[k] - m * moved } else { 0.0 };
            if refused.abs() > 1e-9 {
                step.refused = refused;
                momentum -= refused;
                let neighbour = if refused > 0.0 {
                    (k > 0 && below >= low).then(|| k - 1)
                } else {
                    (k + 1 < n && above <= high).then(|| k + 1)
                };
                match neighbour {
                    Some(j) => {
                        let big = masses[j];
                        let back = refused * (m - big) / (m + big);
                        let on = refused * 2.0 * big / (m + big);
                        let (kept_back, kept_on) = (back * keep(m), on * keep(big));
                        momentum += kept_back;
                        handed[j] += kept_on;
                        step.deflected = kept_back;
                        step.to_packet = kept_on;
                        self.burned += refused - kept_back - kept_on;
                        step.burned += (back - kept_back).abs() + (on - kept_on).abs();
                    }
                    None => {
                        let back = -refused * keep(m);
                        momentum += back;
                        step.deflected = back;
                        self.boundary += refused - back;
                        step.burned += (refused * (1.0 - keep(m))).abs();
                    }
                }
            }
            self.energy += step.burned;
            p.height = at;
            p.momentum = momentum;
            self.last[k] = step;
        }
        self.handed = handed;
        self.phase += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &mut Column, phases: u32) {
        for _ in 0..phases {
            c.pass();
        }
    }

    fn stack(n: usize, mass: f32) -> Vec<(f32, f32, f32)> {
        (0..n).map(|k| ((1.0 + 2.0 * k as f32) * RADIUS, 0.0, mass)).collect()
    }

    /// The highest a packet gets over these phases.
    fn peak(c: &mut Column, k: usize, phases: u32) -> f32 {
        let mut top = c.packets[k].height;
        for _ in 0..phases {
            c.pass();
            top = top.max(c.packets[k].height);
        }
        top
    }

    #[test]
    fn conservation_toy_books_close_granted_held_boundary_burned() {
        for mass in [AIR, WATER, SAND] {
            let mut at = stack(4, mass);
            at.push((6.0, 5.0, mass));
            let mut c = Column::made(20.0, &at);
            let start = c.held();
            for _ in 0..600 {
                c.pass();
                assert!(c.books(start).abs() < 1e-2, "mass {mass}: books off by {}", c.books(start));
            }
        }
    }

    #[test]
    fn evaluate_toy_falling_speeds_up_until_drag_burns_gravity() {
        let mut c = Column::made(20.0, &[(19.0, 0.0, WATER)]);
        let mut speeds = Vec::new();
        for _ in 0..20 {
            let h = c.packets[0].height;
            c.pass();
            speeds.push(h - c.packets[0].height);
        }
        println!("fall speeds: {speeds:?}");
        assert!(speeds[10] > speeds[2], "it speeds up");
        // Terminal speed: drag burns gravity's grant, g / DRAG.
        let terminal = GRAVITY / DRAG;
        assert!((speeds[19] - terminal).abs() < 0.05, "near terminal {terminal}: {}", speeds[19]);
    }

    #[test]
    fn resolve_toy_one_packet_falls_and_rests_on_the_boundary() {
        for mass in [WATER, SAND] {
            let mut c = Column::made(20.0, &[(18.0, 0.0, mass)]);
            run(&mut c, 400);
            println!("mass {mass}: {:?}, last {:?}", c.packets[0], c.last[0]);
            assert!((c.packets[0].height - RADIUS).abs() < 1e-5);
        }
    }

    #[test]
    fn resolve_toy_stacks_hold_still_and_pressure_grows_downward() {
        for mass in [WATER, SAND] {
            let mut c = Column::made(20.0, &stack(5, mass));
            run(&mut c, 600);
            let pressure: Vec<f32> = c.last.iter().map(|s| s.refused).collect();
            println!("mass {mass}: refused per packet (bottom first) {pressure:?}");
            for (k, p) in c.packets.iter().enumerate() {
                assert!((p.height - (1.0 + 2.0 * k as f32) * RADIUS).abs() < 1e-4, "packet {k} at {}", p.height);
            }
            assert!(pressure[1] > pressure[4], "the deeper packet holds more");
        }
    }

    #[test]
    fn evaluate_toy_a_hard_throw_comes_back_up_through_the_stack() {
        // Thrown down onto a stack of five: the pulse goes down a packet a phase, reflects off the
        // boundary, cancels against the weight coming down, and what's left kicks the top one up.
        // Water carries more of it back than sand.
        let mut peaks = Vec::new();
        for mass in [WATER, SAND] {
            for v in [1.0, 4.0, 8.0] {
                let mut at = stack(5, mass);
                at.push((5.0, v, mass));
                let mut c = Column::made(20.0, &at);
                run(&mut c, 4); // lands on the stack
                peaks.push((mass, v, peak(&mut c, 5, 60) - 11.0 * RADIUS));
            }
        }
        println!("top packet's rise above rest (mass, throw, rise): {peaks:?}");
        assert!(peaks[0].2 < 0.01, "a gentle throw is absorbed");
        assert!(peaks[2].2 > peaks[5].2, "water rebounds higher than sand");
        assert!(peaks[2].2 > 1.0, "a hard throw on water comes back up");
    }

    #[test]
    fn evaluate_toy_strip_cradle_passes_a_throw_through_the_row() {
        let mut at: Vec<(f32, f32)> = (0..5).map(|k| (8.0 + 2.0 * RADIUS * k as f32, 0.0)).collect();
        at.push((11.5, 2.0));
        let mut c = Column::strip(20.0, &at);
        let start = c.held();
        run(&mut c, 60);
        let h: Vec<f32> = c.packets.iter().map(|p| p.height).collect();
        println!("cradle after 60 phases: {h:?}");
        assert!(h[0] < 8.0 - 0.2, "the far end flies off");
        assert!((h[5] - 10.5).abs() < 1e-3, "the thrown one stops where it struck");
        assert!(c.books(start).abs() < 1e-3);
    }
}
