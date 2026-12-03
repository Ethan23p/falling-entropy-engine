# Palette: joining the shared palette system

This is a plan, not code. The sand game doesn't use the palette system yet. It's written down here so whoever moves it over doesn't have to rediscover how. Nothing in `apps/` or `crates/` changes until Ethan picks a session for it.

## The system, in short

The engine (contra-ethos-games, `crates/engine/src/palette/`) holds every colour of the Dice and Blob games. They draw in Chasm, a 22-colour palette.

- **Palettes** are Lospec `.hex` files in contra-ethos-games `palettes/`. Each colour has a generated name, such as `chasm.cyan-78`: its hue family, then its OKLCH lightness × 100.
- **Tags** are three scores per colour: lightness, chroma and hue. Use the fewest tags: a target on an existing tag (`lightness high`), not a new tag.
- **Roles** say what a colour is for (`background`, `text`, `danger`, …). Each role is a weighted scoring rule over the tags, written in `palettes/roles`. `[n]` makes an ordered sequence, such as `pieces[12]`.
- **Pins** in a palette's `.tags` file pick a role's colour by hand, and win over its rule.
- **Code** asks for a role, never a hex: `engine::palette::color(role::TEXT)`, `rgba(role, a)`, `nth(role::PIECES, i)`, `varied(role, n, seed)`. A game calls `use_palette(name)` at start-up.
- **Guard test.** contra-ethos-games' `colours_live_only_in_palettes` fails on any raw hex outside `palettes/`. Each page's `<meta name="palette">` must name a palette, and the page may only use that palette's role colours.
- **Tooling.** The gallery is at play.contra-ethos.com/palette/. `cargo run -p engine --example palette-report` writes each palette as numbers. The config panel's Palette section switches palettes and pins roles live.

## Where the sand game's colours are today (v02.31)

| Where | What | Likely role |
| --- | --- | --- |
| `apps/sand/index.html` | page background `#08090c` | background |
| `options.rs`, `toys.rs`, `demo.rs`, `zoo.rs` | ink `0xeeeef2`, surface `0x1b1f2a`, chosen/hover `0x2a3142`, `0x2c3346`, panel `0x11141b`, muted `0x8a8f9c`, notes `0x8fd3e6` | text, surface, line, dim, accent |
| `options.rs` `TOOLS` | material swatches: sand, water, air, slate, erase | a new `materials` sequence (below) |
| `marks.rs` | gold `0xffd23f`, cyan `0x5ad1ff`, orange `0xff8a2a`; pulse red/blue | gold, accent, danger |
| `marks.rs`, `toys.rs` | black shadow, dark scrims | ink at an alpha |
| `sim.wgsl` / renderer | how each material draws | read from the same roles through a uniform |

## How to move it over

1. Bump the `engine` rev in `Cargo.toml` to a contra-ethos-games commit that has the palette system (merged 2026-12-03).
2. Add `palettes/sand-legacy.hex` and `.tags` in contra-ethos-games, holding today's colours with every role pinned. Then the move changes no pixel, which a strip can confirm.
3. Replace each constant above with its role, and call `use_palette("sand-legacy")` in `main`. Material colours become a role sequence (`materials[n]`, one per material in a fixed order) unless Ethan prefers named roles per material. That's a design question for him.
4. Feed the shader from the roles through a uniform, so the renderer never holds a hex either.
5. Extend the guard test's scan, or copy it here, so raw hex can't creep back in.
6. Then, separately and with Ethan: switch to Chasm (or a sand palette of his choosing), tune on his phone, and pin what he keeps.

Open question for Ethan: whether materials keep their own fixed colours (sand looks like sand in any palette), or follow the palette like the game pieces do.
