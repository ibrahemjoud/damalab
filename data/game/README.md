# DamaLab game-bench data

This directory contains **game presentation, interaction and scenario
settings**, not scientific source data. Scientific quantities (pH,
concentrations, moles, activities, phases, gas pressure, residuals and
accuracy labels) come from validated equilibrium data packs and the `sim-core`
solver.

Every file records who chose its values. Values marked `author estimate` or
`set_by = "DamaLab game design"` are tunable game conventions and must not be
cited as measured chemistry.

Files:

- `sim.toml`: fixed engine step (100 ms) and cosmetic easing/return timings.
- `flow.toml`: bottle/wash tilt curves, burette drop volume (0.05 mL) and
  stopcock drop-rate curve, CO2-valve flow.
- `bottles.toml`: shelf reagent recipes, fills and cap colours. Recipes are
  not coverage: the engine trial-solves each bottle at startup, and unsupported
  formulas are locked with the engine's refusal text.
- `tools.toml`: vessel capacities/geometry, the sandbox starting vessel list
  (`sandbox_vessels = []`: the Virtual Lab starts with a clean, glassware-free
  bench and adds numbered beakers/flasks from Tools), legacy/bootstrap
  `initial_vessel`/`initial_fill_ml` values, burette/pipette settings, probes,
  gas valve and tool labels/notes.
- `solids.toml`: solid jars, spatula heap moles and **author-supplied nominal
  molar masses for the balance display only**. The engine receives moles.
- `species_colours.toml`: illustrative species colours and molality thresholds.
  Not spectroscopic data; absent species are colourless and reported in
  Science view.
- `effects.toml`: cosmetic mappings from computed solid/gas amounts to
  particle/bubble counts, illustrative phase colours and thermal glass tint.
- `challenges.toml`: initial loadings, allowed bottles/tools, targets,
  tolerances and star tiers scored from solver states.
- `mystery.toml`: hidden initial solutions, candidate list and test
  restrictions. Correct identification compares the selected candidate id to
  the stored answer; observations still come from real engine runs.

The bench model is `damalab-m6-lab-aqueous-davies-25c` (curated, 298.15 K and
1 bar). Dispensed liquid volume is tracked for the vessel scale and fixed
headspace bookkeeping; it is not solver-computed solution volume. Aqueous
reagent additions deliver solute moles only. The wash bottle adds pure solvent
water using IAPWS density. Equilibrium state. Reaction timing: Unknown.
