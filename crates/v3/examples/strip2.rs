//! Writes v03.02 node colours as PPM frames: `cargo run -p v3 --release --example strip2 -- LEVEL CONVERT COLLIDE`.
use v3::hosted::Rules;
use v3::play::{PlayField, count, world};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let level = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let convert = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1 << 13);
    let collide = a.get(3).map(|s| s == "1").unwrap_or(true);
    let (w, h) = (200u32, 120u32);
    let mut world = world(PlayField::Basic, w, h, count(level, (w * h) as usize), 3);
    world.rules = Rules { convert, collide };
    let mut done = 0;
    for at in [0, 50, 200, 600, 1500] {
        while done < at {
            world.pass();
            done += 1;
        }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for c in &world.colors {
            out.extend([(c >> 16) as u8, (c >> 8) as u8, *c as u8]);
        }
        std::fs::create_dir_all("/tmp/shots").unwrap();
        std::fs::write(format!("/tmp/shots/strip2-{at}.ppm"), out).unwrap();
    }
}
