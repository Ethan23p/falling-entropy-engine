//! Falling Entropy Engine: the play field (`v3grid`: the grid and sub-cell model, an empty sandbox
//! or a scene), with the player menu (`menu`: brush, scenes, pause, play and speed, saving and
//! sharing scenes); and the implementation zoo of the v4 model (`zoo`).
//!
//! The player menu is player-facing; the config panel is the dev side: the view, every physics
//! value, how the play field runs, and Debug's readout.
//!
//! Native: `cargo run -p sand [-- --demo [concept] [notch]]`; the harness: `cargo run -p sand -- strip ...`. Web:
//! `trunk serve` from this folder, with `?demo` to start in the zoo.

#[cfg(not(target_arch = "wasm32"))]
mod harness;
mod menu;
mod overlay;
mod snapshot;
mod v3grid;
mod view;
mod zoo;

use engine::{App, Frame, Input, Schema, Screen, Shapes, Tunable, Tuner};
use v3::grid::{AIR, CAPACITY, Physics, SAND, SLATE, WATER};
use v3::scene::{AIR_COLOUR, SAND_COLOUR, SLATE_COLOUR, Scene, WATER_COLOUR};

use crate::menu::{Action, Menu};
use crate::snapshot::Snapshot;
use crate::v3grid::{GridGame, Look, SPEEDS, Settings, Source};

/// The brush's matters: name, mass and colour.
const BRUSHES: [(&str, f32, u32); 4] = [
    ("Sand", SAND, SAND_COLOUR),
    ("Water", WATER, WATER_COLOUR),
    ("Air", AIR, AIR_COLOUR),
    ("Slate", SLATE, SLATE_COLOUR),
];
const BRUSH_NAMES: [&str; 4] = ["Sand", "Water", "Air", "Slate"];
const SPEED_NAMES: [&str; 5] = ["0.25x", "0.5x", "1x", "2x", "4x"];

#[derive(Clone)]
pub struct Config {
    pub view: usize,
    pub shade: bool,
    pub rate: f32,
    pub brush_rate: i32,
    pub brush_spread: f32,
    pub gravity: f32,
    pub burn: f32,
    pub still: f32,
    pub still_most: f32,
    pub rounds: i32,
    pub bets: i32,
    pub surface_keep_on: bool,
    pub surface_keep: f32,
    pub equal_keep_on: bool,
    pub equal_keep: f32,
    pub unequal_keep_on: bool,
    pub unequal_keep: f32,
    pub scatter: bool,
    pub scatter_cone: f32,
    pub scatter_at: f32,
    pub disperse_on: bool,
    pub redirect_surfaces: bool,
    pub disperse: i32,
    pub curl: i32,
    pub sensitivity: i32,
    pub capacity: i32,
    pub look: Look,
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        let p = Physics::new(SANDBOX_COLUMNS, SANDBOX_ROWS);
        Self {
            view: 0,
            shade: false,
            rate: 30.0,
            brush_rate: 3,
            brush_spread: 0.7,
            gravity: p.gravity,
            burn: p.burn,
            still: p.still,
            still_most: p.still_most,
            rounds: p.rounds as i32,
            bets: p.bets as i32,
            surface_keep_on: false,
            surface_keep: 1.0,
            equal_keep_on: true,
            equal_keep: 1.0,
            unequal_keep_on: false,
            unequal_keep: 1.0,
            scatter: true,
            scatter_cone: p.scatter,
            scatter_at: p.scatter_at,
            disperse_on: true,
            redirect_surfaces: false,
            disperse: (p.disperse * 100.0).round() as i32,
            curl: p.curl.to_degrees().round() as i32,
            sensitivity: (p.sensitivity * 100.0).round() as i32,
            capacity: CAPACITY as i32,
            look: Look::default(),
            debug: false,
        }
    }
}

const SANDBOX_COLUMNS: u32 = v3grid::SANDBOX.0;
const SANDBOX_ROWS: u32 = v3grid::SANDBOX.1;

impl Config {
    /// Whether the view shows the zoo: every concept of the v4 model, from `v4`'s own data.
    pub fn zoo(&self) -> bool {
        self.view == 1
    }

    /// The dev-side values the play field runs with.
    pub fn settings(&self) -> Settings {
        let mut p = Physics::new(SANDBOX_COLUMNS, SANDBOX_ROWS);
        p.gravity = self.gravity;
        p.burn = self.burn;
        p.still = self.still;
        p.still_most = self.still_most;
        p.rounds = self.rounds.max(0) as usize;
        p.bets = self.bets.max(0) as usize;
        let set = |on: bool, v: f32| if on { v.clamp(0.0, 1.0) } else { -1.0 };
        p.surface_keep = set(self.surface_keep_on, self.surface_keep);
        p.equal_keep = set(self.equal_keep_on, self.equal_keep);
        p.unequal_keep = set(self.unequal_keep_on, self.unequal_keep);
        p.scatter = if self.scatter { self.scatter_cone } else { 0.0 };
        p.scatter_at = self.scatter_at;
        p.disperse = if self.disperse_on { self.disperse as f32 / 100.0 } else { 0.0 };
        p.curl = (self.curl as f32).to_radians();
        p.sensitivity = self.sensitivity as f32 / 100.0;
        p.redirect_surfaces = self.redirect_surfaces;
        p.capacity = self.capacity.max(1) as usize;
        Settings {
            physics: p,
            rate: self.rate.max(0.1),
            brush_rate: self.brush_rate.max(0) as u32,
            brush_spread: self.brush_spread,
        }
    }
}

impl Tunable for Config {
    const KEY: &'static str = "sand";

    fn schema(s: &mut Schema<Self>) {
        s.group("View").choice("view", "View", &["Play field", "Zoo"], |c| &mut c.view).toggle(
            "shade",
            "Momentum shading: darker with none, lighter with the most on screen (up to 40%)",
            |c| &mut c.shade,
        );
        s.group("Momentum view (menu: Motion, Flow)")
            .float("white_at", "Motion: speed drawn white", "cells/phase", 0.005..=10.0, 0.005, |c| {
                &mut c.look.white_at
            })
            .toggle("velocity_lines", "Motion: velocity lines", |c| &mut c.look.velocity_lines)
            .float("velocity_reach", "Motion: velocity lines reach", "phases", 0.1..=30.0, 0.1, |c| {
                &mut c.look.velocity_reach
            })
            .toggle("flow_collisions", "Flow: foreseen collisions (cyan)", |c| &mut c.look.collisions)
            .toggle("flow_surfaces", "Flow: presses into surfaces (amber)", |c| &mut c.look.surfaces)
            .toggle("flow_burn", "Flow: burn (red dots)", |c| &mut c.look.burn)
            .float("flow_scale", "Flow: arrow length per unit of momentum", "cells", 0.01..=20.0, 0.01, |c| {
                &mut c.look.scale
            })
            .float("flow_most", "Flow: most momentum an arrow shows", "", 0.01..=100.0, 0.01, |c| &mut c.look.most)
            .float("flow_least", "Flow: least momentum worth drawing", "", 0.0..=5.0, 0.001, |c| &mut c.look.least)
            .float("flow_width", "Flow: arrow width", "cells", 0.002..=1.0, 0.002, |c| &mut c.look.width)
            .float("flow_opacity", "Flow: opacity", "", 0.0..=1.0, 0.01, |c| &mut c.look.opacity)
            .float("flow_burn_size", "Flow: burn dot size", "", 0.01..=3.0, 0.01, |c| &mut c.look.burn_size);
        s.group("Play field")
            .float("rate", "Phases a second at 1×", "/s", 0.1..=240.0, 0.1, |c| &mut c.rate)
            .int("brush_rate", "Brush: packets a held touch adds each phase", "", 0..=50, |c| &mut c.brush_rate)
            .float("brush_spread", "Brush: how far they spread", "cells", 0.0..=10.0, 0.05, |c| &mut c.brush_spread);
        s.group("Physics (a scene's own values win)")
            .float("gravity", "Gravity: velocity granted each phase", "", 0.0..=2.0, 0.001, |c| &mut c.gravity)
            .float("burn", "Burn: drag and friction's master rate", "", 0.0..=10.0, 0.005, |c| &mut c.burn)
            .float("still", "Contentment: content under this × mass", "", 0.0..=5.0, 0.005, |c| &mut c.still)
            .float("still_most", "Contentment: at most, for any mass", "", 0.0..=10.0, 0.005, |c| &mut c.still_most)
            .int("rounds", "Collisions: rounds the cells foresee a phase", "", 0..=64, |c| &mut c.rounds)
            .int("bets", "Expected positions: times the cells settle their bets", "", 0..=32, |c| &mut c.bets)
            .int("capacity", "Packets a cell can cache", "", 1..=512, |c| &mut c.capacity);
        s.group("Restitution (off: by mass, the keep)")
            .toggle("surface_keep_on", "Surfaces: set how much comes back", |c| &mut c.surface_keep_on)
            .float("surface_keep", "Surfaces: share that comes back", "", 0.0..=1.0, 0.01, |c| &mut c.surface_keep)
            .toggle("equal_keep_on", "Equal masses: set the restitution", |c| &mut c.equal_keep_on)
            .float("equal_keep", "Equal masses: restitution", "", 0.0..=1.0, 0.01, |c| &mut c.equal_keep)
            .toggle("unequal_keep_on", "Unequal masses: set the restitution", |c| &mut c.unequal_keep_on)
            .float("unequal_keep", "Unequal masses: restitution", "", 0.0..=1.0, 0.01, |c| &mut c.unequal_keep);
        s.group("Collisions")
            .toggle("scatter", "Scatter: a strong collision's line swings within a cone", |c| &mut c.scatter)
            .float("scatter_cone", "Scatter: the cone's half-width", "rad", 0.0..=std::f32::consts::PI, 0.01, |c| {
                &mut c.scatter_cone
            })
            .float("scatter_at", "Scatter: strength that swings half the cone", "", 0.001..=20.0, 0.005, |c| {
                &mut c.scatter_at
            })
            .toggle("disperse_on", "Disperse: some collisions push along a swung line", |c| &mut c.disperse_on)
            .int("disperse", "Disperse: share of collisions swung", "%", 0..=100, |c| &mut c.disperse)
            .int("curl", "Curl: how far that line swings off the collision", "°", 0..=80, |c| &mut c.curl)
            .int(
                "sensitivity",
                "Sensitivity: how surely it swings toward less momentum (0 = either way)",
                "%",
                0..=100,
                |c| &mut c.sensitivity,
            );
        s.group("Redirect (scatter and disperse beyond the cells' collisions)").toggle(
            "redirect_surfaces",
            "Bounces off surfaces and slate swing too",
            |c| &mut c.redirect_surfaces,
        );
        s.group("Debug").toggle("debug", "Show the readout: what's running, how fast, what was lost", |c| &mut c.debug);
    }
}

struct Game {
    tuner: Tuner<Config>,
    /// The zoo and where it sits.
    zoo: zoo::Zoo,
    zoo_areas: Option<zoo::Areas>,
    /// The play field, and the player menu beside it.
    grid: GridGame,
    menu: Menu,
    brush: usize,
    /// The scenes saved on this device.
    saved: Vec<Snapshot>,
    screen: Screen,
}

impl Game {
    fn new(tuner: Tuner<Config>) -> Self {
        Self {
            tuner,
            zoo: zoo::Zoo::default(),
            zoo_areas: None,
            grid: GridGame::default(),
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

    /// Every scene the player can load: the sandbox, the troubleshooting scenes, then saved ones.
    fn sources(&self) -> Vec<Source> {
        let mut out = vec![Source::Sandbox];
        out.extend(Scene::ALL.iter().map(|&s| Source::Scene(s)));
        out.extend(self.saved.iter().cloned().map(Source::Saved));
        out
    }

    fn act(&mut self, action: Action) {
        let g = &mut self.grid;
        match action {
            Action::Pause => g.paused = !g.paused,
            Action::Step => g.step = true,
            Action::Colours => g.motion = false,
            Action::Motion => g.motion = true,
            Action::Flow => g.flow = !g.flow,
            Action::Speed => g.speed = (g.speed + 1) % SPEEDS.len(),
            Action::Restart => g.restart(),
            Action::Loop => g.looping = !g.looping,
            Action::Brush(k) => self.brush = k.min(BRUSHES.len() - 1),
            Action::Scenes => self.menu.scenes_open = !self.menu.scenes_open,
            Action::Load(k) => {
                if let Some(source) = self.sources().into_iter().nth(k) {
                    self.grid.load(source);
                    self.menu.scenes_open = false;
                }
            }
            Action::Save => {
                if let Some(s) = g.snapshot() {
                    let name = snapshot::save(s);
                    self.saved = snapshot::saved();
                    if let Some(s) = self.saved.iter().find(|s| s.name == name) {
                        self.grid.source = Source::Saved(s.clone());
                    }
                    self.menu.note = Some((format!("Saved as {name}"), 2.0));
                }
            }
            Action::Copy => {
                if let Some(s) = g.snapshot() {
                    snapshot::copy(&s.to_text());
                    self.menu.note = Some(("Copied the scene".into(), 2.0));
                }
            }
            Action::Paste => match snapshot::paste().as_deref().and_then(Snapshot::from_text) {
                Some(s) => {
                    self.menu.note = Some((format!("Loaded {}", s.name), 2.0));
                    self.grid.load(Source::Saved(s));
                }
                None => self.menu.note = Some(("That isn't a scene".into(), 2.0)),
            },
            Action::Forget => {
                if let Source::Saved(s) = &g.source {
                    snapshot::forget(&s.name);
                    self.saved = snapshot::saved();
                    self.menu.note = Some((format!("Forgot {}", s.name), 2.0));
                    self.grid.load(Source::Sandbox);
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
                None => self.grid.pointer(p),
            },
            Input::Secondary(_) => self.grid.cancel(),
            _ => {}
        }
    }

    fn update(&mut self, dt: f32) {
        let c = &self.tuner.current;
        if c.zoo() {
            self.zoo.advance(dt);
            return;
        }
        let (_, mass, colour) = BRUSHES[self.brush];
        let settings = c.settings();
        self.grid.advance((mass, colour), settings, dt);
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
        let c = &self.tuner.current;
        let (debug, shade, look) = (c.debug, c.shade, c.look);
        self.grid.draw(shapes, area, s, debug, shade, look);
        let sources = self.sources();
        let names: Vec<String> = sources.iter().map(Source::name).collect();
        let current = sources.iter().position(|x| *x == self.grid.source);
        let scene = self.grid.source.name();
        let state = menu::State {
            paused: self.grid.paused,
            speed: SPEED_NAMES[self.grid.speed.min(SPEED_NAMES.len() - 1)],
            looping: self.grid.looping,
            brushes: &BRUSH_NAMES,
            brush: self.brush,
            motion: self.grid.motion,
            flow: self.grid.flow,
            scene: &scene,
            scenes: &names,
            current,
            saved: matches!(self.grid.source, Source::Saved(_)),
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
    engine::run(game);
}
