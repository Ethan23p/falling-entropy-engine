//! The toy column: a column a packet wide and 20 high, the smallest place to watch packets fall and
//! come to rest. One rule set, in Ethan's words (12/17):
//!
//! - **Momentum is a quantity, and it can be transferred.** Gravity grants each packet some every
//!   phase.
//! - **Spend:** a packet spends momentum to intend (slightly less than it holds: [`SPEND`]). What
//!   its cell approves turns into movement, and that momentum is gone (expended).
//! - **Reflect:** what a boundary's hard constraint refuses comes back to the packet reflected:
//!   the same amount, pointing away from the boundary, taken up next phase. So the physics is
//!   sharp: momentum equal to gravity's goes down and comes back up equally (rest), more than
//!   gravity's comes back as a bounce. The boundary takes the change (twice what it refused).
//! - **Transfer:** what a neighbouring packet's hard constraint refuses is transferred to that
//!   packet, which spends it in turn next phase (equal masses hand their momentum over).
//!
//! Heights are measured up from the floor; momentum is signed, positive pointing down. Packets have mass 1 here, so a
//! momentum of `m` moves a packet `m` cell spacings a phase. The column is a stack of cells, one per
//! unit of height; the bottom cell holds the boundary (its surface at height 0). Each cell reads
//! only published state: packets' positions, intentions and the transfers handed to them.
//!
//! **The strip:** the same line laid on its side ([`Column::strip`]): packets in a row between two
//! walls, gravity across the row (held by the floor, so it adds nothing along it), and sideways
//! pushes instead: a throw (starting momentum) or a steady push each phase ([`Column::push`]).
//! There "height" is the distance from the left wall, and positive momentum points left.

/// One phase of gravity's grant of momentum.
pub const GRAVITY: f32 = 0.12;
/// The share of its momentum a packet spends to intend each phase; it keeps the rest.
pub const SPEND: f32 = 0.9;
/// A packet's radius: two packets touch at twice this.
pub const RADIUS: f32 = 0.25;

/// A packet in the column: its height (of its centre) and the momentum it holds (downward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    pub height: f32,
    pub momentum: f32,
}

/// What a phase did to one packet, published by the cell holding it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// Momentum it spent to intend.
    pub spent: f32,
    /// Of that, how much turned into movement (gone).
    pub moved: f32,
    /// Of that, how much a hard constraint refused, transferred to the boundary.
    pub to_boundary: f32,
    /// Of that, how much a hard constraint refused, transferred to the packet beneath.
    pub to_packet: f32,
}

/// The column: its packets (bottom first) and the momentum the boundary has taken in.
#[derive(Clone, Debug)]
pub struct Column {
    pub height: f32,
    pub packets: Vec<Packet>,
    /// Momentum transferred into packets last phase, waiting to be taken up (by packet index).
    pub handed: Vec<f32>,
    /// What each packet did last phase.
    pub last: Vec<Step>,
    /// The books, over all phases: momentum granted by gravity, expended in movement, taken by the
    /// boundary. What the packets hold (and is waiting for them) makes up the rest.
    pub granted: f32,
    pub expended: f32,
    pub boundary: f32,
    /// Momentum the boundaries reflected back, over all phases (already counted in `held` or spent).
    pub reflected: f32,
    pub phase: u32,
    /// Gravity's grant each phase, along the line (0 on a strip).
    pub gravity: f32,
    /// A steady push on each packet each phase, along the line (positive: down, or left).
    pub push: Vec<f32>,
}

impl Column {
    /// A column `height` high with packets at rest (no momentum) at these heights.
    pub fn new(height: f32, at: &[f32]) -> Column {
        let mut packets: Vec<Packet> = at.iter().map(|&h| Packet { height: h, momentum: 0.0 }).collect();
        packets.sort_by(|a, b| a.height.total_cmp(&b.height));
        let n = packets.len();
        Column {
            height,
            packets,
            handed: vec![0.0; n],
            last: vec![Step::default(); n],
            granted: 0.0,
            expended: 0.0,
            boundary: 0.0,
            reflected: 0.0,
            phase: 0,
            gravity: GRAVITY,
            push: vec![0.0; n],
        }
    }

    /// The momentum the packets hold, and that waits for them.
    pub fn held(&self) -> f32 {
        self.packets.iter().map(|p| p.momentum).sum::<f32>() + self.handed.iter().sum::<f32>()
    }

    /// A column like [`Column::new`] whose packets start with these momenta (thrown; positive is
    /// down).
    pub fn thrown(height: f32, at: &[(f32, f32)]) -> Column {
        let mut c = Column::new(height, &at.iter().map(|a| a.0).collect::<Vec<_>>());
        let mut at = at.to_vec();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (p, a) in c.packets.iter_mut().zip(at) {
            p.momentum = a.1;
        }
        c
    }

    /// A strip `length` long: packets in a row between two walls with these positions and starting
    /// momenta (thrown; positive is left), and no gravity along it.
    pub fn strip(length: f32, at: &[(f32, f32)]) -> Column {
        Column { gravity: 0.0, ..Column::thrown(length, at) }
    }

    /// One phase, for every cell alike (each packet's cell reads only published state):
    /// 1. gravity grants momentum, and the packet takes up what was transferred to it;
    /// 2. the packet spends [`SPEND`] of it to intend (down or up), and publishes its intention;
    /// 3. its cell gives feedback: the hard constraint ahead (a boundary's surface, or the
    ///    neighbouring packet where that one intends to end, kept inside the column), the move it
    ///    approves, and where the refused momentum goes;
    /// 4. the packet moves; the momentum that moved it is gone; the refused momentum comes back
    ///    reflected from a boundary, or is transferred to the neighbouring packet.
    pub fn pass(&mut self) {
        let n = self.packets.len();
        let (low, high) = (RADIUS, self.height - RADIUS);
        // 1-2: take up, spend, intend (published).
        let held: Vec<f32> =
            self.packets.iter().zip(&self.handed).map(|(p, &h)| p.momentum + self.gravity + h).collect();
        let held: Vec<f32> = held.iter().zip(&self.push).map(|(m, f)| m + f).collect();
        let intention: Vec<f32> =
            self.packets.iter().zip(&held).map(|(p, &m)| (p.height - SPEND * m).clamp(low, high)).collect();
        // Where each packet is foreseen to end, read from published state: its intention, held by
        // where its own neighbour is now (a packet can't end inside the one it's moving toward).
        let foreseen_down: Vec<f32> = (0..n)
            .map(|k| intention[k].max(if k > 0 { self.packets[k - 1].height + 2.0 * RADIUS } else { low }))
            .collect();
        let foreseen_up: Vec<f32> = (0..n)
            .map(|k| intention[k].min(if k + 1 < n { self.packets[k + 1].height - 2.0 * RADIUS } else { high }))
            .collect();
        self.granted += self.gravity * n as f32 + self.push.iter().sum::<f32>();
        // 3-4: feedback and the move.
        let mut handed = vec![0.0; n];
        for (k, p) in self.packets.iter_mut().enumerate() {
            let spent = SPEND * held[k];
            let wanted = p.height - spent;
            let mut step = Step { spent, ..Step::default() };
            // The hard constraints: boundaries, and the neighbours where they're foreseen to end.
            let below = if k > 0 { foreseen_down[k - 1] + 2.0 * RADIUS } else { f32::MIN };
            let above = if k + 1 < n { foreseen_up[k + 1] - 2.0 * RADIUS } else { f32::MAX };
            // Moving down, only what's below holds it; moving up, only what's above.
            let at = if spent >= 0.0 {
                wanted.max(low).max(below).min(p.height)
            } else {
                wanted.min(high).min(above).max(p.height)
            };
            let moved = p.height - at;
            let refused = spent - moved;
            if refused.abs() > 1e-9 {
                // Who refused: the neighbour, if it's what holds it; else the boundary.
                let neighbour = if refused > 0.0 {
                    (k > 0 && below >= low).then(|| k - 1)
                } else {
                    (k + 1 < n && above <= high).then(|| k + 1)
                };
                match neighbour {
                    Some(j) => {
                        step.to_packet = refused;
                        handed[j] += refused;
                    }
                    None => {
                        step.to_boundary = refused;
                        self.boundary += 2.0 * refused;
                        self.reflected += refused;
                        handed[k] -= refused;
                    }
                }
            }
            step.moved = moved;
            self.expended += moved;
            p.height = at;
            p.momentum = held[k] - spent;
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

    #[test]
    fn conservation_toy_momentum_is_granted_expended_transferred_or_held() {
        let mut c = Column::new(20.0, &[12.0, 14.0]);
        for _ in 0..400 {
            c.pass();
            let books = c.expended + c.boundary + c.held();
            assert!((c.granted - books).abs() < 1e-3, "granted {} vs {books}", c.granted);
        }
    }

    #[test]
    fn resolve_toy_one_packet_falls_and_rests_on_the_boundary() {
        let mut c = Column::new(20.0, &[18.0]);
        run(&mut c, 400);
        let p = c.packets[0];
        println!("one packet after 400 phases: {p:?}, last {:?}, boundary {:.2}", c.last[0], c.boundary);
        assert!((p.height - RADIUS).abs() < 1e-5);
        // At rest every phase's spend is refused and reflected; the boundary takes gravity's amount.
        assert_eq!(c.last[0].moved, 0.0);
        assert!((2.0 * c.last[0].to_boundary - GRAVITY).abs() < 1e-3);
    }

    #[test]
    fn resolve_toy_a_second_packet_stacks_on_the_first() {
        let mut c = Column::new(20.0, &[15.0, 17.0]);
        run(&mut c, 400);
        let (a, b) = (c.packets[0], c.packets[1]);
        println!("stack after 400 phases: {a:?} {b:?}, last {:?}, boundary {:.2}", c.last, c.boundary);
        assert!((a.height - RADIUS).abs() < 1e-5);
        assert!((b.height - 3.0 * RADIUS).abs() < 1e-5, "the top one rests touching the bottom one");
        // The top one hands its weight to the bottom one, which hands both to the boundary.
        assert!((c.last[1].to_packet - GRAVITY).abs() < 1e-3);
        assert!((2.0 * c.last[0].to_boundary - 2.0 * GRAVITY).abs() < 1e-3);
    }

    /// The heights a packet's bounces reach (where it stops rising), over these phases.
    fn bounce_tops(c: &mut Column, k: usize, phases: u32) -> Vec<f32> {
        let (mut tops, mut rising, mut prev) = (Vec::new(), false, c.packets[k].height);
        for _ in 0..phases {
            c.pass();
            let h = c.packets[k].height;
            if h > prev + 1e-6 {
                rising = true;
            } else if rising && h < prev - 1e-6 {
                tops.push(prev);
                rising = false;
            }
            prev = h;
        }
        tops
    }

    #[test]
    fn resolve_toy_five_packets_stack_and_hand_their_weight_down() {
        let mut c = Column::new(20.0, &[6.0, 8.0, 10.0, 12.0, 14.0]);
        run(&mut c, 600);
        for (k, p) in c.packets.iter().enumerate() {
            assert!((p.height - (1.0 + 2.0 * k as f32) * RADIUS).abs() < 1e-4, "packet {k} at {}", p.height);
            // Each hands down its own weight and everything above it.
            let down = if k == 0 { 2.0 * c.last[k].to_boundary } else { c.last[k].to_packet };
            assert!((down - (5 - k) as f32 * GRAVITY).abs() < 1e-3, "packet {k} hands down {down}");
        }
    }

    #[test]
    fn evaluate_toy_a_thrown_packet_bounces_and_comes_to_rest() {
        let mut c = Column::thrown(20.0, &[(2.0, 3.0)]);
        let tops = bounce_tops(&mut c, 0, 600);
        println!("bounce tops: {tops:?}; at rest {:?}, reflected {:.2}", c.packets[0], c.reflected);
        assert!(!tops.is_empty(), "it bounces");
        assert!((c.packets[0].height - RADIUS).abs() < 1e-4, "and comes to rest");
    }

    #[test]
    fn evaluate_toy_a_dropped_packet_lands_without_bouncing() {
        let mut c = Column::new(20.0, &[18.0]);
        let tops = bounce_tops(&mut c, 0, 600);
        println!("dropped: tops {tops:?}, at {:?}", c.packets[0]);
        assert!((c.packets[0].height - RADIUS).abs() < 1e-4);
    }

    #[test]
    fn evaluate_toy_a_bounce_passes_up_the_stack() {
        // A packet thrown down onto one at rest: its momentum goes down through the bottom one, comes
        // back reflected from the boundary, and kicks it back up.
        let mut c = Column::thrown(20.0, &[(RADIUS, 0.0), (2.0, 3.0)]);
        let tops = bounce_tops(&mut c, 1, 600);
        let (a, b) = (c.packets[0], c.packets[1]);
        println!("stack: {a:?} {b:?}; top's bounce tops {tops:?}");
        assert!(!tops.is_empty(), "the top one bounces off the stack");
        assert!(
            (a.height - RADIUS).abs() < 1e-4 && (b.height - 3.0 * RADIUS).abs() < 1e-4,
            "they come to rest stacked"
        );
    }

    #[test]
    fn conservation_toy_bouncing_keeps_the_books() {
        let mut c = Column::thrown(20.0, &[(4.0, 3.0), (6.0, 1.0)]);
        for _ in 0..600 {
            c.pass();
            let books = c.expended + c.boundary + c.held();
            assert!((c.granted + 4.0 - books).abs() < 1e-3, "granted {} + thrown 4 vs {books}", c.granted);
        }
    }

    fn row(n: usize, from: f32) -> Vec<(f32, f32)> {
        (0..n).map(|k| (from + 2.0 * RADIUS * k as f32, 0.0)).collect()
    }

    #[test]
    fn evaluate_toy_strip_cradle_passes_a_throw_through_the_row() {
        let mut at = row(5, 8.0);
        at.push((11.5, 2.0));
        let mut c = Column::strip(20.0, &at);
        run(&mut c, 60);
        let h: Vec<f32> = c.packets.iter().map(|p| p.height).collect();
        println!("cradle after 60 phases: {h:?}");
        assert!(h[0] < 8.0 - 0.2, "the far end flies off");
        assert!((h[5] - 10.5).abs() < 1e-3, "the thrown one stops where it struck");
        let books = c.expended + c.boundary + c.held();
        assert!((c.granted + 2.0 - books).abs() < 1e-3);
    }

    #[test]
    fn evaluate_toy_strip_steady_push_packs_the_row_against_the_wall() {
        let at: Vec<(f32, f32)> = (0..5).map(|k| (4.0 + 2.0 * k as f32, 0.0)).collect();
        let mut c = Column::strip(20.0, &at);
        c.push[4] = GRAVITY;
        run(&mut c, 600);
        for (k, p) in c.packets.iter().enumerate() {
            assert!((p.height - (1.0 + 2.0 * k as f32) * RADIUS).abs() < 1e-3, "packet {k} at {}", p.height);
        }
        assert!((2.0 * c.last[0].to_boundary - GRAVITY).abs() < 1e-3, "the wall takes the push");
    }
}
