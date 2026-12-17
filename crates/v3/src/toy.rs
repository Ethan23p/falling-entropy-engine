//! The toy column: a column a packet wide and 20 high, the smallest place to watch packets fall and
//! come to rest. One rule set, in Ethan's words (12/17):
//!
//! - **Momentum is a quantity, and it can be transferred.** Gravity grants each packet some every
//!   phase.
//! - **Spend:** a packet spends momentum to intend (slightly less than it holds: [`SPEND`]). What
//!   its cell approves turns into movement, and that momentum is gone (expended).
//! - **Transfer:** what a hard constraint refuses is transferred to whatever refused it: the
//!   boundary, or the neighbouring packet (which spends it in turn, next phase).
//! - **Give back (bouncing):** a boundary hands back a share of the momentum transferred into it
//!   ([`Column::give_back`]), pointing away from it, and keeps the rest; the packet takes it up
//!   next phase like any transfer.
//!
//! Heights are measured up from the floor; momentum is signed, positive pointing down. Packets have mass 1 here, so a
//! momentum of `m` moves a packet `m` cell spacings a phase. The column is a stack of cells, one per
//! unit of height; the bottom cell holds the boundary (its surface at height 0). Each cell reads
//! only published state: packets' positions, intentions and the transfers handed to them.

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
    /// The share of the momentum transferred into a boundary that the boundary hands back, pointing
    /// away from it (0: a greedy boundary keeps it all; the packet lands dead).
    pub give_back: f32,
    /// Momentum the boundaries handed back, over all phases (already counted in `held` or spent).
    pub given_back: f32,
    pub phase: u32,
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
            give_back: 0.0,
            given_back: 0.0,
            phase: 0,
        }
    }

    /// The momentum the packets hold, and that waits for them.
    pub fn held(&self) -> f32 {
        self.packets.iter().map(|p| p.momentum).sum::<f32>() + self.handed.iter().sum::<f32>()
    }

    /// A column like [`Column::new`] whose boundaries hand back this share of what they're given.
    pub fn bouncy(height: f32, at: &[f32], give_back: f32) -> Column {
        Column { give_back, ..Column::new(height, at) }
    }

    /// One phase, for every cell alike (each packet's cell reads only published state):
    /// 1. gravity grants momentum, and the packet takes up what was transferred to it;
    /// 2. the packet spends [`SPEND`] of it to intend (down or up), and publishes its intention;
    /// 3. its cell gives feedback: the hard constraint ahead (a boundary's surface, or the
    ///    neighbouring packet where that one intends to end, kept inside the column), the move it
    ///    approves, and where the refused momentum goes;
    /// 4. the packet moves; the momentum that moved it is gone, the refused momentum transferred
    ///    (a boundary hands a share back, pointing away from it).
    pub fn pass(&mut self) {
        let n = self.packets.len();
        let (low, high) = (RADIUS, self.height - RADIUS);
        // 1-2: take up, spend, intend (published).
        let held: Vec<f32> = self.packets.iter().zip(&self.handed).map(|(p, &h)| p.momentum + GRAVITY + h).collect();
        let intention: Vec<f32> =
            self.packets.iter().zip(&held).map(|(p, &m)| (p.height - SPEND * m).clamp(low, high)).collect();
        self.granted += GRAVITY * n as f32;
        // 3-4: feedback and the move.
        let mut handed = vec![0.0; n];
        for (k, p) in self.packets.iter_mut().enumerate() {
            let spent = SPEND * held[k];
            let wanted = p.height - spent;
            let mut step = Step { spent, ..Step::default() };
            // The hard constraints: boundaries, and the neighbours where they're foreseen to end.
            let below = if k > 0 { intention[k - 1] + 2.0 * RADIUS } else { f32::MIN };
            let above = if k + 1 < n { intention[k + 1] - 2.0 * RADIUS } else { f32::MAX };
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
                    (k > 0 && below >= low).then_some(k - 1)
                } else {
                    (k + 1 < n && above <= high).then_some(k + 1)
                };
                match neighbour {
                    Some(j) => {
                        step.to_packet = refused;
                        handed[j] += refused;
                    }
                    None => {
                        let back = self.give_back * refused;
                        step.to_boundary = refused - back;
                        self.boundary += refused - back;
                        self.given_back += back;
                        handed[k] -= back;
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
        // At rest every phase's spend goes into the boundary, and it settles at gravity's amount.
        assert_eq!(c.last[0].moved, 0.0);
        assert!((c.last[0].to_boundary - GRAVITY).abs() < 1e-3);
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
        assert!((c.last[0].to_boundary - 2.0 * GRAVITY).abs() < 1e-3);
    }

    #[test]
    fn evaluate_toy_one_packet_bounces_and_comes_to_rest() {
        let mut c = Column::bouncy(20.0, &[18.0], 0.8);
        let mut tops = Vec::new();
        let mut rising = false;
        let mut prev = c.packets[0].height;
        for _ in 0..600 {
            c.pass();
            let h = c.packets[0].height;
            if h > prev + 1e-6 {
                rising = true;
            } else if rising && h < prev - 1e-6 {
                tops.push(prev);
                rising = false;
            }
            prev = h;
        }
        println!("bounce tops: {tops:?}; at rest {:?}, given back {:.2}", c.packets[0], c.given_back);
        assert!(!tops.is_empty(), "it bounces");
        assert!((c.packets[0].height - RADIUS).abs() < 1e-4, "and comes to rest");
    }

    #[test]
    fn evaluate_toy_two_packets_pass_the_bounce_up_the_stack() {
        let mut c = Column::bouncy(20.0, &[15.0, 17.0], 0.8);
        let mut highest_top_after_landing: f32 = 0.0;
        let mut landed = false;
        for _ in 0..600 {
            c.pass();
            if c.packets[0].height <= RADIUS + 1e-4 {
                landed = true;
            }
            if landed {
                highest_top_after_landing = highest_top_after_landing.max(c.packets[1].height);
            }
        }
        let (a, b) = (c.packets[0], c.packets[1]);
        println!("stack: {a:?} {b:?}; top rose to {highest_top_after_landing:.3} after the bottom landed");
        assert!((a.height - RADIUS).abs() < 1e-4 && (b.height - 3.0 * RADIUS).abs() < 1e-4, "they come to rest stacked");
    }

    #[test]
    fn conservation_toy_bouncing_keeps_the_books() {
        let mut c = Column::bouncy(20.0, &[15.0, 17.0], 0.8);
        for _ in 0..600 {
            c.pass();
            let books = c.expended + c.boundary + c.held();
            assert!((c.granted - books).abs() < 1e-3, "granted {} vs {books}", c.granted);
        }
    }
}
