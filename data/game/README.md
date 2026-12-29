# DamaLab game-bench data

This directory contains **game presentation and interaction settings**, not
scientific source data. Scientific quantities (pH, concentrations, moles,
activities, phases, gas pressure, convergence residuals and accuracy labels)
come from the validated equilibrium data packs and `sim-core` solver.

Every file records who chose its values. Values marked `author estimate` or
`set_by = "DamaLab game design"` are tunable game conventions. They must not be
cited as measured chemistry. In particular:

- Tilt/flow curves, stopcock response, drop volume, pipette sizes, heap sizes,
  fixed-step length, easing durations and particle/bubble presentation are game
  conventions.
- Bottle labels, concentrations and contents are scenario recipes. A bottle is
  usable only when the engine accepts its formula against the active approved
  model. Otherwise the interface shows the engine's refusal reason.
- Species colours are illustrative. A species absent from the colour table is
  drawn colourless and is reported as having no colour assignment.
- Challenge targets and tolerances are game rules checked against engine
  outputs, never stored reaction outcomes.

The current bench model is `damalab-m6-lab-aqueous-davies-25c` (curated,
298.15 K and 1 bar). Dispensed liquid volume is tracked for the vessel scale
and headspace bookkeeping; it is not a solver-computed equilibrium solution
volume. Aqueous reagent bottles add solute moles to the solver. The wash bottle
adds pure solvent water using the IAPWS water density at the bench temperature.
