# M6 full virtual lab bench and inspector review

## Delivered

### One persistent full virtual lab
- The Bench is a single persistent beaker/flask using the combined M6 data
  pack `data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json`
  (`damalab-cli curate m6-lab`), merging the approved curated M3 acid/base,
  M4 AgCl precipitation, M4 CO2 gas/heat and M4 Fe/O2 redox packs.
- There is no experiment/model selector in the main lab: users freely add any
  supported reagent formula by amount (mol) or concentration (mol/L × dose
  volume mL), combine recipes, set water mass, gas headspace volume, initial
  CO2/O2 gas amounts, heat mode, vessel, stirrer and heater controls.
- Acid/base, Ca/K/F chemistry, AgCl/calcite/fluorite precipitation, CO2 gas
  release and Fe/O2 redox can coexist in the same vessel; tested combined
  mixture includes CH3COOH + AgNO3 + NaCl + FeCl2 + CO2(g) + O2(g).
- Selected Ca/K/F chemistry is curated from the already-approved
  `phreeqc.dat` source pack: `Ca+2`, `K+`, `F-`, `CaOH+`, `CaCO3`,
  `CaHCO3+`, `HF`, `HF2-`, `NaF`, `KHCO3`, plus `calcite` and `fluorite`
  phases. `Ca(OH)2`, `KOH` and `HF` are quick-select reagent formulas; tests
  cover their equilibrium speciation and the two added solids.
- **Organic carbon bookkeeping:** the combined model uses schema v11
  `equilibrium.species_components` to conserve organic carbon in acetic
  acid/acetate (`C_org`) separately from inorganic C(+4) (`C` in
  CO2/HCO3-/CO3-2). This keeps the approved disabled carbon-redox policy while
  allowing organic acid and carbonate/CO2/Fe-O2 chemistry in one solution.
  The pack documents the only duplicate-reaction resolution: canonical
  `phreeqc.dat` line 212 water autoprotolysis (with derived enthalpy from the
  CO2 gas pack) replaces the standalone AgCl wateq4f line 676 record.
- **Guided recipes** are optional shortcuts in the Experiments view and load
  into the same lab: AgCl precipitation, acetic acid + NaOH, CO2 gas + heat,
  Fe/O2 redox, plus a Co-60 Decay Lab shortcut.

### 2D bench, effects and probes
- Schematic beaker/flask drawing with illustrative liquid colour from computed
  pH, computed solid particles, animated gas bubbles, stirrer mark and heater
  glow; all effects are labelled schematic/illustrative and never alter computed
  values.
- Probe buttons for pH, thermometer, gas pressure, solid phase and reaction
  heat where available; clicking opens the shared **Accuracy inspector** with
  value, accuracy label, method, assumptions, sources and warnings.
- Panels: filterable species table, history graph (pH/estimated
  temperature/solid/gas vs observation step; timing Unknown for equilibrium
  states), and Decay Lab parent-atoms-vs-time graph.
- Menu views: Lab / Bench, Equilibrium Lab, Decay Lab, Experiments, Periodic
  table & isotopes (embedded IAEA ground states), Data Browser, Add-ons (M7
  placeholder), Settings (illustrative effects toggle), 3D view (marked coming
  later).

## Limitations
- **Finite validated coverage, not universal chemistry:** any formula can be
  typed, but only elements/oxidation pools with approved curated data are
  calculated. Unsupported elements (for example S in H2SO4 or Li/Au) fail with
  an explicit unavailable-element error; unsupported carbon compounds (for
  example glucose C6H12O6) fail explicitly instead of being mapped to
  inorganic or organic pools. Inventing missing thermodynamics is forbidden.
  "Any molecule, any substance, any element" in the equilibrium lab is
  therefore not satisfied; coverage can expand only with owner-approved
  dataset curation (for example additional curated species/phases for S, P,
  Mg, etc.).
- Legacy curated equilibrium packs are valid at 298.15 K and 1 bar only and
  return an explicit range error when heated. Automatically assembled Davies
  models support interactive heating over their declared 273.15–372.7 K range
  (capped below the 0.1 MPa boiling point because pressure/vapor-liquid phase
  handling is not modelled) using IAPWS-derived A(T) and source logK
  expressions where available (missing-enthalpy logK held constant labelled
  estimated). Automatic Pitzer models declare 273.15–372.7 K only when every
  active parameter has a multi-coefficient source record, otherwise 298.15 K
  only. The heater slider is bounded to the active model's declared range and
  out-of-range requests return explicit errors.
- Stirrer/hotplate has interactive RPM and heater setpoint controls, four
  schematic vessel styles (beaker, Erlenmeyer flask, test tube, round-bottom
  flask), solid-phase dosing and extra gas components. Stirring RPM is an
  operating/display record; equilibrium assumes complete mixing (no
  mixing-rate/diffusion model).
- Concentration dosing computes moles = concentration × delivered volume and
  does not add delivered solvent volume to model water mass.
- Heat figures are labelled `estimated`; heat is unavailable where complete
  enthalpy data are missing (for example many Fe complexes), with an explicit
  reason. Neutral reagent formulas with a basis/charged-ion decomposition and
  sourced reaction enthalpies (such as NaOH + HCl) compute reaction heat;
  0.001 mol each gives -56.353 J in the M3/M6 packs. Adiabatic estimates do not
  re-equilibrate at the shifted temperature.
- M5 kinetics has no approved production rate pack; no synthetic kinetic
  fixture is presented as a production lab experiment.
- Solves run only on explicit button/preset actions and results are cached; no
  solver calls happen per frame. A background worker thread/async executor was
  not added.
- The equilibrium solver retries alternative initial guesses after a singular
  Jacobian; this is regression-covered by the 0.01 mol CaCl2 + 0.02 mol NaF
  fluorite case where a single guess previously failed.

## Verification
- `sim-view` tests: full-lab AgCl recipe; Ca(OH)2/KOH/HF speciation;
  calcite/fluorite precipitation; combined free mixture with organic carbon
  conservation and C/C_org/Ag/Fe balances; acetic-acid/NaOH titration history;
  CO2 gas/heat/isothermal/adiabatic; Fe/O2 redox in the same model;
  concentration dosing, heater range rejection, invalid formula and
  unsupported-element/carbon-compound handling;
  periodic table/isotope extraction; headless egui rendering of Bench and all
  menu views; embedded-pack loading/validation (11 packs).
- `sim-data` tests: combined M6 lab pack reproducible from the four curated
  component packs, validates at schema v11, has expected counts/metadata,
  `C_org` overrides, canonical water auto selection, and reagent mapping.
- `sim-cli` tests: `curate m6-lab` reproduces the committed combined pack.
- Native binary build and wasm compile checks are run locally; Trunk web
  bundling, Windows/Android builds and interactive platform runtime sessions
  are not run locally unless explicitly reported.
