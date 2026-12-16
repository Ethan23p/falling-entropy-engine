//! Strips of the grid model's scenes: `cargo run -p v3 --release --example strip -- [SCENE...]`
//! (scenes: `falling`, `deflection`; none: all). For each scene it writes `out/<scene>.png` and
//! `out/<scene>.txt`, prints every snapshot's numbers as it lands, and ends with a PASS/FAIL table
//! of the scene's checks. Checks are a quick signal, not the verdict: look at the strips.
//!
//! A strip runs down the page, one row per snapshot (its phase in the `.txt`), and three panels across:
//! 1. The cells: packets in their colours over the lattice; each boundary cell's hard surface,
//!    brighter as the cell takes in energy.
//! 2. Motion: each packet black (at rest) through red to white (max speed), with its velocity.
//! 3. Exposure: every phase so far laid over each other, older fainter: the packets' paths.
use std::fmt::Write as _;
use v3::Pos;
use v3::grid::Grid;
use v3::scene::Scene;

/// Pixels per cell spacing.
const SCALE: f32 = 14.0;
const GAP: usize = 6;
const BACK: [u8; 3] = [16, 17, 22];
const FIELD: [u8; 3] = [30, 32, 40];

struct Image {
    w: usize,
    h: usize,
    px: Vec<[u8; 3]>,
}

impl Image {
    fn new(w: usize, h: usize, c: [u8; 3]) -> Image {
        Image { w, h, px: vec![c; w * h] }
    }

    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let p = &mut self.px[y as usize * self.w + x as usize];
        for k in 0..3 {
            p[k] = (p[k] as f32 + (c[k] as f32 - p[k] as f32) * a).round() as u8;
        }
    }

    fn disc(&mut self, at: (f32, f32), r: f32, c: [u8; 3], a: f32) {
        let (x0, x1) = ((at.0 - r - 1.0) as i64, (at.0 + r + 1.0) as i64);
        let (y0, y1) = ((at.1 - r - 1.0) as i64, (at.1 + r + 1.0) as i64);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - at.0).powi(2) + (y as f32 + 0.5 - at.1).powi(2)).sqrt();
                let cover = (r + 0.5 - d).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(x, y, c, a * cover);
                }
            }
        }
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), c: [u8; 3], alpha: f32) {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            self.disc((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), 0.6, c, alpha);
        }
    }

    fn paste(&mut self, o: &Image, x: usize, y: usize) {
        for r in 0..o.h {
            let start = (y + r) * self.w + x;
            self.px[start..start + o.w].copy_from_slice(&o.px[r * o.w..(r + 1) * o.w]);
        }
    }

    fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.w * 3 + 1) * self.h);
        for r in 0..self.h {
            raw.push(0);
            for p in &self.px[r * self.w..(r + 1) * self.w] {
                raw.extend(p);
            }
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = (self.w as u32).to_be_bytes().to_vec();
        ihdr.extend((self.h as u32).to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &zlib_stored(&raw));
        chunk(&mut out, b"IEND", &[]);
        out
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// A zlib stream of stored (uncompressed) deflate blocks: no dependencies, files a little larger.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (k, b) in blocks.iter().enumerate() {
        out.push((k + 1 == blocks.len()) as u8);
        out.extend((b.len() as u16).to_le_bytes());
        out.extend((!(b.len() as u16)).to_le_bytes());
        out.extend(*b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend(((b << 16) | a).to_be_bytes());
    out
}

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Black through red and yellow to white, for `t` in 0..1.
fn heat(t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * 3.0;
    let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8;
    [ch(t), ch(t - 1.0), ch(t - 2.0)]
}

struct Panel {
    w: usize,
    h: usize,
}

impl Panel {
    fn of(g: &Grid) -> Panel {
        let (lo, hi) = g.physics.boundary;
        Panel { w: ((hi.x - lo.x) * SCALE).ceil() as usize + 2, h: ((hi.y - lo.y) * SCALE).ceil() as usize + 2 }
    }

    fn at(&self, g: &Grid, p: Pos) -> (f32, f32) {
        let lo = g.physics.boundary.0;
        ((p.x - lo.x) * SCALE + 1.0, (p.y - lo.y) * SCALE + 1.0)
    }

    /// The lattice: a faint dot per cell and each boundary cell's hard surface, brighter with energy.
    fn lattice(&self, g: &Grid) -> Image {
        let mut im = Image::new(self.w, self.h, FIELD);
        let most = g.cells.iter().map(|c| c.energy).fold(1e-6, f32::max);
        for c in &g.cells {
            im.disc(self.at(g, c.position), 1.0, [70, 74, 90], 1.0);
            if let Some(s) = c.boundary {
                let along = Pos::new(-s.normal.y, s.normal.x) * 0.5;
                let lit = 0.35 + 0.65 * (c.energy / most);
                let col = [(120.0 + 135.0 * lit) as u8, (120.0 + 80.0 * lit) as u8, (140.0 * (1.0 - lit) + 60.0) as u8];
                im.line(self.at(g, s.point - along), self.at(g, s.point + along), col, 1.0);
            }
        }
        im
    }

    fn cells(&self, g: &Grid) -> Image {
        let mut im = self.lattice(g);
        for p in g.packets() {
            im.disc(self.at(g, p.position), 0.22 * SCALE, rgb(p.colour), 1.0);
        }
        im
    }

    fn motion(&self, g: &Grid) -> Image {
        let mut im = self.lattice(g);
        for p in g.packets() {
            let a = self.at(g, p.position);
            im.line(a, self.at(g, p.position + p.velocity), [110, 160, 255], 0.8);
            im.disc(a, 0.2 * SCALE, heat(p.velocity.length()), 1.0);
        }
        im
    }
}

fn run(scene: Scene) -> Vec<(bool, String)> {
    let mut g = scene.grid();
    let panel = Panel::of(&g);
    let times = scene.times();
    let last = *times.last().unwrap();
    let mut exposure = panel.lattice(&g);
    let mut rows = Vec::new();
    let mut series = Vec::new();
    let mut txt = format!("{}\n\nexpect:\n", scene.intent());
    for e in scene.expect() {
        let _ = writeln!(txt, "- {e}");
    }
    let _ = writeln!(txt, "\nrows: phases {times:?}; panels: cells, motion, exposure\n");
    println!("== {}", scene.name());
    for phase in 0..=last {
        if phase > 0 {
            g.pass(0);
        }
        for p in g.packets() {
            exposure.disc(panel.at(&g, p.position), 0.14 * SCALE, rgb(p.colour), 0.6);
        }
        if times.contains(&phase) {
            let m = scene.measure(&g);
            let line = m.iter().map(|(k, v)| format!("{k} {v:.2}")).collect::<Vec<_>>().join(", ");
            println!("phase {phase:>3}: {line}");
            let _ = writeln!(txt, "phase {phase:>3}: {line}");
            rows.push((panel.cells(&g), panel.motion(&g), exposure.px.clone()));
            series.push((phase, m));
        }
    }
    let checks = scene.checks(&series);
    let _ = writeln!(txt, "\nchecks:");
    for (ok, text) in &checks {
        let _ = writeln!(txt, "{} {text}", if *ok { "PASS" } else { "FAIL" });
    }
    let (w, h) = (panel.w * 3 + GAP * 4, (panel.h + GAP) * rows.len() + GAP);
    let mut strip = Image::new(w, h, BACK);
    for (k, (cells, motion, exp)) in rows.into_iter().enumerate() {
        let y = GAP + k * (panel.h + GAP);
        strip.paste(&cells, GAP, y);
        strip.paste(&motion, GAP * 2 + panel.w, y);
        strip.paste(&Image { w: panel.w, h: panel.h, px: exp }, GAP * 3 + panel.w * 2, y);
    }
    let name = scene.name().to_lowercase().replace(' ', "-");
    std::fs::create_dir_all("out").unwrap();
    std::fs::write(format!("out/{name}.png"), strip.png()).unwrap();
    std::fs::write(format!("out/{name}.txt"), txt).unwrap();
    println!("wrote out/{name}.png, out/{name}.txt");
    checks
}

fn main() {
    let asked: Vec<String> = std::env::args().skip(1).map(|a| a.to_lowercase()).collect();
    let scenes: Vec<Scene> = Scene::ALL
        .into_iter()
        .filter(|s| asked.is_empty() || asked.iter().any(|a| s.name().to_lowercase().contains(a.as_str())))
        .collect();
    let mut table = Vec::new();
    for s in scenes {
        for (ok, text) in run(s) {
            table.push((s.name(), ok, text));
        }
    }
    println!();
    for (name, ok, text) in &table {
        println!("{} {name:<13} {text}", if *ok { "PASS" } else { "FAIL" });
    }
}
