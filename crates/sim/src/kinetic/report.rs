//! The report: a few scenes run to a standstill, each summed into numbers (how water levels, how sand
//! heaps and sinks, when motion stops) and the energy ledger by cause. Each run writes its numbers to
//! `target/measure/kinetic.tsv` and prints how far each moved from the last run's. Nothing here
//! fails but the books: energy no cause accounts for is an invariant, and asserts.
//!
//! `cargo test -p sim report -- --nocapture 2>&1 | grep report`

use super::{Ledger, World};
use crate::Material;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Numbers by name, in the order they were noted.
#[derive(Default)]
struct Stats(Vec<(String, f64)>);

impl Stats {
    fn note(&mut self, scene: &str, name: &str, v: impl Into<f64>) {
        self.0.push((format!("{scene}.{name}"), v.into()));
    }

    fn ledger(&mut self, scene: &str, w: &World) {
        let l: Ledger = w.ledger;
        for (name, v) in [
            ("energy.height_to_motion", l.gravity),
            ("energy.spawned", l.spawned),
            ("energy.brush", l.brush),
            ("energy.shortfall", l.shortfall),
            ("heat.drag", l.drag),
            ("heat.limit", l.limit),
            ("heat.impact", l.impact),
            ("heat.displaced", l.displaced),
            ("refused.trimmed", l.trimmed),
            ("energy.total", w.energy() as i64),
            ("energy.height", w.potential() as i64),
            ("energy.motion", (w.energy() - w.free_energy() - w.potential()) as i64),
            ("energy.heat", w.free_energy() as i64),
        ] {
            self.note(scene, name, v as f64);
        }
        assert_eq!(w.unexplained(), 0, "{scene}: energy no cause accounts for; ledger {l:?}");
    }
}

/// Runs `phases`, pouring `m` at (`x`, 0) every `every` phases until `until`. Returns the last phase
/// in which anything moved.
fn pour(w: &mut World, m: Material, x: i32, every: u32, until: u32, phases: u32) -> u32 {
    let mut still_from = 0;
    for p in 0..phases {
        if p % every == 0 && p < until {
            w.paint(x, 0, m);
        }
        let moves = w.moves;
        w.step();
        if w.moves != moves {
            still_from = p + 1;
        }
    }
    still_from
}

/// The top row holding `m` in column `x` (the height where it has none).
fn top(w: &World, m: Material, x: i32) -> i32 {
    (0..w.height()).find(|&y| w.material(x, y) == m).unwrap_or(w.height())
}

fn cells(w: &World) -> impl Iterator<Item = (i32, i32)> + '_ {
    (0..w.height()).flat_map(move |y| (0..w.width()).map(move |x| (x, y)))
}

/// The surface of `m` over columns `xs`: its spread in rows (highest less lowest) and its standard
/// deviation.
fn surface(w: &World, m: Material, xs: std::ops::Range<i32>) -> (i32, f64) {
    let tops: Vec<f64> = xs.map(|x| top(w, m, x) as f64).collect();
    let n = tops.len() as f64;
    let mean = tops.iter().sum::<f64>() / n;
    let sd = (tops.iter().map(|t| (t - mean).powi(2)).sum::<f64>() / n).sqrt();
    let (lo, hi) = tops.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
    ((hi - lo) as i32, sd)
}

fn scenes() -> Stats {
    let mut s = Stats::default();

    // Water poured into an empty box should level.
    let mut w = World::new(40, 20);
    let still = pour(&mut w, Material::Water, 20, 8, 800, 2000);
    let (spread, sd) = surface(&w, Material::Water, 8..33);
    s.note("water_pour", "surface_spread_rows", spread);
    s.note("water_pour", "surface_sd_rows", sd);
    s.note("water_pour", "still_from_phase", still);
    s.ledger("water_pour", &w);

    // Sand poured into an empty box should heap.
    let mut w = World::new(40, 20);
    let still = pour(&mut w, Material::Sand, 20, 8, 800, 2000);
    s.note("sand_pour", "heap_rise_rows", top(&w, Material::Sand, 6) - top(&w, Material::Sand, 20));
    s.note("sand_pour", "still_from_phase", still);
    s.ledger("sand_pour", &w);

    // Sand poured onto a pool should push in, and the water up.
    let mut w = World::new(24, 16);
    for (x, y) in cells(&World::new(24, 16)).filter(|&(_, y)| y >= 10) {
        w.paint(x, y, Material::Water);
    }
    let still = pour(&mut w, Material::Sand, 12, 8, 240, 2000);
    let sand_in = cells(&w).filter(|&(x, y)| y >= 10 && w.material(x, y) == Material::Sand).count();
    let water_up = cells(&w).filter(|&(x, y)| y < 10 && w.material(x, y) == Material::Water).count();
    s.note("sand_into_pool", "sand_below_surface", sand_in as f64);
    s.note("sand_into_pool", "water_above_surface", water_up as f64);
    s.note("sand_into_pool", "still_from_phase", still);
    s.ledger("sand_into_pool", &w);
    s
}

#[test]
fn report_kinetic_scenes() {
    let s = scenes();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/measure/kinetic.tsv");
    let before: BTreeMap<String, f64> = std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t').and_then(|(k, v)| Some((k.to_string(), v.parse().ok()?))))
        .collect();
    let mut file = String::new();
    for (name, v) in &s.0 {
        let was = match before.get(name) {
            Some(b) if b == v => String::new(),
            Some(b) => format!("  (was {b:.2}, {:+.2})", v - b),
            None => "  (new)".to_string(),
        };
        eprintln!("report {name} {v:.2}{was}");
        writeln!(file, "{name}\t{v}").unwrap();
    }
    let _ = std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap());
    let _ = std::fs::write(path, file);
}

/// A trace of sand poured onto a pool, every 40 phases: where the grains' push goes.
/// `cargo test -p sim trace_sand_into_pool -- --ignored --nocapture 2>&1 | grep trace`
#[test]
#[ignore]
fn trace_sand_into_pool() {
    use crate::Dir;
    let mut w = World::new(24, 16);
    if let Ok(g) = std::env::var("G") {
        w.physics.gravity = g.parse().unwrap();
    }
    for (x, y) in cells(&World::new(24, 16)).filter(|&(_, y)| y >= 10) {
        w.paint(x, y, Material::Water);
    }
    let up = |s: &super::State| {
        let h = s.velocity.heading as u32;
        let hs = super::velocity::HEADINGS;
        s.velocity.momentum > 0 && (h < hs / 4 || h > 3 * hs / 4)
    };
    for p in 0..4000u32 {
        if p % 8 == 0 && p < 240 {
            w.paint(12, 0, Material::Sand);
        }
        w.step();
        if p % 200 == 199 {
            let (mut wke, mut wmoving, mut wup, mut surf_up, mut committed, mut sand_ke, mut sand_moving) =
                (0u64, 0, 0, 0, 0, 0u64, 0);
            let (mut surf_n, mut surf_ke, mut surf_max) = (0u32, 0u64, 0u8);
            for (x, y) in cells(&w) {
                let s = w.cell(x, y);
                let ke = w.physics.kinetic(s.material, s.velocity) as u64;
                match s.material {
                    Material::Water => {
                        wke += ke;
                        wmoving += (s.velocity.momentum > 0) as u32;
                        wup += up(&s) as u32;
                        committed += s.proposal.is_some() as u32;
                        // surface water: something with room above it
                        let above = [Dir::Up, Dir::UpLeft, Dir::UpRight].iter().any(|&d| {
                            let (nx, ny) = crate::lattice::neighbor(x, y, d);
                            w.in_bounds(nx, ny) && w.physics.has_capacity(w.material(nx, ny))
                        });
                        surf_up += (above && up(&s)) as u32;
                        if above {
                            surf_n += 1;
                            surf_ke += ke;
                            surf_max = surf_max.max(s.velocity.momentum);
                        }
                    }
                    Material::Sand => {
                        sand_ke += ke;
                        sand_moving += (s.velocity.momentum > 0) as u32;
                    }
                    _ => {}
                }
            }
            let sand_in = cells(&w).filter(|&(x, y)| y >= 10 && w.material(x, y) == Material::Sand).count();
            let water_up = cells(&w).filter(|&(x, y)| y < 10 && w.material(x, y) == Material::Water).count();
            eprintln!(
                "trace p{:4} sand_in {sand_in:2} water_up {water_up:2} | water ke {wke:6} moving {wmoving:3} heading_up {wup:3} surface_up {surf_up:2} committed {committed:3} | sand ke {sand_ke:6} moving {sand_moving:2} | surface {surf_n} ke {surf_ke} max p {surf_max} | heat {}",
                p + 1,
                w.free_energy()
            );
            if let Ok(dir) = std::env::var("DUMP") {
                let mut out = String::new();
                for (x, y) in cells(&w) {
                    let c = w.cell(x, y);
                    writeln!(
                        out,
                        "{x}	{y}	{:?}	{}	{}	{}	{}",
                        c.material,
                        c.velocity.momentum,
                        c.velocity.heading,
                        w.physics.kinetic(c.material, c.velocity),
                        c.energy
                    )
                    .unwrap();
                }
                std::fs::write(format!("{dir}/p{:04}.tsv", p + 1), out).unwrap();
            }
            if [79, 119, 159, 239].contains(&p) {
                eprint!(
                    "{}",
                    ascii_of(&w)
                        .lines()
                        .skip(5)
                        .map(|l| format!(
                            "{l}
"
                        ))
                        .collect::<String>()
                );
            }
        }
    }
    eprintln!("trace final\n{}", ascii_of(&w));
}

fn ascii_of(w: &World) -> String {
    (0..w.height())
        .map(|y| {
            let row: String = (0..w.width())
                .map(|x| match w.material(x, y) {
                    Material::Vacuum => ' ',
                    Material::Air => '.',
                    Material::Water => '~',
                    Material::Sand => '#',
                    _ => '@',
                })
                .collect();
            format!("trace |{row}|\n")
        })
        .collect()
}
