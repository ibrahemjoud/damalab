# DamaLab game bench

This document describes the direct-manipulation game bench, its challenges,
notebook, science view and mystery mode. It covers M-A through M-F.

## Non-negotiable rule

The engine decides what happens. pH, species, activities, phases, gas pressure,
temperature/heat availability, convergence and accuracy labels are computed by
`sim-core` from the active validated data pack. If the engine refuses an input,
the interface shows that refusal. There are no stored reaction outcomes and no
scripted reaction animations.

Bench, Challenge and Mystery modes have **no sliders, no numeric input fields
and no +/- steppers**. Every control is a drag, tilt, hold, tap, drop or
rewind.

## Virtual Lab layout

- **Top navigation:** primary modes (Universal Lab, Virtual Lab, Challenges,
  Mystery, Experiments) stay in the top bar; secondary/reference views
  (Notebook, Equilibrium, Decay, Periodic table, Data Browser, Add-ons,
  Settings, 3D later) live in a **More** dropdown so the bar does not wrap or
  clip on narrower windows.
- **Clean bench:** the central scene shows only the wall, the recessed storage
  shelf, the glassware holder/rack and the heater. Inventory is not painted on
  the bench: it lives in the **Tools** cabinet (far left) and **Chemicals**
  cabinet (far right). Both are dark cabinet-styled panels with visible
  vertical scrollbars for expandable storage. Compact bottom-left HUD pills
  inside the scene show the active vessel, equilibrium/timing status and
  solvent warning; transient notifications appear as a floating dismissible
  toast over the scene, so the bench never jumps down when a message appears.
  Shelf controls are inline in the top toolbar beside Redo/Sound (Hide/Show
  shelf, + Row, − Row, Shelf used/capacity) with no dropdown popup. The usual
  "no numeric input fields/steppers" rule applies: the Chemicals filter is a
  plain text filter only and never sets a scientific value.
- **Tools cabinet:** scrollable glassware and tools. **Glassware** cards add
  new empty vessels: click a card to place one automatically, or drag it onto
  the bench to drop it at a chosen spot. There is no fixed vessel count; cards
  are Beaker (250 mL), Erlenmeyer flask (250 mL) and Sealed flask (1 L), and
  added vessels are numbered (Beaker 1, Flask 1, Flask 2, Sealed flask 1, ...).
  **Tools** contains the wash bottle, Burette, compact **Pipettes** card
  (three side-by-side 1/5/10 mL mini-cards), pH probe, Thermometer, Stir bar
  and the Waste beaker drop zone (accepts pipettes, solids and whole vessels).
- **Chemicals cabinet:** scrollable solutions, solids and gas with a text
  filter box and All/Solutions/Solids/Gas filter chips. Engine-locked items
  (for example 0.1 M H2SO4) are visually muted with a padlock glyph and amber
  border and cannot be dragged or filled into pipettes; items excluded by a
  challenge/mystery show `not used in this mode`.
- **Storage shelf:** recessed above the workspace with perspective depth. The
  default shelf has **one row (5 slots)**; inline toolbar buttons beside Redo
  and Sound add rows up to three (15 slots), remove an empty extra row, or
  hide/show the shelf (`Shelf used/capacity` is shown beside them). Dropping
  tools, chemicals or prepared vessels on an open shelf stores them. Hidden
  shelf = bench focus view: the empty wall is cropped and the apparatus is
  enlarged; no shelf drops are accepted while hidden. Stored tools/chemicals
  are shortcuts (click for their usual action, or drag them back out); stored
  vessels retain their full independent timeline, cached results, solution
  contents and computed state. Tap a stored vessel chip to restore it to the
  bench, or drag it back to place it. If the last bench vessel is shelved, the
  glassware-free clean bench is shown and the vessel can be restored at any
  time.

## Bench controls

- **Glassware and vessels:** click a Tools glassware card to add a new empty
  vessel (0 mL), or drag the card onto the bench to place it. Tap a vessel to
  make it active; drag a vessel to rearrange it (layout only, not chemistry
  history); drop a vessel on the open shelf to put it away. Each vessel keeps
  its own independent command timeline, solver results, rewind/redo state,
  headspace and solution contents. All pouring/titration tools target the
  active vessel; dropping a filled pipette or solid jar on a specific vessel
  targets that vessel. Empty/no-solvent vessels show `add water to solve` and
  are not sent to the equilibrium solver until wash-bottle water is added.
  Challenges and Mysteries keep one fixed vessel and lock glassware cards.
- **Reagent bottle:** press and drag a reagent card from Chemicals toward the
  active vessel. When the pointer reaches the docking zone the bottle snaps
  upright above the vessel. Continue the same drag sideways/upward in an arc:
  tilt selects flow from the game curve, and the bottle pours while held.
  Release to stop. Drop the reagent on a deployed burette to load it, or on
  the open shelf to store its shortcut. Tap a card without dragging to open
  its Scripted recipe inspector (or show the engine lock reason).
- **Wash bottle:** same gesture from the Tools cabinet; adds pure solvent water
  using the IAPWS liquid-water density at 298.15 K (`sim_core::water`). Drop it
  on the shelf to store.
- **Burette:** click the Burette card in Tools, or drag it onto the bench, to
  deploy it. Drag a reagent from Chemicals onto the deployed burette to load
  it. Press the gold stopcock handle and drag in an arc to turn it; release to
  close. One drop is 0.05 mL (`data/game/flow.toml`). Drops are queued as
  individual 0.05 mL engine inputs, one at a time, at a rate read from the
  stopcock curve (max 30 drops/s). Loading defaults to 1.0 M NaOH. Delivered
  drops add solute moles = concentration × delivered volume exactly like a
  pour. Burette fill is 50 mL; refill by dragging a bottle onto it. Drag the
  deployed burette's stand/tube to move it anywhere along the bench (its
  stopcock and load zone move with it); it is painted in front of the shelf so
  moving it across that area never hides it, and while probe zoom is open the
  burette is included in the zoom viewport so its stopcock stays reachable.
  Drop it on the open shelf to store it, or on Waste to remove it and return it
  to the Tools cabinet. Clicking the Burette card deploys it at the default
  left position; dragging the card onto the bench deploys it at the drop x
  position.
- **Solid jar + spatula:** drag a solid card from Chemicals directly onto a
  vessel to add one declared heap, or tap the solid card to scoop one heap and
  then tap a vessel (or the Waste beaker). The balance mass is shown in the
  pH-probe zoom readout box (`heap_mol × nominal molar mass`, `Scripted`);
  there is no physical balance occupying the clean bench. Drop a solid card on
  Waste to discard it without reaching the engine. Drag a whole on-bench vessel
  onto the Waste beaker to remove that glassware and discard its contents
  (nothing is sent to the engine and shared stock usage is restored); this also
  works for a vessel dragged back out of the shelf.
- **Pipettes:** the compact Pipettes card groups 1, 5 and 10 mL mini-cards.
  Drag an empty pipette mini-card onto an unlocked reagent card in Chemicals
  to fill it; drag the filled pipette from Tools to a vessel to deliver its
  fixed volume. Drop a filled pipette on the Waste beaker drop zone (or the
  shelf, which stores the filled pipette state) to discard/store it.
- **pH probe / thermometer:** drag the card from Tools onto a vessel that
  contains water. Dropping anywhere over the vessel (or with the tip in the
  liquid) snaps and attaches the probe to that vessel; if it is not the active
  vessel it becomes active. Vessels without water refuse attachment with an
  explicit "Add water..." message. Attached probes are drawn in the scene, can
  be grabbed by their round handles to move/remove, or dragged to the open
  shelf to store them. While
  the pH probe is attached on the bench, a **pH probe thought bubble** appears
  at the top-right of the scene showing the live computed pH (and accuracy
  badge) or its explicit unavailable/solving/error state; it is hidden when no
  probe is attached. Clicking the thought bubble opens the **pH probe zoom**:
  Tools and Chemicals cabinets and the centre toolbar hide, the readout box
  takes the left side of the screen (readout buttons, accuracy badges,
  solver-only pH curve and inspector; `← Bench` returns and restores both
  cabinets with fresh scroll areas), and the enlarged active glassware plus
  attached probe (and the deployed burette, when present) fill the right side.
  The thermometer
  shows a solver heat-estimate temperature only when the engine provides one;
  otherwise the interface says "Heat unavailable" and shows no temperature
  number. Neither probe is parked on the clean bench.
- **Heater plate (flame knob + Stir):** the heater has one fixed plate. Hold
  the flame knob to request a higher equilibrium-temperature boundary in 5 K
  increments (max once per 0.6 s). **Heater and Stir apply only to the active
  vessel seated on the heater plate** (bottom resting at the holder line and
  centred on the plate); otherwise the press is refused with an explicit
  message and the scene label says `place active vessel on plate`. The engine
  may refuse temperatures outside the active model's declared range. With the
  current 298.15 K-only curated pack the refusal is immediate and names the
  range. External heat input, vessel heat capacity and boiling are not
  modelled.
- **Stirrer:** with the active vessel on the heater plate, tap Stir or drop a
  Stir bar card on a vessel to toggle cosmetic stirring. It does not change
  the solver input; equilibrium always assumes perfect mixing. The UI says so.
- **CO2 gas:** drag the CO2 gas card from Chemicals onto a vessel and keep
  holding there to add CO2 to the fixed headspace at the declared game flow
  (0.01 mol/s, one fixed 100 ms step at a time). Release to close the valve.
  The solver calculates dissolution, acid-base equilibria and ideal-gas
  pressure. Bubbles are driven by the computed increase in gas moles.
- **Waste beaker drop zone:** discards a filled pipette, a dragged solid heap,
  or a whole on-bench vessel (glassware + contents). Discarding is not a
  chemical input; removing a vessel restores its share of shared stock.
- **pH probe thought bubble + zoom readouts:** no Readouts menu button exists.
  The thought bubble appears only while the pH probe is attached to the active
  vessel; click it to enter the zoom view (left readout box, right enlarged
  glassware/probe, cabinets hidden). The readout box shows the active vessel
  only, uses scrollable numeric readout buttons, accuracy badges, the
  solver-only pH curve and the accuracy inspector, and never shifts the bench.
- **Rewind / Redo / Reset bench:** history stores engine inputs (discrete fixed
  steps), not animation frames. Rewind removes one applied input and restores
  its cached solver result; redo re-applies (refused if shared stock/wash
  inventory has been consumed by other vessels); new input after rewind
  discards the redo branch. In Sandbox, Reset bench returns to the clean,
  glassware-free bench, clears the shelf and restores shared stock. In
  Challenge/Mystery, Reset restores the fixed initial vessel, contents, stock
  and tool state (added glassware is not possible there).
- **Sound:** optional local button, off by default. Cosmetic clink/fizz/hiss
  cues use original CC0-dedicated WAVs; see `DATA_LICENSES.md`.

## Modes

### Sandbox (Virtual Lab tab)

All unlocked reagents, solid jars, tools and glassware are available. The bench
starts completely empty: no default beaker or flask is placed. Add as many
empty beakers/flasks as needed from the Tools cabinet (click a glassware card
or drag it onto the bench). Every new vessel starts empty (0 mL); add
wash-bottle water and reagents/solids to prepare independent custom solutions
in arbitrary poured volumes within each vessel's tracked capacity. Because
reagent additions add solute moles and tracked volume but not solvent water
mass, add wash-bottle water for an equilibrium calculation; the scene HUD
pills, vessel label, thought bubble and zoom readout box say when a vessel has
no solvent water and is therefore not calculated. The bench, shelf and all vessels are UI layout /
scripted interaction state; solver results come only from the same validated
equilibrium engine.

### Challenges

Each challenge in `data/game/challenges.toml` defines title, brief, initial
vessel loading, allowed reagent bottles/tools, target, tolerance and star
tiers. Unavailable bottles are greyed and unusable; disallowed tools do not
respond. Challenges are scored from the real solver state:

1. **Neutralise hydrochloric acid:** 100 mL 0.1 M HCl; 1.0 M NaOH by burette;
   target pH 6.9–7.1. 200 drops = 10.000 mL = 0.01000 mol OH⁻ reaches exact
   equivalence; one drop fewer or more fails.
2. **Make an acetate buffer:** 100 mL 0.1 M acetic acid; 1.0 M NaOH by burette;
   target pH 4.6–4.8.
3. **Recover silver as AgCl:** 100 mL 0.001 M AgNO3; 0.01 M NaCl by burette;
   require ≥ 90% of input silver as cerargyrite and excess chloride
   `max(0, Cl_added − Ag_initial) / Ag_initial ≤ 5%`.
4. **Precipitate calcite and report pH:** 50 mL 0.1 M CaCl2; 0.1 M Na2CO3;
   require ≥ 90% of input calcium as calcite, then insert the pH probe and tap
   Submit so the displayed solver pH is recorded with the score.
5. **Reach a CO2 pressure target:** 500 mL water in the sealed 1 L flask;
   hold the CO2 valve to reach 2.00 bar ± 2% total computed pressure.
   With the game data (`fixed_step_ms = 100`, valve flow `0.01 mol/s`), one
   fixed step adds `0.001 mol` CO2. The initial trace headspace pressure is
   about `0.0052 Pa`; 73 steps (`0.073 mol`) first enter the ±2% pass window
   at `197534.70 Pa` (1 star), while 74 steps (`0.074 mol`) reach
   `200242.26 Pa` (0.12% error, 3 stars). The scripted test derives that
   `0.001 mol` step from game data and checks both the first pass and the
   3-star value; the earlier interim `0.002 mol` test increment delivered the
   same `0.074 mol` at 37 steps and therefore the same `200242.26 Pa`.

Stars are 1 for passing, 2/3 for tighter thresholds in the data file. The card
shows actual engine values and accuracy badges beside Scripted target text.
Submitting records the evaluation; it never changes the engine state.

### Mystery mode

`data/game/mystery.toml` defines five hidden colourless solutions and a shared
candidate list (HCl, acetic acid, NaCl, Na2CO3, NaOH at 0.01 M). Only selected
test reagents and the pH probe are usable. The friendly bench does not reveal
hidden species; Science view and notebook entries stay locked until a correct
identification. Tests are ordinary engine operations (pH reading, adding
AgNO3 to test chloride, adding CaCl2 to test carbonate). Headless tests verify
that those engine-test signatures distinguish every candidate, and the UI only
compares the selected candidate id with the scenario's stored answer id.

### Lab notebook

Every solved engine input (after the initial state) appends a notebook entry:
command, conditions, derived net species-change equation, pH, phases, gas
pressure, heat availability, warnings and the solver accuracy badge. Equations
are computed as after minus before amounts for aqueous species, `(s)` solid
phases and `(g)` gas components with a 1e-12 mol display cutoff. They are
**net stoichiometric changes, not claimed mechanisms**. `Export Markdown` saves
`damalab-notebook.md` natively or downloads it in the browser; Copy Markdown
uses the clipboard. In Challenge/Mystery modes the Notebook tab shows the
active mode's notebook (mystery locked until solved).

### Science view

The `Science view →` button swaps the friendly Bench panel/scene for the
solver's species table (molality, activity coefficient, activity, amount),
illustrative colour assignment per species, phases, gas components, convergence
flags, mass-action/phase/gas residuals, element and charge balances, heat
availability, sources/licences and pack provenance. It states that equilibrium
state has reaction timing Unknown and lists presentation-only items.

## Computed versus cosmetic

| Display | Source | Badge / honesty |
| --- | --- | --- |
| pH, species, activities, phases, gas pressure, residuals, convergence | `sim-core` solve after each input increment | Solver label (`Calculated` when checks pass; otherwise `Estimated`/`Unknown` as returned) |
| Thermometer temperature | Solver heat estimate when present | Heat accuracy (`Estimated`); no number when heat unavailable |
| Liquid colour | `data/game/species_colours.toml`: illustrative species RGB, threshold molality and linear visual weight, weighted blend over the declared base hue | `Scripted`/illustrative; absent species contribute colourless and are listed in Science view |
| Precipitate particles | `particle_count(solid moles)` from `effects.toml`; zero at zero solid; non-decreasing to a visual cap | Cosmetic count/size/settling; colour illustrative per phase |
| Gas bubbles | `bubble_count(positive gas-mole increase)` from `effects.toml`; zero for zero/negative change | Cosmetic rate/count; engine supplies no kinetic timescale |
| Glass thermal tint | Computed heat-estimate temperature mapped to cool/warm colours | Cosmetic tint; absent when no computed heat temperature |
| Dispensed volume / vessel level | Active vessel timeline: initial fill plus flow-curve × fixed-step increments | `Scripted` accounting, not computed equilibrium solution volume |
| Vessel positions, active-vessel selection and flask contents | Sandbox UI layout state plus each vessel's independent engine timeline | Layout/selection is presentation state; solution contents and solver results come from that vessel's worker state |
| Bottle concentration labels | `data/game/bottles.toml` | `Scripted` recipe; engine trial solve decides locked/unlocked and refusal text |
| Balance mass | Heap moles × author-supplied nominal molar mass from `solids.toml` | `Scripted` weighing recipe; solver receives moles only |
| Burette volume, pipette/burette fill, stirrer, sound | Game/tool state | `Scripted`/cosmetic; only delivered moles enter engine history |
| Flow curves, fixed step, drop size, pipe/pipette sizes, easing, particle/bubble mappings | `data/game/*.toml`, set_by DamaLab game design | Game conventions, not measured physical rates or kinetics |
| Challenge targets/star tiers and mystery answer ids | `challenges.toml`, `mystery.toml` | `Scripted` game rules; all scores/evidence come from solver states |

Every numeric scene/adjoining-panel readout is represented in the scene tree
as a `Number` node with a badge and a complete inspector (source, method, unit,
range, assumptions, label reason, warnings). Tests walk the tree and fail on
missing badge or metadata. Axis ticks and vessel graduation numerals are chart
markings covered by the graph/volume badges, not separate measurements.

## Architecture and 3D path

New code is under `crates/sim-view/src/bench/`:

- `data.rs`: validated `data/game/*.toml` configurations.
- `protocol.rs`: serializable solver jobs/results shared by native/web.
- `solver.rs`: synchronous engine evaluation, used only in workers/headless tests.
- `session.rs`: pure input timeline, cumulative engine inputs, conservation,
  rewind/replay.
- `worker.rs` + `worker_bin.rs`: native solver thread and dedicated browser Web
  Worker (own wasm module, no shared memory/COOP-COEP).
- `effects.rs`: pure solver-output-to-colour/particle/bubble mappings.
- `scene.rs`: scene tree, numeric badges, inspector construction.
- `notebook.rs`: net-equation derivation and Markdown export.
- `challenge.rs`: data-driven challenges and scoring.
- `mystery.rs`: hidden scenarios, candidates and engine-test distinguishability.
- `sound.rs`: optional CC0 sound cues.
- `render.rs`: resolution-independent geometry + custom wgpu callback inside
  egui for vessel, liquid, particles, bubbles, bottles, probes and tools.
- `ui.rs`: direct-manipulation gestures, panel, graph, inspector, science view,
  notebook and mode cards.

`SceneVisual`, `QuantityView`, session/solver protocol and scoring contain no
egui/wgpu types. A future 3D renderer can consume the same solver state and
scene model, replacing the 2D projection/painter without touching chemistry,
input history or scoring. No 3D renderer is included yet.

The old numeric full-lab bench remains internal as `sim_view::legacy_bench` for
legacy tests and the Universal/Experiments guided-lab route; it is not the
Bench, Challenge or Mystery mode.

## Known limits

- **Heating boundary only.** The current curated pack declares 298.15 K only,
  so the hotplate refuses all holds with an explicit range message. No external
  heat power/energy-balance model exists in `sim-core`; the hotplate can only
  request a solver temperature boundary on packs that support one.
- **Headspace model.** Every vessel uses fixed free volume (capacity minus
  tracked dispensed liquid) as an ideal-gas headspace. A sealed flask is a
  scenario label; no open-versus-sealed gas exchange model exists. Water vapour
  and nonideal gas are not modelled.
- **Solvent accounting.** Aqueous reagent/burette/pipette additions add solute
  moles only; their tracked volume raises the level and reduces headspace but
  does not add solvent mass or model solution density. Only the wash bottle
  changes solvent water mass. This is especially relevant when preparing a
  custom solution in an empty flask: add wash-bottle water to set the modelled
  solvent mass; a reagent stock pour alone leaves the vessel uncalculated.
- **Independent vessels, no liquid transfer.** Each sandbox vessel has its own
  timeline and solver cache, but there is no pour/decant/transfer command
  between vessels; a prepared solution stays in the vessel where it was made.
  Shared stock-bottle and wash-bottle volumes are tracked across vessels
  (rewinding one vessel frees its share); solid jars remain inexhaustible as
  before. The notebook, pH curve, probes and all panel readouts show the active
  vessel only. Vessel drag positions and shelf placement are layout state, are
  not rewound, and Sandbox Reset bench returns to the empty bench/shelf and
  clears added glassware. The shelf stores at most 5 slots per row and up to 3
  rows (15 slots); stored tools/chemicals are shortcuts to the same shared
  stock, while stored vessels keep their own timelines.
- **Empty vessels and no-solvent states.** Empty glassware (0 mL) and vessels
  without water are not sent to the equilibrium solver because the solver
  requires positive solvent water mass. Adding solute or gas before water
  records the input without inventing a result; the vessel is labelled not
  calculated until water is added. Adding glassware while the solver worker is
  still loading or busy is refused with a message.
- **Shelf hidden/expanded/filter/search are view state.** Hiding the shelf
  uses a cropped focus viewport for larger apparatus; it does not change any
  vessel/solver state. The Chemicals filter and section chips only hide/show
  cards and do not alter stock, chemistry or card availability; clearing the
  filter restores the full list. The filter is a text search, not a numeric
  input or value control.
- **Tool loading is cosmetic state.** Loading the burette or filling a pipette,
  stirrer state, sound, carried-heap state, active-vessel selection and vessel
  drag positions are not engine history. Rewind restores engine inputs/results,
  not tool inventory; Reset restores initial tool state and layout. Burette and
  pipette deliveries still use the active vessel's timeline and shared stock.
- **Solid balance masses** use author-supplied nominal molar masses marked in
  `solids.toml`; they are game weighing constants, not sourced thermodynamic
  data. The engine receives moles.
- **Colours are illustrative.** Species/phase colours are author estimates,
  never measurements; unknown species are colourless and reported in Science
  view. Only iron species currently have illustrative solution colour entries.
- **Notebook equations** are net species differences with a 1e-12 mol cutoff,
  not mechanisms or kinetic pathways; trace omitted terms are disclosed.
- **No solution-volume/density model**, no kinetics/timing, no transport or
  diffusion, no mixing-rate model, no 3D renderer.
- **Sound** is optional/off by default; native playback tries local
  `paplay`/`pw-play`/`aplay`/`ffplay` commands and silently does nothing if no
  player/audio device exists. Windows/Android sound playback was not run.
- **Platforms:** native Linux and web are exercised with screenshots; Windows
  and Android game-bench runtime/touch are not run in this milestone. Browser
  verification uses Chromium with SwiftShader WebGL, not a mid-range phone.

## Verification

Artifacts are in `docs/game-ui/m-a/` (original M-A screenshots) and
`docs/game-ui/m-final/`:

- Native Linux/X11 (wgpu, synthetic mouse): `native-bench-tools.png`,
  `native-agcl-particles.png` (AgNO3 + NaCl solid dosing; white AgCl particles
  count from solver solid, balance returns to 0.0000 g).
- Web release (headless Chromium + SwiftShader WebGL, dedicated Web Worker):
  `web-bench-initial.png`, `web-mb-balance.png` (0.1699 g AgNO3 heap),
  `web-mb-burette-hold.png` (stopcock turned, falling drop, pH 11.37),
  `web-mb-pipette.png` (1.0 mL delivered), `web-mb-thermometer.png`
  (298.15 K [Estimated] with badge), `web-mc-agcl-particles.png`,
  `web-mc-gas-bubbles.png`, `web-me-hotplate-refusal.png` (declared 298.15 K
  limit message), `web-me-science-view.png`, `web-me-sound-on.png`,
  `web-md-challenge-list.png`, `web-md-challenge-neutralise.png`,
  `web-md-challenge-co2-testing.png` (sealed 1 L flask, computed pressure and
  bubbles while testing the valve), `web-md-notebook.png` (two derived
  net-change entries) and `web-mf-mystery-solved.png` (wrong candidate
  feedback, then correct identification unlocking Science view).

Commands actually run on the final working tree:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test --workspace` — 260 passed, 0 failed, 0 ignored (30 suites),
  re-run on a clean detached worktree of the M-B–M-F code.
- `scripts/build-web.sh --release` — succeeded (worker wasm + wasm-bindgen
  no-modules + Trunk release).
- Native debug app run on Linux/X11 with real wgpu; web release served locally
  and exercised in Chromium. Playwright confirmed notebook Markdown download
  (`damalab-notebook.md`), sound toggle state, mystery feedback and no page
  errors. Browser console warnings were existing Trunk SRI, wgpu adapter probe
  and wasm-bindgen deprecated-init notices.
- Headless Chromium/SwiftShader was CPU-bound: solver round-trips slowed gas
  valve simulation time (simulation pauses rather than losing increments).
  Challenge E is verified deterministically in the headless engine test;
  manual UI play is governed by the same fixed-step/backpressure rule.

Headless coverage includes:

- all five challenges scripted to expected pass/fail results, including
  one-drop sensitivity for neutralisation and exact recorded-pH requirement;
- pour and burette-drop conservation within 1e-9 relative;
- particle count zero for no solid and non-decreasing with solid moles;
- zero/negative gas change gives zero bubbles, positive change gives bubbles;
- illustrative colour blending, unassigned/colourless species notes;
- locked sulfuric-acid bottle refusal with engine text, no pour;
- scene-tree badge/inspector walk including pressure, balance, burette and
  unavailable-heat "no number" behaviour;
- exact rewind/replay engine equality;
- heater range refusal and declared range;
- every mystery candidate distinguishable by engine-run tests;
- derived notebook equations and Markdown export;
- native worker bootstrap off-thread;
- geometry generation, flask level monotonicity, extra-vessel geometry and
  headless shell rendering;
- independent empty-flask preparation (water mass density-derived, reagent
  moles, isolated beaker timeline), shared bottle/wash-bottle inventory and
  redo gating across vessels, and headless Bench runtime selection/readouts.
