//! Render (view): a passive observer. Each node, as it updates, accumulates colours: it takes the
//! colour of one of the packets it holds, picked at random ([`crate::packet::World::winner`]), or
//! [`crate::colour::EMPTY`] without any. Display shows every node's colour.

/// PCG's output hash: 32 bits in, 32 well-mixed bits out. The universe's only source of
/// randomness, always over position, phase and salt.
pub fn hash(x: u32) -> u32 {
    let s = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}
