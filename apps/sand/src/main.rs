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
mod matter;
mod menu;
mod overlay;
// The harness, which is native only, uses more of it than the game does.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod scene;
mod snapshot;
mod view;
mod zoo;

use engine::{App, Frame, Input, Schema, Screen, Shapes, Tunable, Tuner};

use crate::field::{Brush, Field, HEXAGONS, SPEEDS, SQUARES, Settings, Source};
use crate::menu::{Action, Menu};
use crate::scene::Start;

const SPEED_NAMES: [&str; 5] = ["0.25x", "0.5x", "1x", "2x", "4x"];

/// The sizes of square, as in [`SQUARES`]: how wide one is.
const SQUARE_NAMES: [&str; 5] = ["1/3 cell", "1/2 cell", "1 cell", "2 cells", "3 cells"];
/// The sizes of hexagon, as in [`HEXAGONS`].
const HEXAGON_NAMES: [&str; 4] = ["1 cell", "1/2 cell", "1/3 cell", "1/4 cell"];

/// What the player can paint with: each mass, walls, and the eraser.
fn brushes() -> Vec<(&'static str, Option<u32>, Brush)> {
    let pours = matter::MATTER.iter().map(|&(mass, name, colour)| (name, Some(colour), Brush::Matter(mass)));
    pours.chain([("Wall", None, Brush::Wall), ("Erase", None, Brush::Erase)]).collect()
}

#[derive(Clone)]
pub struct Config {
    pub view: usize,
    pub constants: v4::Constants,
    pub rate: f32,
    pub brush_rate: f32,
    pub brush_spread: f32,
    pub white_at: f32,
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            view: 0,
            constants: scene::sandbox().physics.constants,
            rate: 60.0,
            brush_rate: 30.0,
            brush_spread: 0.7,
            white_at: 0.25,
            debug: false,
        }
    }
}

impl Config {
    /// Whether the view shows the zoo: every concept of the model, from `v4`'s own data.
    pub fn zoo(&self) -> bool {
        self.view == 1
    }

    /// The dev-side values the play field runs with.
    pub fn settings(&self) -> Settings {
        Settings {
            constants: self.constants,
            rate: self.rate.max(0.1),
            brush_rate: self.brush_rate,
            brush_spread: self.brush_spread,
            white_at: self.white_at,
            debug: self.debug,
        }
    }
}

impl Tunable for Config {
    const KEY: &'static str = "sand-v4";

    fn schema(s: &mut Schema<Self>) {
        s.group("View").choice("view", "View", &["Play field", "Zoo"], |c| &mut c.view).float(
            "white_at",
            "Motion: speed drawn white",
            "cells/phase",
            0.01..=0.6,
            0.01,
            |c| &mut c.white_at,
        );
        s.group("Play field")
            .float("rate", "Phases a second at 1×", "/s", 1.0..=240.0, 1.0, |c| &mut c.rate)
            .float("brush_rate", "Brush: packets a second", "/s", 1.0..=240.0, 1.0, |c| &mut c.brush_rate)
            .float("brush_spread", "Brush: how far they spread", "cells", 0.0..=5.0, 0.05, |c| &mut c.brush_spread);
        s.group("Physics (a scene's own values win)")
            .float("gravity", "Gravity: velocity granted each phase", "", 0.0..=0.03, 0.0001, |c| {
                &mut c.constants.gravity
            })
            .float("drag", "Drag: what moving costs", "", 0.0..=0.05, 0.0005, |c| &mut c.constants.drag)
            .float("friction", "Friction: what turning costs", "", 0.0..=1.0, 0.001, |c| &mut c.constants.friction)
            .float("heavier", "Friction goes by mass to the power of", "", 0.0..=3.0, 0.1, |c| &mut c.constants.heavier)
            .float("dense", "Too dense above", "", 0.05..=5.0, 0.05, |c| &mut c.constants.dense)
            .float("turn", "Capacity to turn", "cells/phase", 0.0..=0.2, 0.005, |c| &mut c.constants.turn)
            .float("room", "Too near another packet", "cells", 0.0..=0.4, 0.01, |c| &mut c.constants.room)
            .toggle("transfer", "Fields pass momentum on to their packets", |c| &mut c.constants.transfer);
        s.group("Debug")
            .toggle("debug", "Show the readout: what's running, and where the energy went", |c| &mut c.debug);
    }
}

struct Game {
    tuner: Tuner<Config>,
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
            zoo: zoo::Zoo::default(),
            zoo_areas: None,
            field: Field::default(),
            menu: Menu::default(),
            brush: 0,
            saved: snapshot::saved(),
            screen: Screen::new(engine::glam::Vec2::new(800.0, 600.0), 1.0),
        }
    }

    fn arrange(&mut self, frame: &Frame) {
        self.screen = frame.screen();
        if self.tuner.current.zoo() {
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
            Action::Colours => g.motion = false,
            Action::Motion => g.motion = true,
            Action::Flow => g.flow = !g.flow,
            Action::Shape(shape) => g.shape = shape,
            Action::Squares => g.squares = (g.squares + 1) % SQUARES.len(),
            Action::Offset => g.offset = !g.offset,
            Action::Hexagons => g.hexagons = (g.hexagons + 1) % HEXAGONS.len(),
            Action::Solid => g.solid = !g.solid,
            Action::Fields => g.fields = !g.fields,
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
        if self.tuner.current.zoo() {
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
        let c = &self.tuner.current;
        if c.zoo() {
            self.zoo.advance(dt);
            return;
        }
        let settings = c.settings();
        self.field.advance(brushes()[self.brush].2, &settings, dt);
        self.menu.tick(dt);
    }

    fn frame(&mut self, frame: &Frame, shapes: &mut Shapes) {
        self.arrange(frame);
        let s = self.screen;
        if self.tuner.current.zoo() {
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
            motion: self.field.motion,
            flow: self.field.flow,
            shape: self.field.shape,
            squares: SQUARE_NAMES[self.field.squares.min(SQUARE_NAMES.len() - 1)],
            offset: self.field.offset,
            hexagons: HEXAGON_NAMES[self.field.hexagons.min(HEXAGON_NAMES.len() - 1)],
            solid: self.field.solid,
            fields: self.field.fields,
            scene: &scene,
            scenes: &names,
            current,
            saved: matches!(self.field.source, Source::Saved(_)),
        };
        self.menu.draw(shapes, s, &state);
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
        tuner.current.view = 1;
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
    // `--draw triangles`, `--draw squares2` and `--draw hexagons1` say what packets are drawn as. The digit is the
    // size, from 0; `aligned` after it lines up the rows of squares, and `loose` leaves packed packets apart, and `fields`
    // colours by the density fields.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(how) = std::env::args().skip_while(|a| a != "--draw").nth(1) {
        let field = &mut game.field;
        let size = how.chars().find_map(|c| c.to_digit(10)).map(|n| n as usize);
        (field.offset, field.solid) = (!how.contains("aligned"), !how.contains("loose"));
        field.fields = how.contains("fields");
        if how.starts_with("triangles") {
            field.shape = field::Shape::Triangles;
        } else if how.starts_with("squares") {
            (field.shape, field.squares) = (field::Shape::Squares, size.unwrap_or(field.squares));
        } else if how.starts_with("hexagons") {
            (field.shape, field.hexagons) = (field::Shape::Hexagons, size.unwrap_or(field.hexagons));
        }
    }
    engine::run(game);
}
