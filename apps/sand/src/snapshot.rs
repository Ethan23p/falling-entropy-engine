//! Scenes as text: a play field's size, constants, walls and packets, written out so a scene can be saved
//! on the device (beside the config's profiles, in the engine's storage), copied to the clipboard, and
//! pasted or loaded back.
//!
//! ```text
//! falling-entropy-engine v4 scene
//! name My pile
//! physics columns=28 rows=24 gravity=0.0033 ...
//! walls 12 13 14
//! solid 0 9 0.5 0.87 ...
//! slate 3.25 4 3.375 4 ...
//! packet 2 10.5 3.25 0 0.12
//! ```
//!
//! A solid is its edges, four numbers each: a point on it, and the way in. Slate is where each of its static
//! packets is.

use engine::tune::storage;
use v4::{Constants, Pos, Solid};

use crate::matter;
use crate::scene::{self, Start};

const HEADER: &str = "falling-entropy-engine v4 scene";
/// Where saved scenes live on the device.
const KEY: &str = "sand-scenes-v4";
/// What starts each saved scene in the store.
const SPLIT: &str = "\n=== ";

/// The constants a scene keeps, by name.
fn constants(c: &mut Constants) -> [(&'static str, &mut f32); 13] {
    [
        ("gravity", &mut c.gravity),
        ("burn", &mut c.burn),
        ("drag", &mut c.drag),
        ("friction", &mut c.friction),
        ("mass_effect", &mut c.mass_effect),
        ("dense", &mut c.dense),
        ("turn", &mut c.turn),
        ("easing", &mut c.easing),
        ("full", &mut c.full),
        ("apart", &mut c.apart),
        ("spacing", &mut c.spacing),
        ("nudge", &mut c.nudge),
        ("blur", &mut c.blur),
    ]
}

pub fn to_text(start: &Start) -> String {
    let (space, mut c) = (start.physics.space, start.physics.constants);
    let mut out = format!("{HEADER}\nname {}\n", start.name.replace('\n', " "));
    out += &format!(
        "physics columns={} rows={} transfer={} standing={} follow={}",
        space.columns, space.rows, c.transfer as u8, c.standing as u8, c.follow as u8
    );
    for (name, v) in constants(&mut c) {
        out += &format!(" {name}={v}");
    }
    out += "\nwalls";
    for i in &start.walls {
        out += &format!(" {i}");
    }
    out.push('\n');
    for s in &start.solids {
        out += "solid";
        for f in &s.edges {
            out += &format!(" {} {} {} {}", f.origin.x, f.origin.y, f.rises.x, f.rises.y);
        }
        out.push('\n');
    }
    for some in start.slate.chunks(64) {
        out += "slate";
        for p in some {
            out += &format!(" {:.3} {:.3}", p.x, p.y);
        }
        out.push('\n');
    }
    for p in &start.packets {
        let v = p.velocity();
        out += &format!("packet {} {} {} {} {}\n", p.mass, p.position.x, p.position.y, v.x, v.y);
    }
    out
}

/// Reads a scene back; `None` if the text isn't one.
pub fn from_text(text: &str) -> Option<Start> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next()? != HEADER {
        return None;
    }
    let mut name = String::from("Pasted");
    let (mut physics, mut walls, mut solids, mut packets) = (None, Vec::new(), Vec::new(), Vec::new());
    let mut slate = Vec::new();
    for line in lines {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "name" => name = rest.to_string(),
            "physics" => {
                let get = |key: &str| {
                    let value = |kv: &str| kv.strip_prefix(key)?.strip_prefix('=')?.parse::<f32>().ok();
                    rest.split_whitespace().find_map(value).filter(|v| v.is_finite())
                };
                let (columns, rows) = (get("columns")? as usize, get("rows")? as usize);
                if !(2..=200).contains(&columns) || !(2..=200).contains(&rows) {
                    return None;
                }
                physics = Some(scene::physics(columns, rows).with(|c| {
                    c.transfer = get("transfer").map_or(c.transfer, |v| v != 0.0);
                    c.standing = get("standing").map_or(c.standing, |v| v != 0.0);
                    c.follow = get("follow").map_or(c.follow, |v| v != 0.0);
                    for (name, v) in constants(c) {
                        *v = get(name).unwrap_or(*v);
                    }
                    // Saved while mass counted for friction only: green, in the middle, pays the drag it paid.
                    if let Some(heavier) = get("heavier") {
                        c.mass_effect = heavier;
                        c.drag /= 3f32.powf(heavier);
                    }
                }));
            }
            "walls" => walls = rest.split_whitespace().filter_map(|i| i.parse().ok()).collect(),
            "solid" => {
                let v: Vec<f32> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                let edge = |v: &[f32; 4]| Solid::past(Pos::new(v[0], v[1]), Pos::new(v[2], v[3])).edges;
                let edges: Vec<_> = v.as_chunks::<4>().0.iter().flat_map(edge).collect();
                if !edges.is_empty() && v.iter().all(|v| v.is_finite()) {
                    solids.push(Solid { edges });
                }
            }
            "slate" => {
                let v: Vec<f32> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                let all = v.as_chunks::<2>().0.iter().filter(|v| v.iter().all(|v| v.is_finite()));
                slate.extend(all.map(|v| Pos::new(v[0], v[1])));
            }
            "packet" => {
                let v: Vec<f32> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if let [mass, x, y, vx, vy] = v[..]
                    && mass > 0.0
                    && v.iter().all(|v| v.is_finite())
                {
                    packets.push(matter::packet(mass, Pos::new(x, y), Pos::new(vx, vy)));
                }
            }
            _ => {}
        }
    }
    let physics = physics?;
    walls.retain(|&i: &usize| i < physics.space.len());
    Some(Start { name, physics, walls, solids, slate, packets, sources: Vec::new() })
}

/// The scenes saved on this device, oldest first.
pub fn saved() -> Vec<Start> {
    let Some(text) = storage::load(KEY) else { return Vec::new() };
    text.split(SPLIT).filter_map(|block| from_text(block.split_once('\n').map_or(block, |(_, b)| b))).collect()
}

fn store(all: &[Start]) {
    let text: String = all.iter().map(|s| format!("{SPLIT}{}\n{}", s.name, to_text(s))).collect();
    storage::save(KEY, &text);
}

/// Saves `start` on the device, under a fresh name ("Saved 1", "Saved 2", ...). Its name.
pub fn save(mut start: Start) -> String {
    let mut all = saved();
    let n = (1..).find(|n| !all.iter().any(|s| s.name == format!("Saved {n}"))).unwrap_or(1);
    start.name = format!("Saved {n}");
    let name = start.name.clone();
    all.push(start);
    store(&all);
    name
}

/// Forgets the saved scene of that name.
pub fn forget(name: &str) {
    let all: Vec<Start> = saved().into_iter().filter(|s| s.name != name).collect();
    store(&all);
}

/// Puts `text` on the clipboard (on the web; natively, in a file beside the saves, and says where).
pub fn copy(text: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = std::env::temp_dir().join("falling-entropy-engine-scene.txt");
        if std::fs::write(&path, text).is_ok() {
            println!("scene copied to {}", path.display());
        }
    }
}

/// Asks for a scene's text (on the web, in a prompt to paste into; natively, from the file
/// [`copy`] writes).
pub fn paste() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()?.prompt_with_message("Paste a scene").ok().flatten()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(std::env::temp_dir().join("falling-entropy-engine-scene.txt")).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_reads_back_as_written() {
        let start = |name| scene::ALL.iter().find(|s| s.name == name).expect(name).start();
        let silo = start("Silo");
        assert_eq!(from_text(&to_text(&silo)), Some(silo));
        let slopes = start("Slopes");
        let back = from_text(&to_text(&slopes)).expect("a scene");
        let edges = |s: &Start| s.solids.iter().flat_map(|s| s.edges.clone()).collect::<Vec<_>>();
        assert_eq!(slopes.solids.len(), back.solids.len());
        for (a, b) in edges(&slopes).iter().zip(edges(&back)) {
            assert!(a.origin == b.origin && a.rises.distance(b.rises) < 1e-6, "{a:?} {b:?}");
        }
        let bowl = start("Bowl");
        let back = from_text(&to_text(&bowl)).expect("a scene");
        assert_eq!(bowl.slate.len(), back.slate.len());
        assert!(bowl.slate.iter().zip(&back.slate).all(|(a, b)| a.distance(*b) < 1e-3));
        assert!(from_text("not a scene").is_none());
    }
}
