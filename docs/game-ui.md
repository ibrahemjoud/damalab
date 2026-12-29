# DamaLab game bench

This document describes the direct-manipulation game bench. It is updated at
each milestone; this revision covers **M-A** (vessel, pouring, pH probe and live
pH curve). Later milestones add the burette, solids, heating, effects,
challenges, notebook, science view and mystery mode.

## Non-negotiable rule

The engine decides what happens. pH, species, activities, phases, gas pressure,
temperature, convergence and accuracy labels are computed by `sim-core` from
the active validated data pack. If the engine refuses an input, the interface
shows that refusal. There are no stored reaction outcomes and no scripted
reaction animations.

Bench mode has **no sliders, no numeric input fields and no +/- steppers**.
Every control is a drag, tilt, hold, tap, drop or rewind.

## Current controls (M-A)

- **Reagent bottle:** press and drag a bottle by its body from the shelf toward
  the vessel. When its centre enters the docking zone above the vessel it
  snaps upright. Continue the same drag sideways/upward in an arc around the
  vessel rim: the tilt angle selected the flow rate, and the bottle pours while
  held. Release to stop and return the bottle to its shelf. The band under the
  bottle shows the recipe concentration with a `Scripted` badge.
- **Wash bottle:** the blue bottle at the far right uses the same gesture and
  adds pure solvent water. Engine solvent mass increases by volume times the
  IAPWS liquid-water density at 298.15 K (`sim_core::water`).
- **pH probe:** drag the round probe handle from its stand into the vessel
  liquid. The tip must end below the liquid surface and above the vessel
  bottom. The meter then shows the solver pH. Drag it out again to park it.
- **pH curve:** each successful solver reply for a poured increment adds one
  point at the tracked dispensed volume and computed pH. A new increment is
  requested only after the previous solve returns, so a slow solver pauses
  simulation time instead of queuing unbounded work.
- **Inspect:** tap the pH meter, the pH/volume readouts, a bottle (tap without
  dragging) or a locked bottle to open the inspector. It shows value, unit,
  badge, why that badge was assigned, method, source/licence/attribution,
  declared range, assumptions and warnings.
- **Rewind / Redo / Reset bench:** history stores engine inputs (discrete fixed
  steps), not animation frames. Rewind removes one applied input and restores
  the cached solver result for that state; redo re-applies it; new input after
  rewind discards the redo branch. Reset bench starts again from the initial
  100 mL water fill. Headless tests replay the same commands through the solver
  and require exactly equal results.
- **Vessel:** tap the vessel (or its name under it) to switch between the
  beaker and Erlenmeyer flask when the tracked volume fits the next capacity.
  This changes only the vessel drawing; it is not a chemistry input.
- **Locked bottle:** if the engine rejects a recipe during startup trial
  solves, the bottle is drawn grey with a padlock and `LOCKED`. It cannot be
  poured; tapping it shows the engine's own refusal. The 0.1 M H2SO4 recipe is
  deliberately present as such an example: the active curated pack has no
  approved sulfur data.

## What is computed and what is cosmetic

| Display | Source | Badge / honesty |
| --- | --- | --- |
| pH number, meter, pH curve points | `sim-core` equilibrium solve after each applied increment | Solver label (`Calculated` when the active pack/range checks pass; otherwise the engine's `Estimated`/`Unknown`) |
| Bottle concentration and units | `data/game/bottles.toml` recipe | `Scripted`; inspector says it is a recipe input, not a solver result |
| Dispensed volume and vessel scale | Initial fill plus flow-curve × fixed-step increments | `Scripted`; tracked accounting, **not** an equilibrium solution volume |
| Locked/unlocked state and reason | Engine trial solve for each bottle in the worker | No hardcoded lock list; exact engine refusal text is shown |
| Liquid level, vessel shape, bottle fill, probe pose, glass, shadows, highlights | Painter geometry driven by tracked fill/pose | Cosmetic presentation; liquid tint in M-A is a neutral illustrative water hue, not a chemistry result |
| Flow curves, fixed step, easing, tool-return animation, graph layout | `data/game/flow.toml`, `data/game/sim.toml`, painter code | Game conventions, not measured flow/timing |
| Ripple on the liquid surface | Decays over `transition_ms` after a solver reply | Cosmetic timing; does not alter any value |
| Bottle cap colours | `data/game/bottles.toml` | Cosmetic identification only |

The pH inspector always states **"Equilibrium state. Reaction timing:
Unknown."** Easing and tool-return timings are presentation only.

## Accuracy badges

The five badge classes are `Measured`, `Calculated`, `Estimated`, `Scripted`
and `Unknown`.

- Engine results copy the solver's result-level label verbatim.
- `Measured` is reserved for direct experimental observations; the equilibrium
  solver does not emit it.
- `Scripted` is used for game rules, recipes, targets and interaction
  accounting. Its inspector explicitly says that it is not an engine result.
  This clarifies the existing "add-on rule" sense of the label for the game
  layer.
- Every numeric value represented in the bench scene tree is a `Number` node
  with a badge and a complete inspector payload. Tests walk the tree and fail
  on a missing badge, source, method, range, label reason or timing note.
- Axis tick marks are chart markings. Each graph carries its badges for the
  computed pH and for dispensed volume (Scripted). Vessel graduation numerals
  are scale markings covered by the vessel-scale `Scripted` label.

## Architecture and 3D path

New code is under `crates/sim-view/src/bench/`:

- `data.rs`: embedded, validated `data/game/*.toml` configurations.
- `protocol.rs`: serializable solver jobs and results shared by native and web.
- `solver.rs`: synchronous engine evaluation; used only inside workers and in
  headless tests.
- `session.rs`: pure input timeline, conservation accounting, rewind/replay.
- `worker.rs`: native solver thread and dedicated browser Web Worker client.
- `scene.rs`: scene tree, numeric badges, inspector construction.
- `render.rs`: resolution-independent geometry and the custom wgpu callback
  used inside egui for the vessel, liquid, bottles, meter and probe.
- `ui.rs`: direct-manipulation gestures, overlays, panel, graph and inspector.
- `worker_bin.rs`: the solver Web Worker wasm entry point.

`SceneVisual`, `QuantityView` and the session/solver protocol contain no egui or
wgpu types. A future 3D renderer can consume the same solver state and scene
tree, replacing the 2D projection/painter without touching chemistry, input
history or scoring. No 3D renderer is included in M-A.

The old numeric full-lab bench is retained internally as
`sim_view::legacy_bench` so old engine tests and the guided-lab route keep
working. It is no longer reached through the top-level Bench/Pour/Challenge
modes.

## Worker and offline build

- Native targets use a dedicated `std::thread` (`damalab-solver`).
- WebAssembly uses a dedicated classic Web Worker (`solver-worker.js`) loading
  its own locally bundled `solver_worker.js` and `solver_worker_bg.wasm`. It
  needs no shared memory, COOP/COEP headers or network access.
- `scripts/build-web.sh` builds the solver worker wasm, runs `wasm-bindgen
  --target no-modules` into the ignored `crates/sim-app/worker-dist/` and then
  runs Trunk. CI uses the same script.
- `std::time::Instant` is unavailable on `wasm32-unknown-unknown`; the Web
  Worker returns `solve_ms: null` rather than panicking. Native worker replies
  report wall-clock solve time.

## Known limits at M-A

- The active curated M6 pack is declared valid at 298.15 K and 1 bar only.
  Heating, temperature changes and heat availability are not exposed yet.
- Aqueous reagent bottles add solute moles only. Their dispensed solution
  volume raises the tracked vessel level but does not add solvent water mass or
  model solution density. Only the wash bottle changes solvent mass. This is
  stated in the inspector and must not be read as an equilibrium solution
  volume.
- Flow increments are discrete 100 ms simulation steps. With a solver slower
  than real time, simulation time pauses while waiting for the reply; wall
  clock pouring slows rather than losing increments. On the tested curated
  pack release-mode native solves were far below the 100 ms step (0.37 ms
  median, 0.86 ms maximum over 20 incremental titration solves).
- There is no drop/burette, solid, balance, stove, gas, phase particle or
  notebook UI yet; those are M-B onward.
- Solution colour in M-A is a neutral illustrative liquid hue, not a species
  colour mapping. Species-colour data and the "unknown species = colourless"
  rule arrive with M-C.
- The bottle interaction is a two-phase hold gesture (drag to dock, swing to
  tilt, release). Touch has been exercised through browser pointer input;
  real Android and Windows devices are not yet run for the game bench.

## M-A verification

Screenshots from the real running builds are in `docs/game-ui/m-a/`:

- Native Linux (X11/XWayland, wgpu): `native-bench-initial.png`,
  `native-bench-pour.png` (pH probe in liquid, HCl poured, solver pH 1.856 and
  curve), `native-inspector.png` (Calculated badge, residuals, method and
  sources).
- Web release build (headless Chromium + SwiftShader WebGL, dedicated Web
  Worker + wgpu): `web-bench-initial.png`, `web-bench-pouring.png` (tilted
  bottle mid-pour), `web-bench-pour.png` (pH 1.911, 113.8 mL), `web-inspector.png`,
  `web-rewind.png` (pH 1.930 after rewinding one input), and
  `web-bench-locked-engine-reason.png` (H2SO4 locked with the engine's
  "no approved thermodynamic data ... for S" refusal).

Commands run at the M-A checkpoint:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test --workspace` — 238 passed, 0 failed, 0 ignored across 30 test
  binaries/suites (including the pre-existing workspace tests).
- `scripts/build-web.sh --release` — succeeded (worker wasm, wasm-bindgen
  `no-modules`, Trunk release build).
- Native debug app run under X11 with synthetic mouse input; release-mode
  timing probe: 20 incremental acid/base titration solves, median 0.37 ms,
  maximum 0.86 ms on this machine.
- Web release app served locally from `crates/sim-app/dist`; automated browser
  interactions produced no page errors. Browser console warnings were the
  existing Trunk SRI and wasm-bindgen deprecated-init notices.

Headless tests cover:

- embedded game-data validation and provenance requirements;
- tilt flow-curve interpolation and transition-window enforcement;
- poured volume × concentration = moles within `1e-9` relative over 137
  simulated pours;
- wash-bottle water mass from IAPWS density;
- locked sulfuric-acid recipe refusal carrying the engine's reason and no pour;
- deterministic rewind and replay with identical engine results;
- fixed-step pours producing a strictly falling solver pH curve;
- scene-tree badge/inspector walk, probe-out no-value state, locked-reason
  inspector detail;
- native worker bootstrap off the UI thread;
- geometry generation and flask level monotonicity;
- headless shell rendering of the Bench and all existing views.

Browser verification uses the real built web app served locally from
`crates/sim-app/dist` in headless Chromium with SwiftShader WebGL: the
dedicated worker must return a solver result, the wgpu painter must render the
scene, and probe drag, bottle tilt-pour, live pH curve, inspector and rewind
must work with no page errors.
