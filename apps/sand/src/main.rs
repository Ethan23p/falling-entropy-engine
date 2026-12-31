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
mod ledger;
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
    let slate = [("Slate", Some(field::SLATE), Brush::Slate), ("Slab", None, Brush::Slab)];
    pours.chain(slate).chain([("Wall", None, Brush::Wall), ("Erase", None, Brush::Erase)]).collect()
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
    pub outline: usize,
    pub columns: f32,
    pub rows: f32,
    pub slab: f32,
    pub slate: f32,
    pub grain: f32,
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
            outline: scene::SANDBOX.outline,
            columns: scene::SANDBOX.columns as f32,
            rows: scene::SANDBOX.rows as f32,
            slab: 1.0,
            slate: 1.0,
            grain: scene::GRAIN,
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
            sandbox: scene::Sandbox {
                columns: self.columns.max(3.0) as usize,
                rows: self.rows.max(3.0) as usize,
                outline: self.outline,
            },
            slab: self.slab,
            slate: self.slate,
            grain: self.grain,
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
            .about("How the field is shown. Nothing in Rendering changes what happens.")
            .choice("motion", "Colour shows", COLOURINGS, |c| &mut c.motion)
            .about("Mass shows each colour as it is. Motion shows speed, from dim at rest through red to white.")
            .float("white_at", "Speed shown white", "cells/phase", 0.001..=2.0, 0.001, |c| &mut c.white_at)
            .about("With Motion: how fast counts as white. Lower it to see slow movement.")
            .toggle("flow", "Show momentum flow", |c| &mut c.flow)
            .about("Lights up cells whose packets were just passed momentum, with arrows for which way.")
            .float("glow", "Flow brightness", "×", 0.0..=100.0, 0.1, |c| &mut c.glow)
            .about("How strongly that light shows.")
            .float("fades", "Flow lingers", "", 0.0..=1.0, 0.005, |c| &mut c.fades)
            .about("How much of the light is left a phase later. At 1 it never fades.");
        s.group("Rendering: matter").about("What counts as matter when drawing.")
            .choice("source", "Matter from", SOURCES, |c| &mut c.look.source).about("The cells' density fields, or a ball for each cell or packet. Regions of a cell or larger always show whole cells.")
            .float("matter", "Matter over", "", 0.0..=5.0, 0.01, |c| &mut c.look.dense).about("How dense a place must be to be drawn as matter. Lower looks fuller. The simulation has its own limit, Too dense over.")
            .float("shade", "Thin matter fades", "", 0.0..=1.0, 0.01, |c| &mut c.look.shade).about("Lets the background show through where matter is thin. No effect with rounded edges.");
        s.group("Rendering: regions")
            .about("The tiles the picture is made of, apart from the simulation's cells.")
            .choice("shape", "Shape", SHAPES, |c| &mut c.look.shape)
            .about("What the tiles are. With Every pixel there are none, and outlines are smooth.")
            .float("fine", "Regions a cell", "", 0.05..=128.0, 0.05, |c| &mut c.look.fine)
            .about("Resolution. 3 is three tiles across a cell; under 1, each tile covers several cells.")
            .toggle("offset", "Offset squares", |c| &mut c.look.offset)
            .about("Squares only: shifts every other row by half a square, like bricks.")
            .toggle("square", "True squares", |c| &mut c.look.square)
            .about(
                "Squares only: as tall as they are wide. Off, they are a little lower, in line with the rows of cells.",
            );
        s.group("Rendering: edges").about("How the border of matter is drawn.")
            .choice("edges", "Edges", EDGES, |c| &mut c.look.edges).about("Rough shows the tiles. Rounded lets them flow together. Sloped cuts straight lines between them, like paper. The fields' own follows the true outline.")
            .float("round", "Rounding", "", 0.0..=1.0, 0.01, |c| &mut c.look.round).about("Rounded edges only: how much neighbouring tiles flow together.")
            .float("soft", "Softness", "cells", 0.0..=3.0, 0.01, |c| &mut c.look.soft).about("How far an edge fades out. No effect on rough edges.");
        s.group("Rendering: balls")
            .about("For matter drawn as balls.")
            .toggle("ball_fields", "Sized by density", |c| &mut c.look.ball_fields)
            .about("A ball ends where its own density field stops counting as matter. Off, its size goes by mass.")
            .float("ball", "Ball size", "×", 0.01..=10.0, 0.01, |c| &mut c.look.ball)
            .about("Makes every ball larger or smaller. Packets themselves are points.")
            .float("ball_power", "Or by mass, power", "", -3.0..=3.0, 0.05, |c| &mut c.look.ball_power)
            .about("With Sized by density off: at 0 all balls are alike, above it heavy ones are larger.")
            .float("blend", "Flow together", "cells", 0.0..=5.0, 0.01, |c| &mut c.look.blend)
            .about("How near balls get before they stretch into each other. At 0 they stay apart.")
            .toggle("blend_all", "Colours merge", |c| &mut c.look.blend_all)
            .about("Balls of different colours flow together too.");
        s.group("Rendering: lattice")
            .about("The simulation's cells, drawn as a pattern.")
            .choice("lattice", "Lattice", LATTICES, |c| &mut c.look.lattice)
            .about("Dots or lines that mark where the cells are.")
            .float("lattice_size", "Size", "cells", 0.001..=0.5, 0.001, |c| &mut c.look.lattice_size)
            .about("How large the dots are, or how thick the lines.")
            .float("lattice_opacity", "Opacity", "", 0.0..=1.0, 0.01, |c| &mut c.look.lattice_opacity)
            .about("How clearly the lattice shows.")
            .toggle("lattice_over", "Over the matter", |c| &mut c.look.lattice_over)
            .about("Draws the lattice on top of matter instead of behind it.")
            .float("outline", "Field outline", "cells", 0.0..=0.5, 0.005, |c| &mut c.look.outline)
            .about("A line where the field ends and around walls. At 0 there is none.");
        s.group("Simulation: physics").about("The model's constants. A scene that sets its own value keeps it.")
            .float("gravity", "Gravity", "", -0.5..=0.5, 0.0001, |c| &mut c.constants.gravity).about("The downward push every packet gets each phase. Below 0 it pulls up.")
            .float("burn", "Burn (overall)", "", 0.0..=100.0, 0.01, |c| &mut c.constants.burn).about("All resistance at once: it scales drag and friction together. At 0 nothing burns.")
            .float("drag", "Drag (moving)", "", 0.0..=1.0, 0.0001, |c| &mut c.constants.drag).about("The share of its momentum that moving costs a packet. At 0 moving is free.")
            .float("friction", "Friction (exchange)", "", 0.0..=1.0, 0.001, |c| &mut c.constants.friction).about("The tax on momentum that crosses between a packet and what it meets, paid once. Falling and turning by itself are free. Low keeps things lively, high makes landings thud.")
            .float("mass_effect", "Effect of mass", "", -5.0..=5.0, 0.1, |c| &mut c.constants.mass_effect).about("How much more heavy packets burn, in drag and friction alike. At 0 every mass burns the same share. Above it, light packets carry momentum on and heavy ones eat it.")
            .float("dense", "Too dense over", "", 0.001..=100.0, 0.001, |c| &mut c.constants.dense).about("How dense packets make a place before no other can go farther in. Slate and edges add to it. Low piles up airy, high packs tight.")
            .float("turn", "Capacity to turn", "", 0.0..=1.0, 0.001, |c| &mut c.constants.turn).about("How readily a packet goes another way than straight ahead, by chance. At 0 there is no chance. It never changes where a packet could go.")
            .float("easing", "Sense of density", "", 0.0..=100.0, 0.05, |c| &mut c.constants.easing).about("How strongly packets somewhere too dense lean toward less dense. At 0 they don't sense it, and bounce off density instead.")
            .float("full", "Mass a cell aims for", "", 0.0..=10.0, 0.05, |c| &mut c.constants.full).about("As a share of what its limit has room for. A cell with more tells the extra packets to move. No effect with the sense of density at 0.")
            .float("apart", "Same spot within", "cells", 0.0..=1.0, 0.005, |c| &mut c.constants.apart).about("Of two packets nearer than this, one is a stray and has to go. No effect with the sense of density at 0.")
            .float("spacing", "Set distance", "", 0.0..=10.0, 0.05, |c| &mut c.constants.spacing).about("How far apart a cell keeps its natives, by mass. At 1 they are as far apart as a full cell can spread them.")
            .float("nudge", "Nudge apart", "", 0.0..=10.0, 0.01, |c| &mut c.constants.nudge).about("How strongly natives closer than the set distance turn away from each other. At 0 nothing keeps them apart.")
            .toggle("follow", "Velocity follows", |c| &mut c.constants.follow).about("When a packet picks its way by the density it senses, its velocity turns that way too. Off, only its position does.")
            .float("blur", "Blur of solids", "cells", 0.0..=1.0, 0.005, |c| &mut c.constants.blur).about("How far slate, slabs and edges fade out. Up to there they add to the density of the packets, and a place is solid where it all comes to 1.")
            .float("contentment", "Contentment", "", 0.0..=0.1, 0.0001, |c| &mut c.constants.contentment).about("Slower than this, a packet comes to rest. Off at 0, as it is for now.")
            .toggle("standing", "Grant at rest", |c| &mut c.constants.standing).about("Gravity also grants momentum to a packet that is held up, so it keeps pushing down and being pushed back.")
            .toggle("transfer", "Pass momentum on", |c| &mut c.constants.transfer).about("What bounces off a density field pushes the packets that make it. Off, fields stand as firm as a wall.");
        s.group("Simulation: speed").about("How fast time goes. The physics stays the same.").float("rate", "Phases a second", "/s", 0.1..=2000.0, 0.1, |c| &mut c.rate).about("How often the whole field updates at 1x. Very high rates may be more than your device can keep up with.");
        s.group("Simulation: sandbox")
            .about("Its shape and size, taken on when it is empty or restarts. Scenes have their own.")
            .choice("play_field", "Shape", scene::OUTLINES, |c| &mut c.outline)
            .about("Straight sides at any angle, or along the cells. Bolt is a hexagon with a square in the middle. The last five have the room of your columns and rows in a shape of their own.")
            .float("columns", "Columns", "", 3.0..=400.0, 1.0, |c| &mut c.columns)
            .about("Cells across. More cells take more work each phase.")
            .float("rows", "Rows", "", 3.0..=400.0, 1.0, |c| &mut c.rows)
            .about("Cells from top to bottom.");
        s.group("Brush")
            .about("What a touch does. It adds packets and leaves the rules alone.")
            .float("brush_rate", "Brush pours", "/s", 0.1..=2000.0, 0.1, |c| &mut c.brush_rate)
            .about("How many packets a second you pour while holding.")
            .float("brush_spread", "Brush spread", "cells", 0.0..=30.0, 0.05, |c| &mut c.brush_spread)
            .about("How far from your finger they can land.")
            .float("slate", "Slate width", "cells", 0.05..=10.0, 0.05, |c| &mut c.slate)
            .about("How wide the Slate brush paints. Through slate thinner than a cell, packets feel the density on the other side.")
            .float("grain", "Slate spacing", "cells", 0.05..=1.0, 0.005, |c| &mut c.grain)
            .about("How far apart the brush lays slate packets. Farther than the blur, slate gets holes that packets slip through.")
            .float("slab", "Slab thickness", "cells", 0.05..=10.0, 0.05, |c| &mut c.slab)
            .about("How thick the Slab tool lays its one straight piece of slate.");
        s.group("Debug")
            .about("For looking into what is going on.")
            .toggle("debug", "Readout of energy", |c| &mut c.debug)
            .about("What is running, how many packets there are, and where their energy came from and went.");
    }

    fn presets() -> Vec<(&'static str, Self)> {
        profiles::all()
    }

    fn about_profile(name: &str) -> &'static str {
        profiles::about(name)
    }

    fn profile_groups(name: &str) -> &'static [&'static str] {
        profiles::groups(name)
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
        out.extend(self.saved.iter().cloned().map(|s| Source::Saved(s.into())));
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
                        self.field.source = Source::Saved(s.clone().into());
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
                    self.field.load(Source::Saved(s.into()));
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
