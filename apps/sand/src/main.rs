//! Falling Entropy Engine: the grid play field (`v3grid`: the grid and sub-cell model running a
//! scene), the earlier packet play field, a lattice of nodes holding headless packets (`v3game`, on
//! the GPU in `v3packets` or by the CPU reference), and the zoo of the grid model's entities
//! (`v3zoo`).
//!
//! The config panel picks the view, the grid scene, the packet play field and its packets, and the rules of colour
//! meetings; Debug shows the readout of what's running.
//!
//! Native: `cargo run -p sand [-- --demo]`; the harness: `cargo run -p sand -- strip ...`. Web: `trunk serve` from this folder, with `?demo` to
//! start in the zoo.

#[cfg(not(target_arch = "wasm32"))]
mod harness;
mod overlay;
mod v3game;
mod v3grid;
mod v3packets;
mod v3zoo;
mod view;

use std::sync::LazyLock;

use engine::{App, Frame, Gpu, Input, Schema, Screen, Shapes, Tunable, Tuner, wgpu};

static LEVEL_NAMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| v3game::level_names().into_iter().map(|n| &*n.leak()).collect());
static SCENE_NAMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| v3::scene::Scene::ALL.iter().map(|s| s.name()).collect());
static DENSITY_NAMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| v3game::density_names().into_iter().map(|n| &*n.leak()).collect());

#[derive(Clone)]
pub struct Config {
    pub view: usize,
    pub scene: usize,
    pub brush: usize,
    pub version: usize,
    pub v3_field: usize,
    pub v3_level: usize,
    pub v3_density: usize,
    pub v3_passes: i32,
    pub v3_convert: i32,
    pub v3_collide: bool,
    pub shade: bool,
    pub scatter: bool,
    pub disperse_on: bool,
    pub disperse: i32,
    pub curl: i32,
    pub sensitivity: i32,
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            view: 0,
            scene: 0,
            brush: 0,
            version: 0,
            v3_field: 1,
            v3_level: 3,
            v3_density: 5,
            v3_passes: 0,
            v3_convert: 25,
            v3_collide: true,
            shade: false,
            scatter: true,
            disperse_on: true,
            disperse: (v3::grid::DISPERSE * 100.0).round() as i32,
            curl: v3::grid::CURL.to_degrees().round() as i32,
            sensitivity: (v3::grid::SENSITIVITY * 100.0).round() as i32,
            debug: false,
        }
    }
}

impl Config {
    /// Whether the view shows the zoo: the conceptual model's entities, from `v3`'s own data.
    pub fn zoo(&self) -> bool {
        self.view == 2
    }

    /// Whether the view shows the grid play field (the grid model running a scene).
    pub fn grid(&self) -> bool {
        self.view == 0
    }

    /// The scene the grid play field runs.
    pub fn scene(&self) -> v3::scene::Scene {
        v3::scene::Scene::ALL[self.scene.min(v3::scene::Scene::ALL.len() - 1)]
    }

    /// The brush's matter: its mass and colour.
    pub fn matter(&self) -> (f32, u32) {
        use v3::grid::{AIR, SAND, SLATE, WATER};
        use v3::scene::{AIR_COLOUR, SAND_COLOUR, SLATE_COLOUR, WATER_COLOUR};
        [(SAND, SAND_COLOUR), (WATER, WATER_COLOUR), (AIR, AIR_COLOUR), (SLATE, SLATE_COLOUR)][self.brush.min(3)]
    }

    /// How packets show the momentum they carry.
    /// The collision knobs the grid play field applies to whatever scene runs.
    pub fn knobs(&self) -> v3grid::Knobs {
        v3grid::Knobs {
            scatter: self.scatter,
            disperse: if self.disperse_on { self.disperse as f32 / 100.0 } else { 0.0 },
            curl: (self.curl as f32).to_radians(),
            sensitivity: self.sensitivity as f32 / 100.0,
        }
    }

    /// Whether the CPU reference runs the play field instead of the GPU.
    pub fn cpu(&self) -> bool {
        self.version == 1
    }
}

impl Tunable for Config {
    const KEY: &'static str = "sand";

    fn schema(s: &mut Schema<Self>) {
        s.group("View")
            .choice("view", "View", &["Grid play field", "Packet play field (v3.07)", "Zoo"], |c| &mut c.view)
            .choice("scene", "Grid scene (restarts)", &SCENE_NAMES, |c| &mut c.scene)
            .choice(
                "brush",
                "Brush matter",
                &["Sand (mass 2)", "Water (mass 1)", "Air (mass 0.5)", "Slate (static)"],
                |c| &mut c.brush,
            )
            .toggle("shade", "Momentum shading: darker with none, lighter with the most on screen (up to 40%)", |c| {
                &mut c.shade
            })
            .choice("version", "Packet play field runs on (rebuilds)", &["GPU", "CPU reference"], |c| &mut c.version);
        s.group("Grid physics")
            .toggle("scatter", "Scatter: a strong collision's line swings within a cone", |c| &mut c.scatter)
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
        s.group("Packet play field")
            .choice("v3_field", "Play field (rebuilds)", &["Basic", "Bolt"], |c| &mut c.v3_field)
            .steps("v3_density", "Density: nodes per unit of space (rebuilds)", &DENSITY_NAMES, |c| &mut c.v3_density)
            .steps("v3_level", "Packets (rebuilds)", &LEVEL_NAMES, |c| &mut c.v3_level)
            .int("v3_passes", "Passes per frame (0 = as many as keep frames smooth)", "", 0..=64, |c| &mut c.v3_passes)
            .int("v3_convert", "odds a packet takes the next colour, among it", "%", 0..=100, |c| &mut c.v3_convert)
            .toggle("v3_collide", "packets turn away from other colours", |c| &mut c.v3_collide);
        s.group("Debug").toggle("debug", "Show the readout: what's running, how fast, what was lost", |c| &mut c.debug);
    }
}

struct Game {
    tuner: Tuner<Config>,
    /// The zoo and where it sits.
    zoo: v3zoo::Zoo3,
    zoo_areas: Option<v3zoo::Areas>,
    /// The grid play field.
    grid: v3grid::GridGame,
    /// The packet play field.
    game: v3game::Game3,
    screen: Screen,
}

impl Game {
    fn new(tuner: Tuner<Config>) -> Self {
        Self {
            tuner,
            zoo: v3zoo::Zoo3::default(),
            zoo_areas: None,
            grid: v3grid::GridGame::default(),
            game: v3game::Game3::default(),
            screen: Screen::new(engine::glam::Vec2::new(800.0, 600.0), 1.0),
        }
    }

    fn arrange(&mut self, frame: &Frame) {
        self.screen = frame.screen();
        if self.tuner.current.zoo() {
            self.zoo_areas = Some(self.zoo.areas(self.screen));
        }
    }
}

impl App for Game {
    fn input(&mut self, input: Input, _frame: &Frame) {
        if self.tuner.current.zoo() {
            let a = self.zoo_areas.unwrap_or_else(|| self.zoo.areas(self.screen));
            match input {
                Input::Tap(p) => self.zoo.tap(p, &a),
                Input::Pointer(p) => self.zoo.pointer(p, &a),
                drag => self.zoo.drag(drag, &a),
            }
            return;
        }
        let grid = self.tuner.current.grid();
        match input {
            Input::Pointer(p) if grid => self.grid.pointer(p),
            Input::Secondary(_) if grid => self.grid.cancel(),
            Input::Pointer(p) => self.game.pointer(p),
            Input::Secondary(_) => self.game.cancel(),
            _ => {}
        }
    }

    fn update(&mut self, dt: f32) {
        let c = &self.tuner.current;
        if c.zoo() {
            self.zoo.advance(dt);
        } else if c.grid() {
            self.grid.advance(c.scene(), c.matter(), c.knobs(), dt);
        }
    }

    fn frame(&mut self, frame: &Frame, shapes: &mut Shapes) {
        self.arrange(frame);
        if self.tuner.current.zoo() {
            let a = self.zoo_areas.unwrap_or_else(|| self.zoo.areas(self.screen));
            self.zoo.draw(shapes, &a, self.screen);
            return;
        }
        if self.tuner.current.grid() {
            self.grid.draw(shapes, self.screen, self.tuner.current.debug, self.tuner.current.shade);
            return;
        }
        self.game.draw(shapes, self.screen, self.tuner.current.debug);
    }

    fn gpu_frame(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        frame: &Frame,
    ) -> bool {
        self.arrange(frame);
        let c = &self.tuner.current;
        if c.zoo() || c.grid() {
            // The zoo and the grid play field draw only shapes.
            return false;
        }
        let setup = v3game::Setup {
            field: c.v3_field,
            level: c.v3_level,
            density: v3::play::DENSITIES[c.v3_density.min(v3::play::DENSITIES.len() - 1)],
            cpu: c.cpu(),
            portrait: frame.size.y > frame.size.x,
        };
        let rules =
            v3::colour::Rules { convert: (c.v3_convert.clamp(0, 100) as u32 * 65536) / 100, collide: c.v3_collide };
        let passes = c.v3_passes.max(0) as u32;
        self.game.gpu_frame(gpu, encoder, target, frame.size, self.screen, setup, rules, passes, frame.dt);
        true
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
        tuner.current.view = 2;
    }
    engine::run(Game::new(tuner));
}
