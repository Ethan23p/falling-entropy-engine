use v3::grid::*;
use v3::scene::Scene;

fn main() {
    let scenes = [Scene::Falling, Scene::Pour, Scene::Pool, Scene::Drop(10), Scene::Straw, Scene::Billiards];
    let window: Vec<(u32, u32)> = vec![(0, 60), (60, 200), (200, 440)];
    for sc in scenes {
        let mut g = sc.grid();
        let mut phase = 0;
        println!("== {}", sc.name());
        println!(
            "{:>9} {:>7} {:>7} {:>7} {:>7} {:>8} {:>7} {:>7} {:>6} {:>6} {:>7}",
            "phases", "grant", "burn", "surf", "coll", "held", "moved", "redir", "cont%", "ovl", "drift"
        );
        for &(a, b) in &window {
            while phase < a {
                sc.feed(&mut g, phase);
                g.pass(0);
                phase += 1;
            }
            let (mut grant, mut burn, mut surf, mut coll, mut moved, mut redir) = (0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0);
            let n = (b - a) as f32;
            while phase < b {
                sc.feed(&mut g, phase);
                let before: Vec<Packet> = g.packets();
                let e0: f32 = before.iter().filter(|p| !p.mass.is_infinite()).map(|p| p.energy).sum();
                let gr0 = g.ledger.granted;
                let ps = g.pass(0);
                let e1: f32 = ps.iter().filter(|p| !p.mass.is_infinite()).map(|p| p.energy).sum();
                grant += (g.ledger.granted - gr0).length();
                burn += e1 - e0;
                redir += g.ledger.redirected_last;
                for f in &g.flows {
                    match f.kind {
                        FlowKind::Surface => surf += f.momentum.length(),
                        FlowKind::Collision => coll += f.momentum.length(),
                        _ => {}
                    }
                }
                // movement: matched by order isn't reliable; use speed of travel actually made isn't stored,
                // so take the mass-weighted length of intended travel of the packets after the step.
                moved += ps
                    .iter()
                    .filter(|p| !p.mass.is_infinite())
                    .map(|p| (p.intention - p.position).length() * p.mass)
                    .sum::<f32>();
                phase += 1;
            }
            let ps = g.packets();
            let m: Vec<&Packet> = ps.iter().filter(|p| !p.mass.is_infinite()).collect();
            let held: f32 = m.iter().map(|p| p.velocity.length() * p.mass).sum();
            let cont = m.iter().filter(|p| g.content(p)).count() as f32 / m.len().max(1) as f32;
            let ovl = v3::scene::spacing(&g).0;
            println!(
                "{:>4}-{:<4} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>8.1} {:>7.2} {:>7.2} {:>5.0}% {:>6.2} {:>7.3}",
                a,
                b,
                grant / n,
                burn / n,
                surf / n,
                coll / n,
                held,
                moved / n,
                redir / n,
                cont * 100.0,
                ovl,
                g.ledger.drift.length()
            );
        }
        let names = sc.measure(&g);
        let pick: Vec<String> = names
            .iter()
            .filter(|(k, _)| ["water in pipe", "in pipe", "sand over water", "fastest", "past"].contains(k))
            .map(|(k, v)| format!("{k} {v:.2}"))
            .collect();
        println!("   {}", pick.join(" · "));
    }
}
