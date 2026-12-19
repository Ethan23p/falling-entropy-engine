//! Scores one set of physics on calm (Falling, Pour) and displacement (Straw).
//! `cargo run --release -p v3 --example tune_probe -- burn=0.2,still=0.2`
use v3::grid::*;
use v3::scene::{Scene, spacing};

fn set(p: &mut Physics, spec: &str) {
    for kv in spec.split(',').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap();
        let v: f32 = v.parse().unwrap();
        match k {
            "gravity" => p.gravity = v,
            "burn" => p.burn = v,
            "still" => p.still = v,
            "still_most" => p.still_most = v,
            "scatter" => p.scatter = v,
            "disperse" => p.disperse = v,
            "surface_keep" => p.surface_keep = v,
            "equal_keep" => p.equal_keep = v,
            "unequal_keep" => p.unequal_keep = v,
            "rounds" => p.rounds = v as usize,
            _ => panic!("{k}"),
        }
    }
}

fn get(m: &[(&str, f32)], k: &str) -> f32 {
    m.iter().find(|(n, _)| *n == k).map(|x| x.1).unwrap_or(f32::NAN)
}

fn main() {
    let spec = std::env::args().nth(1).unwrap_or_default();
    let mut out = format!("{spec:<44}");
    for sc in [Scene::Falling, Scene::Pour, Scene::Drop(10), Scene::Straw] {
        let mut p = sc.physics();
        set(&mut p, &spec);
        let mut g = sc.grid_in(p);
        let mut h = Vec::new();
        let (mut speed, mut n) = (0.0f32, 0.0f32);
        let mut fly = 0.0f32;
        let mut peak = 0.0f32;
        let (mut pipe, mut pn) = (0.0f32, 0.0f32);
        for phase in 0..440u32 {
            sc.feed(&mut g, phase);
            // How far each packet actually moves this phase (its step is a function of published state).
            let watch = phase >= 400 || (matches!(sc, Scene::Drop(_)) && phase >= 64);
            let moves: Vec<(f32, f32)> = if watch {
                g.packets()
                    .iter()
                    .filter(|p| !p.mass.is_infinite())
                    .map(|p| (p.mass, (g.step_packet(p).position - p.position).length()))
                    .collect()
            } else {
                Vec::new()
            };
            g.pass(0);
            if sc == Scene::Straw && phase >= 240 && phase % 10 == 0 {
                pipe += get(&sc.measure(&g), "water in pipe");
                pn += 1.0;
            }
            if matches!(sc, Scene::Drop(_)) && phase >= 64 {
                let m: Vec<f32> = moves.iter().filter(|m| m.0 < 2.0).map(|m| m.1).collect();
                let f = m.iter().filter(|&&d| d > 0.25).count() as f32 / m.len().max(1) as f32;
                peak = peak.max(f);
            }
            if phase >= 400 {
                h.push(get(&sc.measure(&g), "height"));
                speed += moves.iter().map(|m| m.1).sum::<f32>() / moves.len().max(1) as f32;
                fly += moves.iter().filter(|m| m.1 > 0.25).count() as f32 / moves.len().max(1) as f32;
                n += 1.0;
            }
        }
        let m = sc.measure(&g);
        let wobble = h.iter().cloned().fold(f32::MIN, f32::max) - h.iter().cloned().fold(f32::MAX, f32::min);
        let tag = &sc.name()[..4];
        out += &format!(
            " | {tag} mv {:.3} fly {:.0}% wob {:.2} cont {:.0}% ovl {:.2}",
            speed / n,
            fly / n * 100.0,
            wobble,
            get(&m, "content") * 100.0,
            spacing(&g).0
        );
        if sc == Scene::Straw {
            out += &format!(
                " pipe {:.0} over {:+.2} out {:.2}",
                pipe / pn,
                get(&m, "sand over water"),
                get(&m, "outside")
            );
        }
        if matches!(sc, Scene::Drop(_)) {
            out += &format!(" peak {:.0}%", peak * 100.0);
        }
        if sc == Scene::Pour {
            out += &format!(" h {:.2}", get(&m, "height"));
        }
    }
    println!("{out}");
}
