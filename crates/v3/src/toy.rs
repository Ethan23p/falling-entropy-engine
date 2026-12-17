//! The toy column: a column a packet wide and 20 high, the smallest place to watch packets fall and
//! come to rest. One rule set, in Ethan's words (12/17):
//!
//! - **Momentum is a quantity, and it can be transferred.** Gravity grants each packet some every
//!   phase.
//! - **Spend:** a packet spends momentum to intend (slightly less than it holds: [`SPEND`]). What
//!   its cell approves turns into movement, and that momentum is gone (expended).
//! - **Transfer:** what a hard constraint refuses is transferred to whatever refused it: the
//!   boundary, or the packet beneath (which spends it in turn, next phase).
//!
//! Heights are measured up from the floor; momentum points down. Packets have mass 1 here, so a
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
            phase: 0,
        }
    }

    /// The momentum the packets hold, and that waits for them.
    pub fn held(&self) -> f32 {
        self.packets.iter().map(|p| p.momentum).sum::<f32>() + self.handed.iter().sum::<f32>()
    }

    /// One phase, for every cell alike (each packet's cell reads only published state):
    /// 1. gravity grants momentum, and the packet takes up what was transferred to it;
    /// 2. the packet spends [`SPEND`] of it to intend down, and publishes its intention;
    /// 3. its cell gives feedback: the hard constraint below (the boundary's surface, or the packet
    ///    beneath where that one intends to end, held up by the boundary), the move it approves,
    ///    and where the refused momentum goes;
    /// 4. the packet moves; the momentum that moved it is gone, the refused momentum transferred.
    pub fn pass(&mut self) {
        // 1-2: take up, spend, intend (published).
        let held: Vec<f32> = self.packets.iter().zip(&self.handed).map(|(p, &h)| p.momentum + GRAVITY + h).collect();
        let intention: Vec<f32> = self.packets.iter().zip(&held).map(|(p, &m)| p.height - SPEND * m).collect();
        self.granted += GRAVITY * self.packets.len() as f32;
        // 3-4: feedback and the move.
        let mut handed = vec![0.0; self.packets.len()];
        for (k, p) in self.packets.iter_mut().enumerate() {
            let spent = SPEND * held[k];
            let floor = RADIUS;
            // Where the packet beneath ends, as far as can be foreseen: its intention, held up by
            // the boundary.
            let beneath = if k > 0 { intention[k - 1].max(RADIUS) + 2.0 * RADIUS } else { f32::MIN };
            let at = intention[k].max(floor).max(beneath).min(p.height);
            let moved = p.height - at;
            let refused = spent - moved;
            let mut step = Step { spent, moved, ..Step::default() };
            if refused > 1e-9 {
                if k > 0 && beneath >= floor {
                    step.to_packet = refused;
                    handed[k - 1] += refused;
                } else {
                    step.to_boundary = refused;
                    self.boundary += refused;
                }
            }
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
}
