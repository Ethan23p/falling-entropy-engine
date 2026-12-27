//! Packets that overlap, by their positions alone. It is for whoever looks from outside, as `map` is:
//! no cell uses it.

use crate::{Packet, Pos, Universe};
use std::collections::HashMap;
use std::fmt;

/// Two packets nearer to each other than they should be, positioned on the play field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overlap {
    pub phase: u32,
    pub packets: [Packet; 2],
    pub distance: f32,
}

impl fmt::Display for Overlap {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b] = self.packets;
        let (x, y) = (a.position.x, a.position.y);
        write!(f, "phase {}: {} and {} are {:.2} apart at {x:.1}, {y:.1}", self.phase, a.mass, b.mass, self.distance)
    }
}

/// Every two packets nearer than `apart`. Positions fall into squares that wide, so that a packet is
/// only compared with those in its own square and the ones around it.
pub fn overlaps(packets: impl IntoIterator<Item = Packet>, apart: f32) -> Vec<Overlap> {
    let square = |p: Pos| ((p.x / apart).floor() as i32, (p.y / apart).floor() as i32);
    let mut seen: HashMap<(i32, i32), Vec<Packet>> = HashMap::new();
    let mut all = Vec::new();
    for p in packets {
        let (x, y) = square(p.position);
        for near in (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))) {
            for q in seen.get(&near).into_iter().flatten() {
                let distance = p.position.distance(q.position);
                if distance < apart {
                    all.push(Overlap { phase: p.phase, packets: [*q, p], distance });
                }
            }
        }
        seen.entry((x, y)).or_default().push(p);
    }
    all
}

impl Universe {
    /// Stops the program if any two packets are nearer than `apart`, and says which.
    pub fn assert_apart(&self, apart: f32) {
        let all = overlaps(self.packets(), apart);
        let lines: Vec<String> = all.iter().map(Overlap::to_string).collect();
        assert!(all.is_empty(), "packets overlap\n{}", lines.join("\n"));
    }
}
