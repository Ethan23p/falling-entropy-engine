//! The toy column as an SVG strip: packets' heights over the phases (a space-time picture), and the
//! momentum each holds (drawn pointing the way it points: up is up). `cargo run -p v3 --release --example toy_column -- OUT.svg`
use v3::toy::{Column, GRAVITY, RADIUS, SAND, WATER};

fn panel(title: &str, start: &[(f32, f32)], phases: u32, view: f32, ox: f32) -> String {
    draw(title, Column::thrown(20.0, start), phases, (0.0, view), ox, "height")
}

/// Draws a run: positions between `view.0` and `view.1` over the phases, and momentum held.
fn draw(title: &str, mut c: Column, phases: u32, view: (f32, f32), ox: f32, along: &str) -> String {
    let start: Vec<f32> = c.packets.iter().map(|p| p.height).collect();
    let thrown: f32 = c.held();
    let (w, h, top) = (520.0, 300.0, 70.0);
    let x = |t: u32| ox + 40.0 + t as f32 * w / phases as f32;
    let y = |height: f32| top + h - (height - view.0) / (view.1 - view.0) * h;
    let mut paths = vec![String::new(); start.len()];
    let mut down = vec![String::new(); start.len()];
    // Momentum held, up drawn up, squashed past a few g so a throw fits.
    let my = |m: f32| {
        let u = -m / GRAVITY;
        top + h + 95.0 - (u.signum() * u.abs().min(3.0) + u.signum() * (u.abs() - 3.0).max(0.0).ln_1p()) * 12.0
    };
    for (k, p) in c.packets.iter().enumerate() {
        paths[k] = format!("M{:.1},{:.1}", x(0), y(p.height));
    }
    for t in 1..=phases {
        c.pass();
        for (k, p) in c.packets.iter().enumerate() {
            paths[k] += &format!(" L{:.1},{:.1}", x(t), y(p.height));
            let m = p.momentum + c.handed[k];
            down[k] += &format!("{}{:.1},{:.1}", if t == 1 { "M" } else { " L" }, x(t), my(m));
        }
    }
    let colours = ["#d97706", "#2563eb", "#16a34a", "#db2777", "#7c3aed", "#0891b2"];
    let mut s =
        format!("<text x='{}' y='30' font-size='18' font-family='sans-serif' fill='#e2e8f0'>{title}</text>", ox + 40.0);
    s += &format!(
        "<text x='{}' y='52' font-size='12' font-family='sans-serif' fill='#94a3b8'>{along} over phases · below: momentum held (drawn the way it points)</text>",
        ox + 40.0
    );
    s += &format!("<rect x='{}' y='{top}' width='{w}' height='{h}' fill='#0f172a' stroke='#334155'/>", ox + 40.0);
    let wall = if view.0 <= 0.0 { 0.0 } else { view.0 };
    s += &format!(
        "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{}' stroke-width='3'/>",
        ox + 40.0,
        y(wall),
        ox + 40.0 + w,
        y(wall),
        if view.0 <= 0.0 { "#e2e8f0" } else { "#334155" }
    );
    for (k, p) in paths.iter().enumerate() {
        s += &format!(
            "<path d='{p}' fill='none' stroke='{}' stroke-width='{}'/>",
            colours[k],
            RADIUS * 2.0 / (view.1 - view.0) * h
        );
    }
    s += &format!(
        "<rect x='{}' y='{}' width='{w}' height='120' fill='#0f172a' stroke='#334155'/>",
        ox + 40.0,
        top + h + 35.0
    );
    for g in [-2, 0, 2] {
        let yy = my(-g as f32 * GRAVITY);
        s += &format!(
            "<line x1='{}' y1='{yy:.1}' x2='{}' y2='{yy:.1}' stroke='#475569' stroke-dasharray='4 4'/><text x='{}' y='{:.1}' font-size='11' font-family='sans-serif' fill='#94a3b8'>{g} g</text>",
            ox + 40.0,
            ox + 40.0 + w,
            ox + 10.0,
            yy + 4.0
        );
    }
    for (k, d) in down.iter().enumerate() {
        s += &format!("<path d='{d}' fill='none' stroke='{}' stroke-width='2'/>", colours[k]);
    }
    let rest: Vec<String> = c.packets.iter().map(|p| format!("{:.2}", p.height)).collect();
    s += &format!(
        "<text x='{}' y='{}' font-size='12' font-family='sans-serif' fill='#e2e8f0'>after {phases} phases: resting at {}</text><text x='{}' y='{}' font-size='12' font-family='sans-serif' fill='#e2e8f0'>granted {:.2} + thrown {:.2} = burned {:.2} + boundary {:.2} + held {:.2}</text>",
        ox + 40.0,
        top + h + 178.0,
        rest.join(", "),
        ox + 40.0,
        top + h + 196.0,
        c.granted,
        thrown,
        c.burned,
        c.boundary,
        c.held()
    );
    s
}

fn strip(out: &str) {
    let mut s = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='1790' height='600'><rect width='1790' height='600' fill='#111827'/>",
    );
    let row = |n: usize, from: f32| (0..n).map(|k| (from + 2.0 * RADIUS * k as f32, 0.0)).collect::<Vec<_>>();
    let mut at = row(5, 8.0);
    at.push((11.5, 2.0));
    s += &draw("cradle: one thrown into a row of five", Column::strip(20.0, &at), 30, (6.0, 12.0), 0.0, "position");
    let mut at = row(3, 9.5);
    at.insert(0, (8.0, -2.0));
    at.push((12.0, 2.0));
    s += &draw("both ends thrown in: the pulses cancel", Column::strip(20.0, &at), 30, (6.0, 12.0), 590.0, "position");
    let mut c = Column::strip(
        20.0,
        &row(5, 4.0).iter().enumerate().map(|(k, a)| (a.0 + 1.5 * k as f32, 0.0)).collect::<Vec<_>>(),
    );
    c.push[4] = GRAVITY;
    s += &draw("steady push on the right end, toward the left wall", c, 300, (0.0, 20.0), 1180.0, "position");
    s += "</svg>";
    std::fs::write(out, s).unwrap();
    println!("wrote {out}");
}

/// Thrown down onto a stack of five: the pulse goes down, reflects, and comes back up.
fn stacks(out: &str) {
    let mut s = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='2370' height='600'><rect width='2370' height='600' fill='#111827'/>",
    );
    let at = |mass: f32, v: f32| {
        let mut at: Vec<(f32, f32, f32)> = (0..5).map(|k| ((1.0 + 2.0 * k as f32) * RADIUS, 0.0, mass)).collect();
        at.push((5.0, v, mass));
        Column::made(20.0, &at)
    };
    s += &draw("water stack, one thrown on at 8: comes back up", at(WATER, 8.0), 40, (0.0, 12.0), 0.0, "height");
    s += &draw("sand stack, one thrown on at 8: absorbs more", at(SAND, 8.0), 40, (0.0, 12.0), 590.0, "height");
    s += &draw("water stack, thrown on at 4: a little hop", at(WATER, 4.0), 40, (0.0, 6.0), 1180.0, "height");
    s += &draw("sand stack, thrown on at 4: absorbed", at(SAND, 4.0), 40, (0.0, 6.0), 1770.0, "height");
    s += "</svg>";
    std::fs::write(out, s).unwrap();
    println!("wrote {out}");
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "toy_column.svg".into());
    if std::env::args().nth(2).as_deref() == Some("strip") {
        return strip(&out);
    }
    if std::env::args().nth(2).as_deref() == Some("stack") {
        return stacks(&out);
    }
    let mut s = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='2370' height='600'><rect width='2370' height='600' fill='#111827'/>",
    );
    s += &panel("dropped: lands and rests", &[(18.0, 0.0)], 240, 20.0, 0.0);
    s += &panel("thrown at the floor: bounces once, rests", &[(2.0, 3.0)], 30, 3.0, 590.0);
    s += &panel("thrown onto one at rest: kicked back up", &[(RADIUS, 0.0), (2.0, 3.0)], 30, 3.0, 1180.0);
    s += &panel(
        "five dropped: stack, each handing its weight down",
        &[(6.0, 0.0), (8.0, 0.0), (10.0, 0.0), (12.0, 0.0), (14.0, 0.0)],
        240,
        16.0,
        1770.0,
    );
    s += "</svg>";
    std::fs::write(&out, s).unwrap();
    println!("wrote {out}");
}
