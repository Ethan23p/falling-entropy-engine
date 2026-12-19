//! Scenes as text: a play field's lattice, physics and packets, written out so a scene can be saved
//! on the device (beside the config's profiles, in the engine's storage), copied to the clipboard,
//! and pasted or loaded back.
//!
//! ```text
//! falling-entropy-engine scene
//! name My pile
//! physics columns=36 rows=22 gravity=0.12 burn=0.1 ...
//! packet 2 10.5 3.25 0 0.12 e0a030
//! ```

use engine::tune::storage;
use v3::Pos;
use v3::grid::{Grid, Packet, Physics};

const HEADER: &str = "falling-entropy-engine scene";
/// Where saved scenes live on the device.
const KEY: &str = "sand-scenes";
/// What starts each saved scene in the store.
const SPLIT: &str = "\n=== ";

/// A play field's lattice, physics and packets, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub name: String,
    pub physics: Physics,
    pub packets: Vec<Packet>,
}

impl Snapshot {
    /// What's on the field now.
    pub fn of(name: &str, g: &Grid) -> Snapshot {
        Snapshot { name: name.to_string(), physics: g.physics, packets: g.packets() }
    }

    /// The field at the snapshot: its packets cached at rest in time (phase 0), their momentum
    /// booked as brought in.
    pub fn grid(&self) -> Grid {
        let mut g = Grid::new(self.physics);
        let packets: Vec<Packet> = self
            .packets
            .iter()
            .map(|p| Packet { energy: p.energy, ..Packet::new(p.mass, p.position, p.velocity, p.colour) })
            .collect();
        g.destroyed += g.cache(&packets).len();
        g.book_start();
        g.give_feedback();
        g
    }

    pub fn to_text(&self) -> String {
        let p = &self.physics;
        let mut out = format!(
            "{HEADER}\nname {}\nphysics columns={} rows={} gravity={} burn={} still={} still_most={} scatter={} \
             scatter_at={} disperse={} curl={} sensitivity={} rounds={} bets={} capacity={} \
             surface_keep={} equal_keep={} unequal_keep={} \
             redirect_surfaces={} redirect_exchanges={}\n",
            self.name.replace('\n', " "),
            p.columns,
            p.rows,
            p.gravity,
            p.burn,
            p.still,
            p.still_most,
            p.scatter,
            p.scatter_at,
            p.disperse,
            p.curl,
            p.sensitivity,
            p.rounds,
            p.bets,
            p.capacity,
            p.surface_keep,
            p.equal_keep,
            p.unequal_keep,
            p.redirect_surfaces as u8,
            p.redirect_exchanges as u8
        );
        for q in &self.packets {
            out += &format!(
                "packet {} {} {} {} {} {:06x}\n",
                q.mass, q.position.x, q.position.y, q.velocity.x, q.velocity.y, q.colour
            );
        }
        out
    }

    /// Reads a scene back; `None` if the text isn't one.
    pub fn from_text(text: &str) -> Option<Snapshot> {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        if lines.next()? != HEADER {
            return None;
        }
        let mut name = String::from("Pasted");
        let mut physics: Option<Physics> = None;
        let mut packets = Vec::new();
        for line in lines {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            match word {
                "name" => name = rest.to_string(),
                "physics" => {
                    let get = |key: &str| {
                        rest.split_whitespace()
                            .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')?.parse::<f32>().ok())
                    };
                    let (columns, rows) = (get("columns")? as u32, get("rows")? as u32);
                    if !(2..=400).contains(&columns) || !(2..=400).contains(&rows) {
                        return None;
                    }
                    let mut p = Physics::new(columns, rows);
                    let set = |v: &mut f32, key: &str| {
                        if let Some(x) = get(key) {
                            *v = x;
                        }
                    };
                    set(&mut p.gravity, "gravity");
                    set(&mut p.burn, "burn");
                    set(&mut p.still, "still");
                    set(&mut p.still_most, "still_most");
                    set(&mut p.scatter, "scatter");
                    set(&mut p.scatter_at, "scatter_at");
                    set(&mut p.disperse, "disperse");
                    set(&mut p.curl, "curl");
                    set(&mut p.sensitivity, "sensitivity");
                    set(&mut p.surface_keep, "surface_keep");
                    set(&mut p.equal_keep, "equal_keep");
                    set(&mut p.unequal_keep, "unequal_keep");
                    p.redirect_surfaces = get("redirect_surfaces").map_or(p.redirect_surfaces, |x| x != 0.0);
                    p.redirect_exchanges = get("redirect_exchanges").map_or(p.redirect_exchanges, |x| x != 0.0);
                    p.rounds = get("rounds").map_or(p.rounds, |x| x as usize);
                    p.bets = get("bets").map_or(p.bets, |x| x as usize);
                    p.capacity = get("capacity").map_or(p.capacity, |x| x as usize);
                    physics = Some(p);
                }
                "packet" => {
                    let v: Vec<&str> = rest.split_whitespace().collect();
                    if v.len() < 6 {
                        continue;
                    }
                    let f = |k: usize| v[k].parse::<f32>().ok();
                    let (Some(mass), Some(x), Some(y), Some(vx), Some(vy)) = (f(0), f(1), f(2), f(3), f(4)) else {
                        continue;
                    };
                    let colour = u32::from_str_radix(v[5], 16).unwrap_or(0xffffff);
                    packets.push(Packet::new(mass, Pos::new(x, y), Pos::new(vx, vy), colour));
                }
                _ => {}
            }
        }
        Some(Snapshot { name, physics: physics?, packets })
    }
}

/// The scenes saved on this device, oldest first.
pub fn saved() -> Vec<Snapshot> {
    let Some(text) = storage::load(KEY) else { return Vec::new() };
    text.split(SPLIT)
        .filter_map(|block| Snapshot::from_text(block.split_once('\n').map_or(block, |(_, b)| b)))
        .collect()
}

fn store(all: &[Snapshot]) {
    let text: String = all.iter().map(|s| format!("{SPLIT}{}\n{}", s.name, s.to_text())).collect();
    storage::save(KEY, &text);
}

/// Saves `snapshot` on the device, under a fresh name ("Saved 1", "Saved 2", ...). Its name.
pub fn save(mut snapshot: Snapshot) -> String {
    let mut all = saved();
    let n = (1..).find(|n| !all.iter().any(|s| s.name == format!("Saved {n}"))).unwrap_or(1);
    snapshot.name = format!("Saved {n}");
    let name = snapshot.name.clone();
    all.push(snapshot);
    store(&all);
    name
}

/// Forgets the saved scene of that name.
pub fn forget(name: &str) {
    let all: Vec<Snapshot> = saved().into_iter().filter(|s| s.name != name).collect();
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
        let g = v3::scene::Scene::Silo.grid();
        let s = Snapshot::of("Silo", &g);
        let back = Snapshot::from_text(&s.to_text()).expect("reads back");
        assert_eq!(back.name, "Silo");
        assert_eq!(back.physics, g.physics);
        assert_eq!(back.packets.len(), s.packets.len());
        for (a, b) in back.packets.iter().zip(&s.packets) {
            assert_eq!((a.mass, a.position, a.velocity, a.colour), (b.mass, b.position, b.velocity, b.colour));
        }
        assert!(Snapshot::from_text("not a scene").is_none());
    }
}
