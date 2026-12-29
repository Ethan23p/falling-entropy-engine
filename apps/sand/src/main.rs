//! Falling Entropy Engine: the play field (`field`: v4, an empty sandbox or a scene), with the player menu
//! (`menu`: brush, scenes, pause, play and speed, saving and sharing scenes); and the implementation
//! zoo of the same model (`zoo`).
//!
//! The player menu is player-facing; the config panel is the dev side: the view, every constant, how the
//! play field runs, and Debug's readout.
//!
//! Native: `cargo run -p sand [-- --demo [concept] [notch]]`; the harness: `cargo run -p sand -- strip ...`. Web:
//! `trunk serve` from this folder, with `?demo` to start in the zoo.

mod field;
#[cfg(not(target_arch = "wasm32"))]
mod harness;
mod look;
mod matter;
mod menu;
mod overlay;
mod profiles;
// The harness, which is native only, uses more of it than the game does.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod scene;
mod snapshot;
mod view;
mod zoo;

use engine::{App, Frame, Gpu, Input, Schema, Screen, Shapes, Tunable, Tuner};

use crate::field::{Brush, Field, SPEEDS, Settings, Source};
use crate::look::{EDGES, LATTICES, Look, SHAPES, SOURCES};
use crate::menu::{Action, Menu};
use crate::scene::Start;

const SPEED_NAMES: [&str; 5] = ["0.25x", "0.5x", "1x", "2x", "4x"];

/// The config panel's views, and which one is the zoo.
const VIEWS: &[&str] = &["Play field", "Zoo"];
const ZOO: usize = 1;

/// What the colour of matter says.
const COLOURINGS: &[&str] = &["Mass", "Motion"];

/// What the player can paint with: each mass, walls, and the eraser.
fn brushes() -> Vec<(&'static str, Option<u32>, Brush)> {
    let pours = matter::MATTER.iter().map(|&(mass, name, colour)| (name, Some(colour), Brush::Matter(mass)));
    pours.chain([("Wall", None, Brush::Wall), ("Erase", None, Brush::Erase)]).collect()
}

#[derive(Clone)]
pub struct Config {
    pub look: Look,
    /// Which of `COLOURINGS`, and whether the momentum that cells passed on lately is drawn too.
    pub motion: usize,
    pub flow: bool,
    pub glow: f32,
    pub fades: f32,
    pub constants: v4::Constants,
    pub rate: f32,
    pub brush_rate: f32,
    pub brush_spread: f32,
    pub white_at: f32,
    pub columns: f32,
    pub rows: f32,
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            look: Look::default(),
            motion: 0,
            flow: false,
            glow: 1.0,
            fades: 0.92,
            constants: scene::sandbox().physics.constants,
            rate: 60.0,
            brush_rate: 30.0,
            brush_spread: 0.7,
            white_at: 0.25,
            columns: scene::SANDBOX.0 as f32,
            rows: scene::SANDBOX.1 as f32,
            debug: false,
        }
    }
}

impl Config {
    /// The dev-side values the play field runs with.
    pub fn settings(&self) -> Settings {
        Settings {
            constants: self.constants,
            rate: self.rate.max(0.1),
            brush_rate: self.brush_rate,
            brush_spread: self.brush_spread,
            white_at: self.white_at,
            debug: self.debug,
            look: self.look,
            sandbox: (self.columns.max(3.0) as usize, self.rows.max(3.0) as usize),
            motion: self.motion == 1,
            flow: self.flow,
            glow: self.glow,
            fades: self.fades,
        }
    }
}

impl Tunable for Config {
    const KEY: &'static str = "sand-v4";

    fn schema(s: &mut Schema<Self>) {
        s.views(VIEWS);
        s.group("Rendering: view")
            .choice("motion", "Colour shows", COLOURINGS, |c| &mut c.motion)
            .float("white_at", "Speed shown white", "cells/phase", 0.001..=2.0, 0.001, |c| &mut c.white_at)
            .toggle("flow", "Show momentum flow", |c| &mut c.flow)
            .float("glow", "Flow brightness", "×", 0.0..=100.0, 0.1, |c| &mut c.glow)
            .float("fades", "Flow lingers", "", 0.0..=1.0, 0.005, |c| &mut c.fades);
        s.group("Rendering: matter")
            .choice("source", "Matter from", SOURCES, |c| &mut c.look.source)
            .float("matter", "Matter over", "", 0.0..=5.0, 0.01, |c| &mut c.look.dense)
            .float("shade", "Thin matter fades", "", 0.0..=1.0, 0.01, |c| &mut c.look.shade);
        s.group("Rendering: regions")
            .choice("shape", "Shape", SHAPES, |c| &mut c.look.shape)
            .float("fine", "Regions a cell", "", 0.05..=128.0, 0.05, |c| &mut c.look.fine)
            .toggle("offset", "Offset squares", |c| &mut c.look.offset)
            .toggle("square", "True squares", |c| &mut c.look.square);
        s.group("Rendering: edges")
            .choice("edges", "Edges", EDGES, |c| &mut c.look.edges)
            .float("round", "Rounding", "", 0.0..=1.0, 0.01, |c| &mut c.look.round)
            .float("soft", "Softness", "cells", 0.0..=3.0, 0.01, |c| &mut c.look.soft);
        s.group("Rendering: balls")
            .toggle("ball_fields", "Sized by density", |c| &mut c.look.ball_fields)
            .float("ball", "Ball size", "×", 0.01..=10.0, 0.01, |c| &mut c.look.ball)
            .float("ball_power", "Or by mass, power", "", -3.0..=3.0, 0.05, |c| &mut c.look.ball_power)
            .float("blend", "Flow together", "cells", 0.0..=5.0, 0.01, |c| &mut c.look.blend)
            .toggle("blend_all", "Colours merge", |c| &mut c.look.blend_all);
        s.group("Rendering: lattice")
            .choice("lattice", "Lattice", LATTICES, |c| &mut c.look.lattice)
            .float("lattice_size", "Size", "cells", 0.001..=0.5, 0.001, |c| &mut c.look.lattice_size)
            .float("lattice_opacity", "Opacity", "", 0.0..=1.0, 0.01, |c| &mut c.look.lattice_opacity)
            .toggle("lattice_over", "Over the matter", |c| &mut c.look.lattice_over)
            .float("outline", "Field outline", "cells", 0.0..=0.5, 0.005, |c| &mut c.look.outline);
        s.group("Simulation: physics")
            .float("gravity", "Gravity", "", -0.5..=0.5, 0.0001, |c| &mut c.constants.gravity)
            .float("drag", "Drag (moving)", "", 0.0..=1.0, 0.0005, |c| &mut c.constants.drag)
            .float("friction", "Friction (turning)", "", 0.0..=1.0, 0.001, |c| &mut c.constants.friction)
            .float("heavier", "Heavier turning", "", -5.0..=5.0, 0.1, |c| &mut c.constants.heavier)
            .float("dense", "Too dense over", "", 0.001..=100.0, 0.001, |c| &mut c.constants.dense)
            .float("turn", "Capacity to turn", "cells/phase", 0.0..=1.0, 0.001, |c| &mut c.constants.turn)
            .float("room", "Room to a packet", "cells", 0.0..=1.0, 0.005, |c| &mut c.constants.room)
            .float("contentment", "Contentment", "", 0.0..=0.1, 0.0001, |c| &mut c.constants.contentment)
            .toggle("transfer", "Pass momentum on", |c| &mut c.constants.transfer);
        s.group("Simulation: speed").float("rate", "Phases a second", "/s", 0.1..=2000.0, 0.1, |c| &mut c.rate);
        s.group("Simulation: sandbox size")
            .float("columns", "Columns", "", 3.0..=400.0, 1.0, |c| &mut c.columns)
            .float("rows", "Rows", "", 3.0..=400.0, 1.0, |c| &mut c.rows);
        s.group("Brush").float("brush_rate", "Brush pours", "/s", 0.1..=2000.0, 0.1, |c| &mut c.brush_rate).float(
            "brush_spread",
            "Brush spread",
            "cells",
            0.0..=30.0,
            0.05,
            |c| &mut c.brush_spread,
        );
        s.group("Debug").toggle("debug", "Readout of energy", |c| &mut c.debug);
    }

    fn presets() -> Vec<(&'static str, Self)> {
        profiles::all()
    }
}

struct Game {
    tuner: Tuner<Config>,
    /// Draws the play field, once the GPU is there.
    painter: Option<look::Painter>,
    /// The zoo and where it sits.
    zoo: zoo::Zoo,
    zoo_areas: Option<zoo::Areas>,
    /// The play field, and the player menu beside it.
    field: Field,
    menu: Menu,
    brush: usize,
    /// The scenes saved on this device.
    saved: Vec<Start>,
    screen: Screen,
}

impl Game {
    fn new(tuner: Tuner<Config>) -> Self {
        Self {
            tuner,
            painter: None,
            zoo: zoo::Zoo::default(),
            zoo_areas: None,
            field: Field::default(),
            menu: Menu::default(),
            brush: 0,
            saved: snapshot::saved(),
            screen: Screen::new(engine::glam::Vec2::new(800.0, 600.0), 1.0),
        }
    }

    /// Whether the view shows the zoo: every concept of the model, from `v4`'s own data.
    fn zoo_shown(&self) -> bool {
        self.tuner.view == ZOO
    }

    fn arrange(&mut self, frame: &Frame) {
        self.screen = frame.screen();
        if self.zoo_shown() {
            let a = self.zoo.areas(self.screen);
            self.zoo.arrange(&a);
            self.zoo_areas = Some(a);
        }
    }

    /// Every scene the player can load: the sandbox, the scenes, then saved ones.
    fn sources(&self) -> Vec<Source> {
        let mut out = vec![Source::Sandbox];
        out.extend(scene::ALL.iter().map(Source::Scene));
        out.extend(self.saved.iter().cloned().map(Source::Saved));
        out
    }

    fn act(&mut self, action: Action) {
        let g = &mut self.field;
        match action {
            Action::Pause => g.paused = !g.paused,
            Action::Step => g.step = true,
            Action::Speed => g.speed = (g.speed + 1) % SPEEDS.len(),
            Action::Restart => g.restart(),
            Action::Loop => g.looping = !g.looping,
            Action::Brush(k) => self.brush = k,
            Action::Scenes => self.menu.scenes_open = !self.menu.scenes_open,
            Action::Load(k) => {
                if let Some(source) = self.sources().into_iter().nth(k) {
                    self.field.load(source);
                    self.menu.scenes_open = false;
                }
            }
            Action::Save => {
                if let Some(s) = g.snapshot() {
                    let name = snapshot::save(s);
                    self.saved = snapshot::saved();
                    if let Some(s) = self.saved.iter().find(|s| s.name == name) {
                        self.field.source = Source::Saved(s.clone());
                    }
                    self.menu.note = Some((format!("Saved as {name}"), 2.0));
                }
            }
            Action::Copy => {
                if let Some(s) = g.snapshot() {
                    snapshot::copy(&snapshot::to_text(&s));
                    self.menu.note = Some(("Copied the scene".into(), 2.0));
                }
            }
            Action::Paste => match snapshot::paste().as_deref().and_then(snapshot::from_text) {
                Some(s) => {
                    self.menu.note = Some((format!("Loaded {}", s.name), 2.0));
                    self.field.load(Source::Saved(s));
                }
                None => self.menu.note = Some(("That isn't a scene".into(), 2.0)),
            },
            Action::Forget => {
                if let Source::Saved(s) = &g.source {
                    snapshot::forget(&s.name);
                    self.saved = snapshot::saved();
                    self.menu.note = Some((format!("Forgot {}", s.name), 2.0));
                    self.field.load(Source::Sandbox);
                }
            }
        }
    }
}

impl App for Game {
    fn input(&mut self, input: Input, _frame: &Frame) {
        if self.zoo_shown() {
            let a = self.zoo_areas.unwrap_or_else(|| self.zoo.areas(self.screen));
            self.zoo.input(input, &a);
            return;
        }
        match input {
            Input::Pointer(p) => match self.menu.pointer(p) {
                Some(Some(action)) => self.act(action),
                Some(None) => {}
                None => self.field.pointer(p),
            },
            Input::Secondary(_) => self.field.cancel(),
            _ => {}
        }
    }

    fn update(&mut self, dt: f32) {
        if self.zoo_shown() {
            self.zoo.advance(dt);
            return;
        }
        let settings = self.tuner.current.settings();
        self.field.advance(brushes()[self.brush].2, &settings, dt);
        self.menu.tick(dt);
    }

    fn frame(&mut self, frame: &Frame, shapes: &mut Shapes) {
        self.arrange(frame);
        let s = self.screen;
        if self.zoo_shown() {
            let a = self.zoo_areas.unwrap_or_else(|| self.zoo.areas(s));
            self.zoo.draw(shapes, &a, s);
            return;
        }
        let area = self.menu.field_area(s);
        self.field.draw(shapes, area, s, &self.tuner.current.settings());
        let sources = self.sources();
        let names: Vec<String> = sources.iter().map(|x| x.name().to_string()).collect();
        let current = sources.iter().position(|x| x.is(&self.field.source));
        let scene = self.field.source.name().to_string();
        let brushes: Vec<_> = brushes().into_iter().map(|(name, colour, _)| (name, colour)).collect();
        let state = menu::State {
            paused: self.field.paused,
            speed: SPEED_NAMES[self.field.speed.min(SPEED_NAMES.len() - 1)],
            looping: self.field.looping,
            brushes: &brushes,
            brush: self.brush,
            scene: &scene,
            scenes: &names,
            current,
            saved: matches!(self.field.source, Source::Saved(_)),
        };
        self.menu.draw(shapes, s, &state);
    }

    fn gpu_init(&mut self, gpu: &Gpu) {
        self.painter = Some(look::Painter::new(gpu));
    }

    fn gpu_frame(
        &mut self,
        gpu: &Gpu,
        encoder: &mut engine::wgpu::CommandEncoder,
        target: &engine::wgpu::TextureView,
        _frame: &Frame,
    ) -> bool {
        match &self.painter {
            Some(painter) if !self.zoo_shown() && !self.field.picture.is_empty() => {
                painter.paint(gpu, encoder, target, &self.field.picture);
                true
            }
            _ => false,
        }
    }

    fn config(&mut self) -> Option<&mut dyn engine::tune::Config> {
        Some(&mut self.tuner)
    }

    fn config_actions(&mut self, ui: &mut engine::egui::Ui) {
        // v1 is deployed beside the game, at /phosphor/ (see .github/workflows/pages.yml).
        #[cfg(target_arch = "wasm32")]
        if ui.button("Phosphor Sand").clicked()
            && let Some(window) = web_sys::window()
        {
            let _ = window.location().set_href(PHOSPHOR_SAND);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = ui;
    }
}

/// Where the config panel's Phosphor Sand button goes: v1, deployed beside the game.
#[cfg(target_arch = "wasm32")]
const PHOSPHOR_SAND: &str = "phosphor/";

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.first().is_some_and(|a| a == "strip") {
            std::process::exit(harness::main(&args));
        }
    }
    let mut tuner: Tuner<Config> = Tuner::new();
    #[cfg(target_arch = "wasm32")]
    let demo = web_sys::window().and_then(|w| w.location().search().ok()).is_some_and(|q| q.contains("demo"));
    #[cfg(not(target_arch = "wasm32"))]
    let demo = std::env::args().any(|a| a == "--demo");
    if demo {
        tuner.view = ZOO;
    }
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut game = Game::new(tuner);
    // `--demo <concept> [notch]` opens the zoo there, for a look at one exhibit.
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut args = std::env::args().skip_while(|a| a != "--demo").skip(1);
        if let Some(name) = args.next() {
            game.zoo.open(&name, args.next().and_then(|n| n.parse().ok()));
        }
    }
    // `--scene <name>` opens the play field on a scene.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(name) = std::env::args().skip_while(|a| a != "--scene").nth(1)
        && let Some(s) = scene::ALL.iter().find(|s| s.name.eq_ignore_ascii_case(&name))
    {
        game.field.load(Source::Scene(s));
    }
    // `--profile <name>` starts from the first built-in profile whose name has that in it.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(name) = std::env::args().skip_while(|a| a != "--profile").nth(1) {
        match profiles::all().into_iter().find(|(n, _)| n.contains(&name)) {
            Some((_, values)) => game.tuner.current = values,
            None => eprintln!("no profile named {name}"),
        }
    }
    // `--set "fine = 8; edges = 1"` sets values of the config, by the names its Copy gives them.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(values) = std::env::args().skip_while(|a| a != "--set").nth(1) {
        game.tuner.apply_text(&values.replace(';', "\n"));
    }
    engine::run(game);
}
