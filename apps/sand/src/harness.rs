//! The harness, native only.
//!
//! `strip` runs scenes (`scene`) on v4's CPU reference, captures chosen phases, and stacks them into a
//! vertical strip under a text header (what the scene is for, what good looks like, the run's
//! constants and its checks): what to look at after a model change. Each frame has three panels side
//! by side:
//! 1. Cells: packets in their colours, and the walls.
//! 2. Motion: each packet black (at rest) through red and yellow to white (fast), over green where
//!    cells passed momentum on since the last frame.
//! 3. Exposure: every phase since the last frame laid over each other: the packets' paths.
//!
//! Every run also refreshes `viewer.html` beside the strips: one page of every strip there, a frame
//! at a time cropped out of its strip (`viewer`).

use std::path::PathBuf;

mod viewer;
mod watch;

use image::{Rgba, RgbaImage};
use v4::{Constants, Pos, Universe};

use crate::scene::{self, Numbers, Scene};

const USAGE: &str = "\
usage:
  cargo run -p sand -- strip <scene|all>... [options]
      scenes: silo, basin (any part of a scene's name)
      --note WORDS      a few words on what this run is for, shown in the header
      --at 0,60,120     capture at these phases (default: the scene's own)
      --when TRIGGERS   also capture when each first holds, comma-separated metric tests
                        like fastest<0.01, out>=20 (metrics: those in the captions)
      --until PHASES    run at most this long (default: the last --at, or 1000 with --when)
      --set NAME=VALUE  constants for this run (repeatable): gravity, burn, drag, friction, mass_effect,
                        dense, turn, easing, full, apart, spacing, nudge, follow, blur, transfer, standing
      --cell PX         pixels per cell (default 20)
      --tag NAME        written as <scene>-<tag>.png, to keep runs side by side
      --out DIR         where strips go (default target/strips)
      --stall SECONDS   stop with an error if a scene makes no progress this long (default 30)
      --limit SECONDS   stop with an error if the whole run takes longer (default 600)

  While it runs, it says on stderr which scene and phase it's on every few seconds. It ends with
  exit 0 (every check passed), 1 (a check failed), 2 (bad arguments or a write failed), 3 (stalled or
  over the limit) or 4 (a scene panicked).";

pub fn main(args: &[String]) -> i32 {
    let (stall, limit) = match watch::limits(&args[1..]) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return 2;
        }
    };
    watch::start(stall, limit);
    let run = std::panic::catch_unwind(|| strip(&args[1..]));
    let Ok(run) = run else {
        eprintln!("strip: {} panicked (the message is above); stopping", watch::now());
        return 4;
    };
    match run {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            2
        }
    }
}

// Arguments

struct StripArgs {
    scenes: Vec<&'static Scene>,
    note: String,
    at: Option<Vec<u32>>,
    when: Vec<Trigger>,
    until: Option<u32>,
    set: Vec<(String, f32)>,
    cell: f32,
    tag: Option<String>,
    out: PathBuf,
}

fn slug(scene: &Scene) -> String {
    let words: Vec<String> = scene
        .name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    words.join("-")
}

fn parse_strip(args: &[String]) -> Result<StripArgs, String> {
    let mut a = StripArgs {
        scenes: Vec::new(),
        note: String::new(),
        at: None,
        when: Vec::new(),
        until: None,
        set: Vec::new(),
        cell: 20.0,
        tag: None,
        out: PathBuf::from("target/strips"),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--note" => a.note = value()?,
            "--at" => {
                a.at = Some(
                    value()?
                        .split(',')
                        .map(|t| t.trim().parse().map_err(|_| format!("bad phase `{t}`")))
                        .collect::<Result<_, _>>()?,
                )
            }
            "--when" => a.when = value()?.split(',').map(Trigger::parse).collect::<Result<_, _>>()?,
            "--until" => a.until = Some(value()?.parse().map_err(|_| "bad --until")?),
            "--set" => {
                let v = value()?;
                let (k, n) = v.split_once('=').ok_or(format!("bad --set `{v}`"))?;
                let n = n.trim().parse().map_err(|_| format!("bad value in `{v}`"))?;
                a.set.push((k.trim().to_string(), n));
            }
            "--cell" => a.cell = value()?.parse().map_err(|_| "bad --cell")?,
            "--tag" => a.tag = Some(value()?),
            "--out" => a.out = PathBuf::from(value()?),
            "--stall" | "--limit" => _ = value()?,
            "all" => a.scenes.extend(scene::ALL),
            name if !name.starts_with("--") => {
                let known: Vec<String> = scene::ALL.iter().map(slug).collect();
                let name = name.to_lowercase();
                let named = |s: &&Scene| slug(s) == name;
                let like = |s: &&Scene| slug(s).contains(&name);
                let found = scene::ALL.iter().find(named).or_else(|| scene::ALL.iter().find(like));
                a.scenes.push(found.ok_or(format!("no scene `{name}`; scenes: {}", known.join(", ")))?);
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    if a.scenes.is_empty() {
        return Err("name a scene, or all".into());
    }
    Ok(a)
}

/// Sets constants by name, as `--set` takes them.
fn tune(c: &mut Constants, set: &[(String, f32)]) -> Result<(), String> {
    for (k, v) in set {
        match k.as_str() {
            "gravity" => c.gravity = *v,
            "burn" => c.burn = *v,
            "drag" => c.drag = *v,
            "friction" => c.friction = *v,
            "mass_effect" => c.mass_effect = *v,
            "dense" => c.dense = *v,
            "turn" => c.turn = *v,
            "easing" => c.easing = *v,
            "full" => c.full = *v,
            "apart" => c.apart = *v,
            "spacing" => c.spacing = *v,
            "nudge" => c.nudge = *v,
            "follow" => c.follow = *v != 0.0,
            "blur" => c.blur = *v,
            "transfer" => c.transfer = *v != 0.0,
            "standing" => c.standing = *v != 0.0,
            other => return Err(format!("no constant `{other}`")),
        }
    }
    Ok(())
}

/// A metric test, as `--when` takes it: `fastest<0.2`.
struct Trigger {
    metric: String,
    op: &'static str,
    value: f32,
}

impl Trigger {
    fn parse(text: &str) -> Result<Trigger, String> {
        let text = text.trim();
        for op in ["<=", ">=", "<", ">", "="] {
            if let Some((m, v)) = text.split_once(op) {
                let value = v.trim().parse().map_err(|_| format!("bad trigger `{text}`"))?;
                return Ok(Trigger { metric: m.trim().to_string(), op, value });
            }
        }
        Err(format!("bad trigger `{text}`"))
    }

    fn name(&self) -> String {
        format!("{}{}{}", self.metric, self.op, self.value)
    }

    fn holds(&self, m: &[(String, f32)]) -> bool {
        let Some(&(_, x)) = m.iter().find(|(k, _)| *k == self.metric) else { return false };
        match self.op {
            "<=" => x <= self.value,
            ">=" => x >= self.value,
            "<" => x < self.value,
            ">" => x > self.value,
            _ => x == self.value,
        }
    }
}

// Running

/// One captured moment.
struct Capture {
    phase: u32,
    /// The trigger that caught it, if it wasn't a set phase.
    trigger: Option<String>,
    metrics: Numbers,
    image: RgbaImage,
}

fn metrics_line(m: &[(String, f32)]) -> String {
    m.iter()
        .map(|(k, v)| if v.fract() == 0.0 { format!("{k} {v}") } else { format!("{k} {v:.3}") })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Runs every scene asked for; true if every check passed.
fn strip(args: &[String]) -> Result<bool, String> {
    let a = parse_strip(args)?;
    let font = Font::new();
    std::fs::create_dir_all(&a.out).map_err(|e| e.to_string())?;
    let mut table = Vec::new();

    for &scene in &a.scenes {
        let mut tuned = Ok(());
        watch::beat(scene.name, 0);
        let mut run = scene.run(|c| tuned = tune(c, &a.set));
        tuned?;
        let draw = Draw::of(&run.universe, a.cell);
        let mut times = a.at.clone().unwrap_or_else(|| scene.times.to_vec());
        times.sort();
        let default_end = if a.when.is_empty() { 0 } else { 1000 };
        let until = a.until.unwrap_or(times.iter().copied().fold(default_end, u32::max));
        let mut fired: Vec<Option<u32>> = vec![None; a.when.len()];
        let mut exposure = draw.lattice(&run.universe);
        let mut passed = vec![0.0f32; run.universe.cells.len()];
        let mut captures = Vec::new();
        let mut phase = 0;
        loop {
            watch::beat(scene.name, phase);
            for p in run.universe.packets() {
                draw.mark(&mut exposure, p.position, p.colour);
            }
            for (all, c) in passed.iter_mut().zip(&run.universe.cells) {
                *all += c.cached.iter().map(|p| p.outcome.passed.length()).sum::<f32>();
            }
            let m = if times.contains(&phase) || !a.when.is_empty() { scene.measure(&run) } else { Vec::new() };
            let mut caught: Vec<Option<String>> = Vec::new();
            if times.contains(&phase) {
                caught.push(None);
            }
            if phase > 0 {
                for (i, t) in a.when.iter().enumerate() {
                    if fired[i].is_none() && t.holds(&m) {
                        fired[i] = Some(phase);
                        caught.push(Some(t.name()));
                    }
                }
            }
            if !caught.is_empty() {
                // A set phase and a trigger on the same phase share one frame.
                let trigger = caught.into_iter().flatten().collect::<Vec<_>>().join(", ");
                let trigger = (!trigger.is_empty()).then_some(trigger);
                let image = draw.frame(&run.universe, &passed, &exposure);
                exposure = draw.lattice(&run.universe);
                passed.fill(0.0);
                captures.push(Capture { phase, trigger, metrics: m, image });
            }
            let times_done = times.iter().all(|&p| p <= phase);
            if phase >= until || (times_done && fired.iter().all(Option::is_some)) {
                break;
            }
            run.advance();
            phase += 1;
        }

        let series: Vec<(u32, Numbers)> = captures.iter().map(|c| (c.phase, c.metrics.clone())).collect();
        let checks = scene::checks(scene, &series);
        let (space, c) = (run.universe.physics.space, run.universe.physics.constants);
        let mut header = vec![
            (Style::Title, scene.intent.to_string()),
            (Style::Note, a.note.clone()),
            (Style::Detail, {
                let mut d = format!(
                    "{}×{} cells · gravity {} · drag {} · friction {} × mass^{} · too dense above {}",
                    space.columns, space.rows, c.gravity, c.drag, c.friction, c.mass_effect, c.dense
                );
                if !a.set.is_empty() {
                    let set: Vec<String> = a.set.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    d += &format!(" · set {}", set.join(", "));
                }
                d
            }),
            (Style::Detail, "panels: cells · motion (black at rest to white fast, green where momentum was passed on) · paths since the last frame".into()),
        ];
        for e in scene.expect {
            header.push((Style::Expect, format!("expect: {e}")));
        }
        for (t, at) in a.when.iter().zip(&fired) {
            let line = match at {
                Some(p) => format!("{}: at phase {p}", t.name()),
                None => format!("{}: not by phase {until}", t.name()),
            };
            header.push((Style::Detail, line));
        }
        for (ok, text) in &checks {
            header.push((if *ok { Style::Pass } else { Style::Fail }, format!("{} {text}", pass(*ok))));
            table.push((scene.name, *ok, text.clone()));
        }
        header.retain(|(_, text)| !text.is_empty());

        let name = match &a.tag {
            Some(tag) => format!("{}-{tag}", slug(scene)),
            None => slug(scene),
        };
        let png = a.out.join(format!("{name}.png"));
        watch::beat(scene.name, phase + 1);
        let (strip, rects) = compose(&font, &header, &captures);
        strip.save(&png).map_err(|e| e.to_string())?;
        let mut txt: String = header.iter().map(|(_, t)| format!("{t}\n")).collect();
        let mut labels = Vec::new();
        for c in &captures {
            let label = c.trigger.as_deref().map(|t| format!(" [{t}]")).unwrap_or_default();
            labels.push(format!("phase {:>5}{label}  {}", c.phase, metrics_line(&c.metrics)));
        }
        txt += &labels.iter().map(|l| format!("{l}\n")).collect::<String>();
        std::fs::write(png.with_extension("txt"), &txt).map_err(|e| e.to_string())?;
        // Where each frame sits in the strip, for the viewer: `x y width height panels gap<tab>label`, the
        // frame being `panels` panels side by side, `gap` apart, so a tall screen can stack them.
        let frames: String = rects
            .iter()
            .zip(&labels)
            .map(|([x, y, w, h], l)| format!("{x} {y} {w} {h} 3 {PANEL_GAP}\t{l}\n"))
            .collect();
        std::fs::write(png.with_extension("frames"), frames).map_err(|e| e.to_string())?;
        println!("wrote {}\n{txt}", png.display());
    }
    println!("wrote {}", viewer::write(&a.out)?.display());
    for (name, ok, text) in &table {
        println!("{} {name:<13} {text}", pass(*ok));
    }
    Ok(table.iter().all(|(_, ok, _)| *ok))
}

fn pass(ok: bool) -> &'static str {
    if ok { "PASS" } else { "FAIL" }
}

// Drawing the universe

const FIELD: [u8; 3] = [0x1e, 0x20, 0x28];
const DOT: [u8; 3] = [0x32, 0x36, 0x42];
const WALL: [u8; 3] = [0x5b, 0x64, 0x72];
const PASSED: [u8; 3] = [0x4f, 0xbf, 0x7a];
const PANEL_GAP: u32 = 6;
/// The speed drawn white, in cells per phase.
const FAST: f32 = 0.25;

/// Where the play field lands in a panel, `cell` pixels to a cell.
struct Draw {
    cell: f32,
    least: Pos,
    w: u32,
    h: u32,
}

impl Draw {
    fn of(u: &Universe, cell: f32) -> Draw {
        let (least, most) = u.physics.space.extent();
        let size = |v: f32| (v * cell).ceil() as u32 + 2;
        Draw { cell, least, w: size(most.x - least.x), h: size(most.y - least.y) }
    }

    fn at(&self, p: Pos) -> (f32, f32) {
        ((p.x - self.least.x) * self.cell + 1.0, (p.y - self.least.y) * self.cell + 1.0)
    }

    /// The hexagon of cell `i`, blended over what is there.
    fn hexagon(&self, im: &mut RgbaImage, u: &Universe, i: usize, c: [u8; 3], a: f32) {
        let space = u.physics.space;
        let (x, y) = self.at(space.spot(i));
        let r = self.cell * 0.6;
        for py in (y - r) as i64..=(y + r) as i64 {
            for px in (x - r) as i64..=(x + r) as i64 {
                let from = Pos::new(px as f32 + 0.5 - x, py as f32 + 0.5 - y) * (1.0 / self.cell);
                if space.holds(i, space.spot(i) + from) {
                    blend(im, px, py, c, a);
                }
            }
        }
    }

    /// The play field: a hexagon for each cell and for each wall.
    fn lattice(&self, u: &Universe) -> RgbaImage {
        let mut im = RgbaImage::from_pixel(self.w, self.h, rgba(BACK));
        for i in 0..u.cells.len() {
            self.hexagon(&mut im, u, i, if u.is_wall(i) { WALL } else { FIELD }, 1.0);
            if !u.is_wall(i) {
                disc(&mut im, self.at(u.physics.space.spot(i)), 0.6, DOT, 1.0);
            }
        }
        // What is solid, over it: a slab as a wall, and past the field's bounds nothing.
        for (x, y, pixel) in im.enumerate_pixels_mut() {
            let p = self.least + Pos::new(x as f32 - 0.5, y as f32 - 0.5) * (1.0 / self.cell);
            if u.slate_at(p) >= 1.0 {
                *pixel = rgba(WALL);
            }
            if let Some(s) = u.solids().iter().filter(|s| s.depth(p) > 0.0).min_by_key(|s| s.edges.len()) {
                *pixel = rgba(if s.edges.len() > 1 { WALL } else { BACK });
            }
        }
        im
    }

    /// One phase's mark on the exposure.
    fn mark(&self, im: &mut RgbaImage, p: Pos, colour: u32) {
        disc(im, self.at(p), 0.08 * self.cell, rgb(colour), 0.35);
    }

    /// The three panels side by side.
    fn frame(&self, u: &Universe, passed: &[f32], exposure: &RgbaImage) -> RgbaImage {
        let mut cells = self.lattice(u);
        let mut motion = cells.clone();
        for (i, much) in passed.iter().enumerate().filter(|(_, much)| **much > 0.0) {
            self.hexagon(&mut motion, u, i, PASSED, 0.6 * much / (much + 6.0));
        }
        for p in u.packets() {
            let at = self.at(p.position);
            disc(&mut cells, at, 0.2 * self.cell, rgb(p.colour), 1.0);
            disc(&mut motion, at, 0.18 * self.cell, heat(p.velocity().length() / FAST), 1.0);
        }
        let mut out = RgbaImage::from_pixel(self.w * 3 + PANEL_GAP * 2, self.h, rgba(BACK));
        for (k, panel) in [&cells, &motion, exposure].into_iter().enumerate() {
            image::imageops::replace(&mut out, panel, (k as u32 * (self.w + PANEL_GAP)) as i64, 0);
        }
        out
    }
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

fn blend(im: &mut RgbaImage, x: i64, y: i64, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= im.width() as i64 || y >= im.height() as i64 {
        return;
    }
    let p = im.get_pixel_mut(x as u32, y as u32);
    for (channel, &c) in p.0.iter_mut().zip(&c) {
        *channel = (*channel as f32 + (c as f32 - *channel as f32) * a).round() as u8;
    }
}

fn disc(im: &mut RgbaImage, at: (f32, f32), r: f32, c: [u8; 3], a: f32) {
    for y in (at.1 - r - 1.0) as i64..=(at.1 + r + 1.0) as i64 {
        for x in (at.0 - r - 1.0) as i64..=(at.0 + r + 1.0) as i64 {
            let d = ((x as f32 + 0.5 - at.0).powi(2) + (y as f32 + 0.5 - at.1).powi(2)).sqrt();
            let cover = (r + 0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                blend(im, x, y, c, a * cover);
            }
        }
    }
}

// Composing the strip

#[derive(Clone, Copy)]
enum Style {
    Title,
    Note,
    Detail,
    Expect,
    Pass,
    Fail,
}

const PANEL: [u8; 3] = [0x1b, 0x1f, 0x2a];
const BAND: [u8; 3] = [0x14, 0x17, 0x1f];
const BACK: [u8; 3] = [0x0c, 0x0e, 0x13];
const WHITE: [u8; 3] = [0xee, 0xee, 0xf2];
const NOTE: [u8; 3] = [0xf2, 0xc9, 0x6b];
const GRAY: [u8; 3] = [0x9a, 0xa1, 0xb3];
const EXPECT: [u8; 3] = [0xc8, 0xcc, 0xd8];
const GREEN: [u8; 3] = [0x7f, 0xd8, 0x8f];
const RED: [u8; 3] = [0xf5, 0x6b, 0x6b];
const TRIGGER: [u8; 3] = [0x7f, 0xc8, 0xf5];
const PAD: u32 = 14;
const GAP: u32 = 8;
const BAND_HEIGHT: u32 = 32;

impl Style {
    fn px(self) -> f32 {
        match self {
            Style::Title => 22.0,
            Style::Note => 21.0,
            _ => 17.0,
        }
    }

    fn color(self) -> [u8; 3] {
        match self {
            Style::Title => WHITE,
            Style::Note => NOTE,
            Style::Detail => GRAY,
            Style::Expect => EXPECT,
            Style::Pass => GREEN,
            Style::Fail => RED,
        }
    }
}

/// Splits `text` into lines no wider than `width`.
fn wrap(font: &Font, text: &str, px: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let last = lines.last_mut().unwrap();
        let tried = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if font.width(&tried, px) > width && !last.is_empty() {
            lines.push(word.to_string());
        } else {
            *last = tried;
        }
    }
    lines
}

/// The header patch on top, then each capture as a caption band over its frame. Also returns
/// where each frame landed, as x, y, width, height.
fn compose(font: &Font, header: &[(Style, String)], captures: &[Capture]) -> (RgbaImage, Vec<[u32; 4]>) {
    let frame_w = captures.iter().map(|c| c.image.width()).max().unwrap_or(0);
    let width = (frame_w + 2 * PAD).max(720);
    let text_w = (width - 2 * PAD) as f32;
    let lines: Vec<(Style, String)> =
        header.iter().flat_map(|(s, t)| wrap(font, t, s.px(), text_w).into_iter().map(move |l| (*s, l))).collect();
    let line_h = |s: Style| (s.px() * 1.45) as u32;
    let header_h = PAD * 2 + lines.iter().map(|(s, _)| line_h(*s)).sum::<u32>();
    let frames_h: u32 = captures.iter().map(|c| BAND_HEIGHT + c.image.height() + GAP).sum();
    let mut img = RgbaImage::from_pixel(width, header_h + GAP + frames_h, rgba(BACK));

    fill(&mut img, 0, 0, width, header_h, PANEL);
    let mut y = PAD;
    for (style, text) in &lines {
        let h = line_h(*style);
        font.draw(&mut img, PAD as f32, (y + h) as f32 - style.px() * 0.38, style.px(), text, style.color());
        y += h;
    }

    let mut y = header_h + GAP;
    let mut rects = Vec::new();
    for c in captures {
        fill(&mut img, 0, y, width, BAND_HEIGHT, BAND);
        let base = (y + BAND_HEIGHT) as f32 - 10.0;
        let mut x = PAD as f32;
        x += font.draw(&mut img, x, base, 20.0, &format!("phase {}", c.phase), WHITE) + 12.0;
        if let Some(t) = &c.trigger {
            x += font.draw(&mut img, x, base, 18.0, t, TRIGGER) + 12.0;
        }
        let metrics = metrics_line(&c.metrics);
        // Smaller where the strip is narrow; the `.txt` beside it has them all.
        let left = width as f32 - PAD as f32 - x;
        let px = (15.0 * left / font.width(&metrics, 15.0).max(1.0)).clamp(8.0, 15.0);
        let right = font.width(&metrics, px);
        font.draw(&mut img, (width as f32 - PAD as f32 - right).max(x), base, px, &metrics, GRAY);
        y += BAND_HEIGHT;
        let x = (width - c.image.width()) / 2;
        image::imageops::replace(&mut img, &c.image, x as i64, y as i64);
        rects.push([x, y, c.image.width(), c.image.height()]);
        y += c.image.height() + GAP;
    }
    (img, rects)
}

fn rgba(c: [u8; 3]) -> Rgba<u8> {
    Rgba([c[0], c[1], c[2], 255])
}

fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, c: [u8; 3]) {
    for yy in y..(y + h).min(img.height()) {
        for xx in x..(x + w).min(img.width()) {
            img.put_pixel(xx, yy, rgba(c));
        }
    }
}

/// Text, rasterized with fontdue from the engine's font.
struct Font(fontdue::Font);

impl Font {
    fn new() -> Font {
        let bytes = include_bytes!("../assets/Fredoka-SemiBold.ttf") as &[u8];
        Font(fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).expect("font"))
    }

    fn width(&self, text: &str, px: f32) -> f32 {
        text.chars().map(|c| self.0.metrics(c, px).advance_width).sum()
    }

    /// Draws `text` with its baseline at `baseline`, blending over what's there. Returns its width.
    fn draw(&self, img: &mut RgbaImage, x: f32, baseline: f32, px: f32, text: &str, color: [u8; 3]) -> f32 {
        let mut pen = x;
        for c in text.chars() {
            let (m, coverage) = self.0.rasterize(c, px);
            let left = pen.round() as i64 + m.xmin as i64;
            let top = baseline.round() as i64 - m.height as i64 - m.ymin as i64;
            for gy in 0..m.height {
                for gx in 0..m.width {
                    let a = coverage[gy * m.width + gx] as f32 / 255.0;
                    if a > 0.0 {
                        blend(img, left + gx as i64, top + gy as i64, color, a);
                    }
                }
            }
            pen += m.advance_width;
        }
        pen - x
    }
}
