//! Numbers for the deflect-and-propagate toy: drops, stacks of sand vs water, a throw onto a stack.
use v3::toy::{Column, RADIUS, SAND, WATER};

fn settle_report(name: &str, mut c: Column, phases: u32) {
    let start = c.held();
    let mut wiggle = vec![0.0f32; c.packets.len()];
    let mut energy_at = 0.0;
    for t in 0..phases {
        let before: Vec<f32> = c.packets.iter().map(|p| p.height).collect();
        c.pass();
        if t == phases - 100 {
            energy_at = c.energy;
        }
        if t >= phases - 100 {
            for (k, p) in c.packets.iter().enumerate() {
                wiggle[k] = wiggle[k].max((p.height - before[k]).abs());
            }
        }
    }
    println!(
        "{name}: after {phases} phases, books off by {:.5}, energy/phase (last 100) {:.4}",
        c.books(start),
        (c.energy - energy_at) / 100.0
    );
    for (k, p) in c.packets.iter().enumerate() {
        let s = c.last[k];
        println!(
            "  #{k} h {:.3} (rest {:.3}) mom {:+.3} handed-in {:+.3} refused {:+.3} deflect {:+.3} to-packet {:+.3} max move {:.4}",
            p.height,
            (1.0 + 2.0 * k as f32) * RADIUS,
            p.momentum,
            c.handed[k],
            s.refused,
            s.deflected,
            s.to_packet,
            wiggle[k]
        );
    }
}

fn trace(name: &str, mut c: Column, phases: u32, k: usize) {
    print!("{name}: #{k} height");
    for _ in 0..phases {
        c.pass();
        print!(" {:.2}", c.packets[k].height);
    }
    println!();
}

fn main() {
    trace("water dropped from 18", Column::made(20.0, &[(18.0, 0.0, WATER)]), 40, 0);
    trace("sand dropped from 18", Column::made(20.0, &[(18.0, 0.0, SAND)]), 40, 0);
    settle_report("one water", Column::made(20.0, &[(18.0, 0.0, WATER)]), 400);
    settle_report("one sand", Column::made(20.0, &[(18.0, 0.0, SAND)]), 400);
    let stack = |mass: f32| {
        Column::made(20.0, &(0..5).map(|k| ((1.0 + 2.0 * k as f32) * RADIUS, 0.0, mass)).collect::<Vec<_>>())
    };
    settle_report("five water, placed stacked", stack(WATER), 600);
    settle_report("five sand, placed stacked", stack(SAND), 600);
    let dropped =
        |mass: f32| Column::made(20.0, &(0..5).map(|k| (6.0 + 2.0 * k as f32, 0.0, mass)).collect::<Vec<_>>());
    settle_report("five water, dropped", dropped(WATER), 600);
    settle_report("five sand, dropped", dropped(SAND), 600);
    for (name, mass) in [("water", WATER), ("sand", SAND)] {
        let mut at: Vec<(f32, f32, f32)> = (0..5).map(|k| ((1.0 + 2.0 * k as f32) * RADIUS, 0.0, mass)).collect();
        for v in [1.0, 4.0, 8.0] {
            at.truncate(5);
            at.push((5.0, v, mass));
            trace(&format!("{name} thrown at {v} onto a {name} stack (top packet)"), Column::made(20.0, &at), 30, 5);
            trace(&format!("{name} thrown at {v} onto a {name} stack (#4)"), Column::made(20.0, &at), 30, 4);
        }
    }
}
