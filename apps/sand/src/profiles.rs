//! Built-in profiles for the config panel: a Look for each thing the drawing can do, and a Sim for each way of
//! running the model that has been good for exercising it. Each is a change from the shipped values, so a Look
//! leaves the simulation as shipped and a Sim leaves the drawing so, but for what it takes to watch it.
//!
//! A name ends in the version its values were last set in. Changing the values of one changes its version.

use crate::Config;
use crate::look::{CELLS, CORNERS, LINES, NO_LATTICE, THIRDS};
use crate::look::{DENSITY_EDGES, HEXAGONS, NONE, PACKETS, ROUNDED, SQUARES, TRIANGLES};

type Change = fn(&mut Config);

const ALL: &[(&str, Change)] = &[
    // How finely the same density fields are read.
    ("Look: Globules (v4.33)", |c| (c.look.shape, c.look.fine) = (SQUARES, 3.0)),
    ("Look: One square a cell (v4.33)", |c| c.look.fine = 1.0),
    ("Look: Big blocks (v4.33)", |c| c.look.fine = 1.0 / 3.0),
    ("Look: Classic CA pixels (v4.33)", |c| (c.look.fine, c.look.square) = (8.0, true)),
    ("Look: Tiny pixels (v4.33)", |c| (c.look.fine, c.look.square) = (24.0, true)),
    ("Look: Smooth fields (v4.33)", |c| c.look.shape = NONE),
    // Regions of other shapes, and the lattices that go with them.
    ("Look: Bricks (v4.33)", |c| (c.look.fine, c.look.offset) = (2.0, true)),
    ("Look: Honeycomb (v4.33)", |c| {
        (c.look.shape, c.look.fine, c.look.lattice) = (HEXAGONS, 1.0, LINES);
        (c.look.lattice_over, c.look.lattice_size) = (true, 0.03);
    }),
    ("Look: Fine hexagons (v4.33)", |c| (c.look.shape, c.look.fine) = (HEXAGONS, 4.0)),
    ("Look: Stained glass (v4.33)", |c| {
        (c.look.shape, c.look.fine, c.look.lattice) = (TRIANGLES, 1.0, THIRDS);
        (c.look.lattice_over, c.look.lattice_size) = (true, 0.025);
    }),
    // The same regions with their edges drawn otherwise.
    ("Look: Rounded pixels (v4.33)", |c| c.look.edges = ROUNDED),
    ("Look: Melted cells (v4.33)", |c| (c.look.fine, c.look.edges) = (1.0, ROUNDED)),
    ("Look: Cells cut to fields (v4.33)", |c| {
        (c.look.fine, c.look.edges, c.look.shape) = (1.0, DENSITY_EDGES, HEXAGONS)
    }),
    ("Look: Fog (v4.33)", |c| {
        (c.look.shape, c.look.dense, c.look.soft, c.look.shade) = (NONE, 0.05, 0.3, 1.0);
        c.look.lattice = NO_LATTICE;
    }),
    // Balls: from marbles that keep to themselves to one gooey body.
    ("Look: Marbles (v4.33)", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.0);
        (c.look.ball_fields, c.look.ball) = (false, 0.2);
    }),
    ("Look: Gooey packets (v4.33)", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.6);
        c.look.ball = 0.75;
    }),
    ("Look: Lava lamp (v4.33)", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (CELLS, NONE, 1.5);
        (c.look.soft, c.look.lattice) = (0.08, NO_LATTICE);
    }),
    ("Look: Pixel goo (v4.33)", |c| {
        (c.look.source, c.look.fine, c.look.square, c.look.blend) = (PACKETS, 6.0, true, 0.6);
        c.look.ball = 0.75;
    }),
    // Looking into the model.
    ("Look: Cells and packets (v4.33)", |c| {
        (c.look.source, c.look.shape, c.look.blend) = (PACKETS, NONE, 0.0);
        (c.look.ball_fields, c.look.ball, c.look.ball_power) = (false, 0.08, 0.4);
        (c.look.lattice, c.look.lattice_over, c.look.lattice_size) = (LINES, true, 0.015);
    }),
    ("Look: Corners and outline (v4.33)", |c| {
        (c.look.lattice, c.look.lattice_over, c.look.outline) = (CORNERS, true, 0.04);
        c.look.lattice_size = 0.05;
    }),
    ("Look: Motion as heat (v4.33)", |c| (c.motion, c.look.fine) = (1, 6.0)),
    ("Look: Momentum flow (v4.33)", |c| (c.flow, c.glow, c.fades, c.look.fine) = (true, 3.0, 0.95, 6.0)),
    // The simulation.
    ("Sim: Heavy sinks into light (v4.33)", |c| {
        // The low costs that the zoo's heavy pour opens on: most energy goes into movement.
        (c.constants.friction, c.constants.drag, c.constants.dense) = (0.003, 0.001, 0.5);
        c.flow = true;
    }),
    ("Sim: Heavier thud (v4.33)", |c| c.constants.friction = 0.01),
    ("Sim: Every mass turns alike (v4.33)", |c| c.constants.heavier = 0.0),
    ("Sim: Straight paths, no chance (v4.33)", |c| c.constants.turn = 0.0),
    ("Sim: Wide cones (v4.33)", |c| c.constants.turn = 0.1),
    ("Sim: Fields stand firm (v4.33)", |c| c.constants.transfer = false),
    ("Sim: Crowded cells (v4.33)", |c| c.constants.dense = 3.0),
    ("Sim: Airy piles (v4.33)", |c| c.constants.dense = 0.4),
    ("Sim: Exact test constants (v4.33)", |c| c.constants = v4::Physics::new(3, 3).constants),
    ("Sim: No costs, nothing rests (v4.33)", |c| {
        (c.constants.friction, c.constants.drag) = (0.0, 0.0);
        c.debug = true;
    }),
    ("Sim: Weightless (v4.33)", |c| c.constants.gravity = 0.0),
    ("Sim: Upside down (v4.33)", |c| c.constants.gravity = -c.constants.gravity),
    ("Sim: Phase by phase (v4.33)", |c| {
        (c.rate, c.motion, c.look.fine) = (4.0, 1, 6.0);
        c.debug = true;
    }),
    ("Sim: Large sandbox (v4.33)", |c| (c.columns, c.rows, c.brush_rate, c.brush_spread) = (84.0, 72.0, 200.0, 3.0)),
    ("Sim: Tiny sandbox (v4.33)", |c| (c.columns, c.rows, c.brush_rate) = (10.0, 9.0, 10.0)),
];

pub fn all() -> Vec<(&'static str, Config)> {
    let one = |&(name, change): &(&'static str, Change)| {
        let mut config = Config::default();
        change(&mut config);
        (name, config)
    };
    ALL.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::tune::Tuner;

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
            // Only the first one is what ships.
            let same = text(&config) == text(&Config::default());
            assert_eq!(same, name.starts_with("Look: Globules"), "{name}");
            assert!(!seen.contains(&name), "{name} twice");
            seen.push(name);
        }
    }
}
