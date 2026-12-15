//! Colours and how they meet: the palette's cycle, a node's mix field (how many of each colour's
//! packets hold it in their locale), and the rules for meetings between colours.

/// The colour of a node with no local packets.
pub const EMPTY: u32 = 0x161a22;

/// The packet colours, in their cycle: each is taken over by the next (the last by the first).
pub const PALETTE: [u32; 5] = [0xe8a23a, 0xa5c45a, 0x4fb3a9, 0x8f7ad8, 0xd9546a];

/// Bits per colour in a node's mix: each count stops at 63.
const MIX_BITS: u32 = 6;

/// The physics of meetings between colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Odds (out of 65536) that a packet surrounded by the next colour takes it, each step;
    /// scaled by that colour's share of the next colour and its own around it.
    pub convert: u32,
    /// Whether packets turn away from other colours.
    pub collide: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { convert: 1 << 14, collide: true }
    }
}

/// How many of colour `c` a mix counts.
pub fn mixed(mix: u32, c: usize) -> u32 {
    (mix >> (c as u32 * MIX_BITS)) & ((1 << MIX_BITS) - 1)
}

/// A mix with one more of colour `c` (stopping at 63).
pub fn mix_add(mix: u32, c: usize) -> u32 {
    if mixed(mix, c) < (1 << MIX_BITS) - 1 { mix + (1 << (c as u32 * MIX_BITS)) } else { mix }
}

/// Where a colour sits in the cycle; none for a colour outside it.
pub fn hue(color: u32) -> Option<usize> {
    PALETTE.iter().position(|&c| c == color)
}

/// A colour pick: a node's random draw for the packet at `offset` within neighbour `source`'s
/// set (0 is the node itself), at its phase. The highest wins.
pub fn key(node: u32, phase: u32, source: u32, offset: u32) -> u32 {
    let h = crate::render::hash;
    h(h(node ^ h(phase)) ^ (source << 24 | offset)) | 1
}
