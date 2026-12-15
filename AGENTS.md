# AGENTS.md

Falling Entropy Engine: Ethan's falling-sand game, v2, in Rust + WebGPU. It grows one mechanic at a time on cellular-automaton primitives. v1 is [Phosphor-Sand](https://github.com/Ethan23p/Phosphor-Sand); borrow its dynamics freely. This file holds standing rules only, no status.

Treat this engine moreso as a tiny universe with real physics than a toy. Every behavior has to emerge from strict locality, self-writing cells, order-independent updates, and conserved quantities. If a given solution seems good but violates any of those, find a physically honest one, even if it's more difficult.

## Sources of truth

- **The design doc is the authority:** Ethan's Logseq page [[Falling Entropy Engine]] (graph Logseq-DB-Aurelius), read on his PC (`C:\Caesar-General`) with the logseq-interface skill at `--level 50`. Use its vocabulary in code and tests. If the code disagrees, the doc wins; if the doc is silent, ask Ethan.
- **The git log is the progress tracker.** Prefix commits with the version, e.g. `v01.00: sand overwrites air`.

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

- `crates/sim` is the CPU reference (no dependencies) and holds every rule first. `apps/sand/src/sim.wgsl` mirrors it bit for bit; the GPU parity test checks that.
- v02 (`sim::kinetic`) isn't in `sim.wgsl` yet: the game runs it on the CPU (`apps/sand/src/kinetic.rs`) and uploads materials for the renderer. The config's Version picks v02 or v01.
- v3 ("CA + particle pass") starts in `crates/v3`: the conceptual model's entities (sim, physics, node, particle, field, IDs), no dependencies. The v3 zoo (`?demo`, `apps/sand/src/v3zoo.rs`) draws them straight from that data, with reusable overlays (`overlay.rs`), so its pieces become the implementation.
- v03's play field (`apps/sand/src/v3game.rs`) runs `crates/v3` at scale: on the GPU (`v3.wgsl`, `v3gpu.rs`), which mirrors `Sim::pass` and is checked against it by the GPU parity test, or by the CPU reference itself; both draw through `v3view.wgsl`. Play fields and particle levels live in `v3::play`.
- v03.02 hosts every particle in its nearest node (`v3::hosted`): particles keep no state apart from the nodes, and a node takes in the particles now nearest it by reading its own and its neighbours' sets. `v3hosted.wgsl` / `v3hosted.rs` mirror `World::pass` (parity test `verification_v3_hosted_*`); pass timing on the GPU: `cargo test -p sand --release -- --ignored measure_v3_hosted --nocapture`, on the CPU: `cargo run -p v3 --release --example bench2`. Colours meet through each node's mix field (collide, then take the next colour in `hosted::PALETTE`'s cycle); CPU frames of a small field: `cargo run -p v3 --release --example strip2 -- LEVEL CONVERT COLLIDE` (PPMs in `/tmp/shots/`).
- v3.04 drops particle identity (`v3::packet`): a packet is plain data held as identical copies by every node of its locale (the 3 nodes nearest its intention). Each node reads its own and its neighbours' copies, gives feedback (keyed by the packet's position and phase) to packets intending into it, and remembers only packets that claim it; every copy steps alike, so handoff is decided by the packet alone. The play field is which nodes exist, and each node's bound field marks its missing neighbours. `v3packets.wgsl` / `v3packets.rs` mirror `World::pass` (parity test `verification_v3_packets_*`; timing `measure_v3_packets`); CPU frames: `cargo run -p v3 --release --example strip3`. The game's Version list starts with v3.05.
- v3.05 bounds a node's perception: each node holds at most `packet::CAPACITY` packets (a constant of the universe), keeping its own, then its neighbours', then arrivals. A packet missing from a node of its locale (it had no room) is destroyed in every copy once that node moves past it; the readout shows destroyed packets in red. On the GPU each node owns a fixed store, finds feedback in its locale nodes' small stores, and every kernel runs one thread per node; a frame's passes go in one submission. Crowding: `cargo run -p v3 --release --example crowd -- SIZE PASSES CAPACITY`.
- Every write is a self-write: a cell affects a neighbor only through a contract the neighbor answers, and reads only published state. Randomness comes only from the hash of position, phase and salt.
- Tunables live in the config (`Config` in `apps/sand/src/main.rs`, shown in the engine's config panel); its `Default` is the shipped values.
- Colours will come from the engine's shared palette system (roles, never raw hex); the plan for moving over is `docs/palette.md`.
- The engine crate comes from contra-ethos-games, pinned by `rev`. The app builds only on Ethan's PC, whose gitignored `.cargo/config.toml` patches in his local engine branch; the cloud can test `sim` and `scenes`.

## Commands

- `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --all` (120 columns).
- Measurements: `cargo test -p sim -- --nocapture --test-threads=1 2>&1 | grep measure`. Behavior tests report through `measure` (`held` or `MOVED`) and never fail; invariants assert.
- v02 report: `cargo test -p sim report -- --nocapture 2>&1 | grep report`: scenes run to a standstill, summed into behavior numbers and the energy ledger by cause, each with its change since the last run (`target/measure/kinetic.tsv`). Read it after every change to the model.
- GPU parity test: `cargo test -p sand -- --ignored`.
- Strips: `cargo run -p sand -- strip SCENE... [--at 0,1,3,8] [--set ID=VALUE] [--tag NAME] [--note "..."]` writes `target/strips/`. `--set` takes numbers (toggles are 0 or 1).
- Feel bench: `cargo run -p sand -- bench`. v3 CPU pass timing: `cargo run -p v3 --release --example bench [-- LEVEL]`.
- Game: `cargo run -p sand [-- --scene NAME]`; web: `trunk serve` in `apps/sand/`.
- Browser shader check: `npm install --no-save --prefix /tmp/wgsl webgpu@0.6.2`, then `NODE_PATH=/tmp/wgsl/node_modules node tools/check-wgsl.cjs $(git ls-files '*.wgsl')`. naga accepts some WGSL that browsers reject (e.g. `<<` mixed with `|` unparenthesized); PRs and deploys run this check.
- Deploy: every push to `main` builds the web app (`.github/workflows/pages.yml`) and publishes it to sand.contra-ethos.com, with Phosphor Sand at `/phosphor/`. Merging to `main` is deploying.
- Keep runs fast and give each a timeout; a run that hangs is a bug.
- WGSL rejects reserved words (`target`) and names that shadow built-ins (`read`).
