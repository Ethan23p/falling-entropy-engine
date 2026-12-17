# AGENTS.md

Falling Entropy Engine: Ethan's falling-sand game, v3, in Rust + WebGPU: nodes on a lattice and the packets they hold. It grows one mechanic at a time. v1 is [Phosphor-Sand](https://github.com/Ethan23p/Phosphor-Sand); borrow its dynamics freely. This file holds standing rules only, no status.

Treat this engine moreso as a tiny universe with real physics than a toy. Every behavior has to emerge from strict locality, self-writing cells, order-independent updates, and conserved quantities. If a given solution seems good but violates any of those, find a physically honest one, even if it's more difficult.

## Sources of truth

- **The design doc is the authority:** Ethan's Logseq page [[Falling Entropy Engine]] (graph Logseq-DB-Aurelius), read on his PC (`C:\Caesar-General`) with the logseq-interface skill at `--level 50`. Use its vocabulary in code and tests. If the code disagrees, the doc wins; if the doc is silent, ask Ethan.
- **The git log is the progress tracker.** Prefix commits with the version, as v3.MM.P, e.g. `v3.05.4: no small indexed arrays in the packet shader`. Earlier versions (v01, v02, v03.01, v03.02) are in the history before v3.06.0.

## Working with Ethan

Ethan designs; Claude engineers (code, tooling, verification).
- Implement the doc as written. Add no constraint it doesn't state; how a stage does its job is Claude's to fill, not a gap to flag.
- Design decisions (physics, materials, rules, feel) are settled with Ethan: bring two or three options and a recommendation.
- Behavior is found, not prescribed: set up the causes and let the sim judge.
- One branch per feature, merged through a PR. When we're working together and the change is settled, Claude opens and merges the PR itself.

## Workflow

1. Read what the doc says about the mechanic; settle open questions.
2. Write failing tests named after what they pin (`propose_*`, `evaluate_*`, `resolve_*`, `conservation_*`). Invariants (conservation on published state, order independence, one cell per phase) always stay; behavior tests are instruments, so report when an outcome moves. Old tests shouldn't pin behavior prematurely: behavior is judged subjectively, and a regression is apparent to the one reading the test results.
3. Implement until they pass, then look at a strip.
4. Make it playable on desktop and phone (Ethan plays on a phone). Commit.

## Architecture

- `crates/v3` is the model, no dependencies: the CPU reference holds every rule first.
- The capabilities (`v3::capability`) are the pieces `packet::World::pass` is built from, under the design doc's names; `v3::trace` runs them operation by operation (it must end where the passes do). The model the play field is moving to, the grid and sub-cell model (cells cache packets at sub-cell positions; the doc's Plans tab, "Grid and sub-cell particles"), lives in `v3::grid`, entities as data first. The zoo (`?demo`, `apps/sand/src/v3zoo.rs`) shows its entities and their properties, an exhibit each, drawn straight from that data with reusable overlays (`overlay.rs`). It depends on nothing but the implementation; packets have no identity, so it keeps its own list of them, as an observer.
- Scenes (`v3::scene`) are toy cases of the grid model, one feature each (falling sand, deflection off a boundary, packets colliding), with what they're for, what good looks like, their numbers per snapshot and quick checks. Every feature comes with a scene and measuring tests; the strip harness renders them. Look at the strips after any model change: checks are a signal, not the verdict.
- Movement in the grid model (`grid::Grid::pass`, carried over from the toy column, `v3::toy`): a packet holds momentum (`velocity`, per unit mass); gravity grants some each phase; the packet intends to move by all it holds (at most max speed), and momentum only ever leaves by burning into the packet's free `energy` (one rate, `BURN` × mass): what it spent intending (moved or held back, so a jammed packet settles for a little momentum), turning its heading (`TURN` × mass × the swing), and halts, which keep `keep(mass)` = 1 − `BURN` × mass. Nothing cancels: off a surface (or slate) the packet's whole momentum along the normal comes back reflected, each surface in turn reflecting what the last left; two packets that each find the other their fastest-closing contact exchange momentum like billiard balls (relative speed along the line between them, split by mass, restitution the pair's average keep), one whole collision per packet per phase, the rest waiting their turn; `SCATTER` swings the line within a cone. The Billiards scene (no gravity, no burn) holds its motion exactly with nothing cancelled (`Ledger.cancelled` gauges momentum meeting momentum pointing the other way; what's left of it with gravity on is gravity slowing what rises). So light matter carries momentum on and heavy matter burns it: pressure, rest and rebound emerge. Matter is mass alone (`grid::AIR` 0.5, `WATER` 1, `SAND` 2, `SLATE` infinite: static, deflecting everything like a surface; slate may sit `SLATE_SPACING` apart so walls have no gaps); the brush picks one. Hard constraints are a cell's surface and other packets where they're foreseen to end (`grid::RADIUS`). The grid keeps momentum books (`Ledger`: granted, brought in by the brush, burned, turned, taken by surfaces and slate, carried off by destroyed packets, and drift = what nothing explains). Drift should stay near zero: a growing drift is a bug. Scenes may pour packets in as they run (`Scene::feed`).
- The grid play field (`apps/sand/src/v3grid.rs`, the default view) runs a scene on the CPU reference at a fixed phase rate and draws it with shapes; the config's Grid scene picks the scene, and touching stamps sand at rest into the cell holding the touch.
- Packets (`v3::packet`): a packet is plain data held as identical copies by every node of its locale (the 3 nodes nearest its intention). Each node reads its own and its neighbours' copies, gives feedback (keyed by the packet's position and phase) to packets intending into it, and remembers only packets that claim it; every copy steps alike, so handoff is decided by the packet alone. The play field is which nodes exist, and each node's bound field marks its missing neighbours. Colours meet through each node's mix field (`v3::colour`: collide, then take the next colour in `PALETTE`'s cycle); the lattice arithmetic (neighbours, nearest three) is `v3::lattice`. Play fields and packet levels live in `v3::play`.
- A node's perception is bounded: each node holds at most `packet::CAPACITY` packets (a constant of the universe), keeping its own, then its neighbours', then arrivals. A packet missing from a node of its locale (it had no room) is destroyed in every copy once that node moves past it; the debug readout shows destroyed packets in red.
- The packet play field (`apps/sand/src/v3game.rs`) runs packets on the GPU (`v3packets.wgsl` / `v3packets.rs`, mirroring `World::pass`, checked by the parity test `verification_v3_packets_*`) or by the CPU reference, and draws through `v3packetsview.wgsl`. On the GPU each node owns a fixed store, finds feedback in its locale nodes' small stores, and every kernel runs one thread per node; a frame's passes go in one submission. Shaders write no small dynamically indexed arrays (Adreno drivers miscompile them).
- The readout (what's running, packets alive and destroyed, the GPU's census of its last pass) shows only with Debug on in the config.
- Every write is a self-write: an entity affects a neighbour only through state the neighbour reads, and reads only published state. Randomness comes only from the hash of position, phase and salt.
- Tunables live in the config (`Config` in `apps/sand/src/main.rs`, shown in the engine's config panel); its `Default` is the shipped values.
- Colours will come from the engine's shared palette system (roles, never raw hex); the plan for moving over is `docs/palette.md`.
- The engine crate comes from contra-ethos-games, pinned by `rev`. Ethan's PC patches in his local engine branch through a gitignored `.cargo/config.toml`; the cloud builds the app against the pinned rev.

## Commands

- `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --all` (120 columns).
- GPU tests (parity and timing): `cargo test -p sand --release -- --ignored [verification|measure] --nocapture`. In the cloud they need `apt-get install mesa-vulkan-drivers`.
- Strips: `cargo run -p sand --release -- strip <scene|all> [--at 0,4,8] [--when kinetic<1,floor>=288] [--set gravity=0.2] [--tag NAME] [--note "..."]` (`apps/sand/src/harness.rs`) runs scenes on the CPU reference and writes `target/strips/<scene>.png` (a header with the scene's intent, expectations, physics and checks; a caption band per captured phase over its three panels: cells, motion, exposure) and `.txt`, and ends with a PASS/FAIL table.
- The strip harness guards itself: every few seconds it says on stderr which scene and phase it's on, and a run that makes no progress for `--stall` seconds (default 30) or runs past `--limit` (default 600) says where it was and exits 3; a panicking scene exits 4.
- Strip viewer: every strip run also refreshes `target/strips/viewer.html`, one self-contained page of every strip in that folder, newest first, cropping one frame at a time out of its strip (positions from `<scene>.frames`) as large as the screen allows: up/down or a tap on the top/bottom half steps frames, left/right steps strips. To show Ethan, publish that file over his standing viewer, https://claude.ai/artifact/JLVH5PQtmPjYY2WwykLAaT, and name the strips to look at. Clear `target/strips/` first when old strips would only be noise; `--out` keeps a separate set.
- CPU frames of the packet field: `cargo run -p v3 --release --example strip3`. Crowding: `cargo run -p v3 --release --example crowd -- SIZE PASSES CAPACITY`.
- Game: `cargo run -p sand [-- --demo]`; web: `trunk serve` in `apps/sand/`.
- Browser shader check: `npm install --no-save --prefix /tmp/wgsl webgpu@0.6.2`, then `NODE_PATH=/tmp/wgsl/node_modules node tools/check-wgsl.cjs $(git ls-files '*.wgsl')`. naga accepts some WGSL that browsers reject (e.g. `<<` mixed with `|` unparenthesized); PRs and deploys run this check.
- Deploy: every push to `main` builds the web app (`.github/workflows/pages.yml`) and publishes it to sand.contra-ethos.com, with Phosphor Sand at `/phosphor/`. Merging to `main` is deploying.
- Keep runs fast and give each a timeout; a run that hangs is a bug.
- WGSL rejects reserved words (`target`) and names that shadow built-ins (`read`).
