//! The toy column as an SVG strip: packets' heights over the phases (a space-time picture), and the
//! momentum handed down each phase. `cargo run -p v3 --release --example toy_column -- OUT.svg`
use v3::toy::{Column, GRAVITY, RADIUS};

fn panel(title: &str, start: &[f32], phases: u32, ox: f32) -> String {
    let mut c = Column::new(20.0, start);
    let (w, h, top) = (520.0, 300.0, 70.0);
    let x = |t: u32| ox + 40.0 + t as f32 * w / phases as f32;
    let y = |height: f32| top + h - height / 20.0 * h;
    let mut paths = vec![String::new(); start.len()];
    let mut down = vec![String::new(); start.len()];
    let my = |m: f32| top + h + 150.0 - m / (3.0 * GRAVITY) * 110.0;
    for (k, p) in c.packets.iter().enumerate() {
        paths[k] = format!("M{:.1},{:.1}", x(0), y(p.height));
    }
    for t in 1..=phases {
        c.pass();
        for (k, p) in c.packets.iter().enumerate() {
            paths[k] += &format!(" L{:.1},{:.1}", x(t), y(p.height));
            let s = c.last[k];
            let m = s.to_boundary + s.to_packet;
            down[k] += &format!("{}{:.1},{:.1}", if t == 1 { "M" } else { " L" }, x(t), my(m));
        }
    }
    let colours = ["#d97706", "#2563eb"];
    let mut s =
        format!("<text x='{}' y='30' font-size='18' font-family='sans-serif' fill='#e2e8f0'>{title}</text>", ox + 40.0);
    s += &format!(
        "<text x='{}' y='52' font-size='12' font-family='sans-serif' fill='#94a3b8'>height over phases · below: momentum handed down per phase</text>",
        ox + 40.0
    );
    s += &format!("<rect x='{}' y='{top}' width='{w}' height='{h}' fill='#0f172a' stroke='#334155'/>", ox + 40.0);
    s += &format!(
        "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='#e2e8f0' stroke-width='3'/>",
        ox + 40.0,
        y(0.0),
        ox + 40.0 + w,
        y(0.0)
    );
    for (k, p) in paths.iter().enumerate() {
        s += &format!("<path d='{p}' fill='none' stroke='{}' stroke-width='{}'/>", colours[k], RADIUS * 2.0 / 20.0 * h);
    }
    s += &format!(
        "<rect x='{}' y='{}' width='{w}' height='120' fill='#0f172a' stroke='#334155'/>",
        ox + 40.0,
        top + h + 35.0
    );
    for g in 1..=2 {
        let yy = my(g as f32 * GRAVITY);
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
        "<text x='{}' y='{}' font-size='12' font-family='sans-serif' fill='#e2e8f0'>after {phases} phases: resting at heights {}</text><text x='{}' y='{}' font-size='12' font-family='sans-serif' fill='#e2e8f0'>granted {:.2} = moved {:.2} + boundary {:.2} + held {:.2}</text>",
        ox + 40.0,
        top + h + 178.0,
        rest.join(", "),
        ox + 40.0,
        top + h + 196.0,
        c.granted,
        c.expended,
        c.boundary,
        c.held()
    );
    s
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "toy_column.svg".into());
    let mut s = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='1200' height='600'><rect width='1200' height='600' fill='#111827'/>",
    );
    s += &panel("one packet", &[18.0], 240, 0.0);
    s += &panel("two packets, a bit apart", &[15.0, 17.0], 240, 590.0);
    s += "</svg>";
    std::fs::write(&out, s).unwrap();
    println!("wrote {out}");
}
