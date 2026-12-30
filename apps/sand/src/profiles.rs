//! Built-in profiles for the config panel: a Look for each thing the drawing can do, and a Sim for each way of
//! running the model that has been good for exercising it. Each is a change from the shipped values, and loads only
//! its own half: a Look leaves the simulation as it is, and a Sim leaves the drawing so.
//!
//! A name ends in the version its values were last set in. Changing the values of one changes its version.

use crate::Config;
use crate::look::{CELLS, CORNERS, LINES, NO_LATTICE, THIRDS};
use crate::look::{DENSITY_EDGES, HEXAGONS, NONE, PACKETS, ROUNDED, SLOPED, SQUARES, TRIANGLES};
use crate::scene::BOLT;

/// The groups of the config panel that a Look covers, and those that a Sim does.
const RENDERING: &[&str] = &[
    "Rendering: view",
    "Rendering: matter",
    "Rendering: regions",
    "Rendering: edges",
    "Rendering: balls",
    "Rendering: lattice",
];
const SIMULATION: &[&str] = &["Simulation: physics", "Simulation: speed", "Simulation: sandbox", "Brush", "Debug"];

type Change = fn(&mut Config);

const ALL: &[(&str, &str, Change)] = &[
    // How finely the same density fields are read.
    ("Look: Globules (v4.33)", "What ships: three squares a cell, read from the density fields.", |c| {
        (c.look.shape, c.look.fine) = (SQUARES, 3.0)
    }),
    ("Look: One square a cell (v4.33)", "Every cell as one square, the plainest picture of the automaton.", |c| {
        c.look.fine = 1.0
    }),
    ("Look: Big blocks (v4.33)", "One square for nine cells, in the colour with the most mass.", |c| {
        c.look.fine = 1.0 / 3.0
    }),
    ("Look: Classic CA pixels (v4.33)", "Small true squares, like a classic falling-sand game.", |c| {
        (c.look.fine, c.look.square) = (8.0, true)
    }),
    ("Look: Tiny pixels (v4.33)", "24 squares a cell: how far the resolution can go.", |c| {
        (c.look.fine, c.look.square) = (24.0, true)
    }),
    (
        "Look: Smooth fields (v4.33)",
        "No tiles. The density fields as they are, straight cuts between cells included.",
        |c| c.look.shape = NONE,
    ),
    // Regions of other shapes, and the lattices that go with them.
    ("Look: Bricks (v4.33)", "Two squares a cell, with every other row offset.", |c| {
        (c.look.fine, c.look.offset) = (2.0, true)
    }),
    ("Look: Honeycomb (v4.33)", "The cells themselves, with their outlines on top.", |c| {
        (c.look.shape, c.look.fine, c.look.lattice) = (HEXAGONS, 1.0, LINES);
        (c.look.lattice_over, c.look.lattice_size) = (true, 0.03);
    }),
    ("Look: Fine hexagons (v4.33)", "Four small hexagons across a cell.", |c| {
        (c.look.shape, c.look.fine) = (HEXAGONS, 4.0)
    }),
    ("Look: Stained glass (v4.33)", "Six triangles a cell, each with its own colour, and lines over them.", |c| {
        (c.look.shape, c.look.fine, c.look.lattice) = (TRIANGLES, 1.0, THIRDS);
        (c.look.lattice_over, c.look.lattice_size) = (true, 0.025);
    }),
    // The same regions with their edges drawn otherwise.
    ("Look: Rounded pixels (v4.33)", "The shipped squares with rounded edges.", |c| c.look.edges = ROUNDED),
    ("Look: Cut paper (v4.35)", "The shipped squares, with straight cuts from one to the next.", |c| {
        c.look.edges = SLOPED
    }),
    ("Look: Facets (v4.35)", "One hexagon a cell, joined by straight cuts at any angle.", |c| {
        (c.look.shape, c.look.fine, c.look.edges) = (HEXAGONS, 1.0, SLOPED)
    }),
    ("Look: Melted cells (v4.33)", "Rounded edges on whole cells, for one flowing body.", |c| {
        (c.look.fine, c.look.edges) = (1.0, ROUNDED)
    }),
    (
        "Look: Cells cut to fields (v4.33)",
        "The colour of whole cells, cut along the true outline of the fields.",
        |c| (c.look.fine, c.look.edges, c.look.shape) = (1.0, DENSITY_EDGES, HEXAGONS),
    ),
    ("Look: Fog (v4.33)", "Thin matter shows too, soft and see-through.", |c| {
        (c.look.shape, c.look.dense, c.look.soft, c.look.shade) = (NONE, 0.05, 0.3, 1.0);
        c.look.lattice = NO_LATTICE;
    }),
    // Balls: from marbles that keep to themselves to one gooey body.
    ("Look: Marbles (v4.33)", "A small ball for each packet, larger with mass, none of them merging.", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.0);
        (c.look.ball_fields, c.look.ball) = (false, 0.2);
    }),
    ("Look: Gooey packets (v4.33)", "A ball for each packet, sized by its density and flowing together.", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.6);
        c.look.ball = 0.75;
    }),
    ("Look: Lava lamp (v4.33)", "A ball for each cell's field, merging from far away.", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (CELLS, NONE, 1.5);
        (c.look.soft, c.look.lattice) = (0.08, NO_LATTICE);
    }),
    ("Look: Pixel goo (v4.33)", "Gooey packets, drawn in squares.", |c| {
        (c.look.source, c.look.fine, c.look.square, c.look.blend) = (PACKETS, 6.0, true, 0.6);
        c.look.ball = 0.75;
    }),
    // Looking into the model.
    (
        "Look: Cells and packets (v4.33)",
        "What the model holds: packets as points, and the cells that cache them.",
        |c| {
            (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.0);
            (c.look.ball_fields, c.look.ball, c.look.ball_power) = (false, 0.08, 0.4);
            (c.look.lattice, c.look.lattice_over, c.look.lattice_size) = (LINES, true, 0.015);
        },
    ),
    (
        "Look: Corners and outline (v4.33)",
        "Dots at the corners of cells, over the matter, and a line around the field.",
        |c| {
            (c.look.lattice, c.look.lattice_over, c.look.outline) = (CORNERS, true, 0.04);
            c.look.lattice_size = 0.05;
        },
    ),
    ("Look: Motion as heat (v4.33)", "Colour shows speed instead of mass.", |c| (c.motion, c.look.fine) = (1, 6.0)),
    ("Look: Momentum flow (v4.33)", "Shows where cells pass momentum on, and which way.", |c| {
        (c.flow, c.glow, c.fades, c.look.fine) = (true, 3.0, 0.95, 6.0)
    }),
    // The simulation.
    (
        "Sim: Heavy sinks into light (v4.34)",
        "Low costs, so most energy becomes movement. Try it with Heavy into a pool.",
        |c| {
            // The low costs that the zoo's heavy pour opens on: most energy goes into movement.
            (c.constants.friction, c.constants.drag, c.constants.dense) = (0.003, 0.001, 0.5);
        },
    ),
    ("Sim: Heavier thud (v4.33)", "Turning costs more, so heavy packets land hard and stay on top of a pool.", |c| {
        c.constants.friction = 0.01
    }),
    (
        "Sim: Every mass turns alike (v4.33)",
        "Heavy packets lose no larger share than light ones, so everything bounces more.",
        |c| c.constants.heavier = 0.0,
    ),
    ("Sim: Straight paths, no chance (v4.33)", "Every packet takes its likeliest way. Good to compare with.", |c| {
        c.constants.turn = 0.0
    }),
    ("Sim: Wide cones (v4.33)", "Packets stray much farther from straight ahead.", |c| c.constants.turn = 0.1),
    ("Sim: Fields stand firm (v4.33)", "No momentum is passed on. Heavy packets stay on top of a pool.", |c| {
        c.constants.transfer = false
    }),
    ("Sim: Roomy spots (v4.39)", "Packets make three times as much room for each other.", |c| c.constants.room = 0.3),
    ("Sim: Shared spots (v4.39)", "Packets may settle in one spot. Good to compare with.", |c| c.constants.room = 0.0),
    (
        "Sim: Shallow cells (v4.41)",
        "Cells hold a third as much, so piles are taller and collisions more common.",
        |c| (c.constants.dense, c.constants.full) = (1.0, 0.5),
    ),
    (
        "Sim: Only collisions (v4.40)",
        "Packets never turn out of a full cell by themselves. Good to compare with.",
        |c| c.constants.veer = 0.0,
    ),
    (
        "Sim: Rest as a balance (v4.46)",
        "On trial. A packet at rest keeps pushing down and is pushed back up. Watch light ones hop on top of a pool.",
        |c| c.constants.standing = true,
    ),
    (
        "Sim: Friction on contacts only (v4.46)",
        "Only passing momentum between a packet and what it meets costs friction. Being turned by gravity is free.",
        |c| c.constants.contacts = true,
    ),
    ("Sim: Airy piles (v4.33)", "Less mass fits in a cell, so piles are tall.", |c| c.constants.dense = 0.4),
    ("Sim: Exact test constants (v4.33)", "What the exact tests of the model run on: high costs, firm fields.", |c| {
        c.constants = v4::Physics::new(3, 3).constants
    }),
    (
        "Sim: No costs, nothing rests (v4.33)",
        "Free movement and turning. Unexplained energy in the readout should stay near 0.",
        |c| {
            (c.constants.friction, c.constants.drag) = (0.0, 0.0);
            c.debug = true;
        },
    ),
    ("Sim: Weightless (v4.33)", "No gravity, so what moves keeps going until it meets something.", |c| {
        c.constants.gravity = 0.0
    }),
    ("Sim: Upside down (v4.33)", "Gravity pulls up.", |c| c.constants.gravity = -c.constants.gravity),
    ("Sim: Phase by phase (v4.34)", "Four phases a second, with the readout on.", |c| {
        c.rate = 4.0;
        c.debug = true;
    }),
    ("Sim: Large sandbox (v4.33)", "Nine times the cells and a wide brush. Heavy work for a phone.", |c| {
        (c.columns, c.rows, c.brush_rate, c.brush_spread) = (84.0, 72.0, 200.0, 3.0)
    }),
    ("Sim: Bolt (v4.35)", "A sandbox with a hexagon around it and a square in its middle.", |c| c.outline = BOLT),
    ("Sim: Tiny sandbox (v4.33)", "Ten by nine cells, to watch each one closely.", |c| {
        (c.columns, c.rows, c.brush_rate) = (10.0, 9.0, 10.0)
    }),
];

pub fn all() -> Vec<(&'static str, Config)> {
    let one = |&(name, _, change): &(&'static str, &str, Change)| {
        let mut config = Config::default();
        change(&mut config);
        (name, config)
    };
    ALL.iter().map(one).collect()
}

/// What the profile of this name is for.
pub fn about(name: &str) -> &'static str {
    if name == "Shipped" {
        return "Everything as it comes. Loading it resets both the look and the simulation.";
    }
    ALL.iter().find(|p| p.0 == name).map_or("", |p| p.1)
}

/// The half of the config that a profile loads.
pub fn groups(name: &str) -> &'static [&'static str] {
    match name {
        _ if name.starts_with("Look: ") => RENDERING,
        _ if name.starts_with("Sim: ") => SIMULATION,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::tune::Tuner;

    /// The config's schema, as written.
    fn schema() -> &'static str {
        let main = include_str!("main.rs");
        let from = main.find("fn schema(").expect("the schema");
        &main[from..from + main[from..].find("fn presets(").expect("its end")]
    }

    #[test]
    fn every_group_and_option_has_a_blurb_and_a_half() {
        let count = |what: &str| schema().matches(what).count();
        let declared = [".group(", ".float(", ".toggle(", ".choice("].map(count).iter().sum::<usize>();
        assert_eq!(count(".about("), declared);
        let covered = RENDERING.iter().chain(SIMULATION);
        assert!(covered.clone().all(|g| schema().contains(&format!("\"{g}\""))));
        assert_eq!(covered.count(), count(".group("), "a group that no profile covers");
    }

    #[test]
    fn profiles_differ_fit_their_ranges_and_say_their_version() {
        let text = |config: &Config| {
            let mut tuner = Tuner::<Config>::unsaved();
            tuner.current = config.clone();
            tuner.to_text()
        };
        let mut seen = Vec::new();
        for (name, config) in all() {
            assert!(name.starts_with("Look: ") || name.starts_with("Sim: "), "{name}");
            assert!(name.contains(" (v4.") && name.ends_with(')'), "{name} has no version");
            // Only values within range come back as they were, and only those of fields the panel shows.
            let mut pasted = Tuner::<Config>::unsaved();
            pasted.apply_text(&text(&config));
            assert_eq!(text(&pasted.current), text(&config), "{name} is out of range");
            assert!(!about(name).is_empty() && !groups(name).is_empty(), "{name}");
            // A profile changes nothing outside its own half.
            let default = Config::default();
            if name.starts_with("Look: ") {
                assert_eq!(config.constants, default.constants, "{name}");
                assert_eq!((config.rate, config.debug), (default.rate, default.debug), "{name}");
            } else {
                assert_eq!(config.look, default.look, "{name}");
                assert_eq!((config.motion, config.flow), (default.motion, default.flow), "{name}");
            }
            // Only the first one is what ships.
            let same = text(&config) == text(&Config::default());
            assert_eq!(same, name.starts_with("Look: Globules"), "{name}");
            assert!(!seen.contains(&name), "{name} twice");
            seen.push(name);
        }
    }
}
