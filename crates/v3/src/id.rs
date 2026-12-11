//! Everything has a UUID and a derived pronounceable ID.

/// What kind of entity an [`Id`] names; part of what the UUID is derived from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Node,
    Particle,
    Field,
}

/// An entity's identity: a 128-bit UUID, from which a short pronounceable name is derived.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u128);

const CONSONANTS: &[u8] = b"bdfgklmnprstvz";
const VOWELS: &[u8] = b"aeiou";

impl Id {
    /// The `index`th entity of `kind` in a sim made from `seed`: the same inputs, the same ID.
    pub fn new(kind: Kind, index: u32, seed: u64) -> Id {
        let k = kind as u64 + 1;
        let hi = splitmix(seed ^ splitmix(k << 32 | index as u64));
        let lo = splitmix(hi ^ splitmix(index as u64) ^ k);
        // Shaped like a version 4 UUID: version nibble 4, variant bits 10.
        let raw = (hi as u128) << 64 | lo as u128;
        let raw = raw & !(0xf << 76) | 0x4 << 76;
        Id(raw & !(0x3 << 62) | 0x2 << 62)
    }

    /// The UUID, written the usual way: 8-4-4-4-12 hex digits.
    pub fn uuid(self) -> String {
        let h = format!("{:032x}", self.0);
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }

    /// The pronounceable ID: three syllables derived from the UUID, e.g. "Talomi".
    pub fn name(self) -> String {
        let mut bits = (self.0 >> 64) as u64 ^ self.0 as u64;
        let mut name = String::new();
        for i in 0..3 {
            let c = CONSONANTS[(bits % CONSONANTS.len() as u64) as usize];
            bits /= CONSONANTS.len() as u64;
            let v = VOWELS[(bits % VOWELS.len() as u64) as usize];
            bits /= VOWELS.len() as u64;
            name.push(if i == 0 { c.to_ascii_uppercase() } else { c } as char);
            name.push(v as char);
        }
        name
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
