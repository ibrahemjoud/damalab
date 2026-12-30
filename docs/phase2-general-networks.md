# Phase 2 — General reaction networks and common solver interface

Status: implemented for owner review.

## Delivered

### Common simulation status and outcome interface (`sim-core::status`)

- Added `SimulationStatus` with the requested stable status names:
  `success`, `success_with_warnings`, `unsupported_model`, `missing_data`,
  `out_of_validity_range`, `non_convergence`, `numerical_failure`,
  `invalid_chemical_system`.
- Added `SimulationOutcome` trait implemented for `EquilibriumSolution`,
  `KineticsSolution` and `GasEquilibriumSolution`, exposing:
  - `simulation_status()`
  - `diagnostic_warnings()`
  - `accuracy_label()`
  - `method_name()`
- Added failure classification methods for `EquilibriumError`, `KineticsError`,
  `GasEquilibriumError` and `NetworkError`, mapping invalid models/inputs to
  `invalid_chemical_system`, out-of-range conditions to
  `out_of_validity_range`, convergence failures to `non_convergence`,
  numerical/conservation failures to `numerical_failure`, and missing
  thermochemical data to `missing_data`.
- CLI equilibrium, kinetics and gas-equilibrium reports now print `status:`.
  The equilibrium status is `non_convergence` if residuals did not converge,
  otherwise `success_with_warnings` when warnings exist, else `success`.

### Network/solver compatibility summary

- Added `NetworkSolverCompatibility` to `sim-data::reaction_network` with counts for:
  - declared reactions;
  - generated phase and gas dissolution reactions;
  - equilibrium logK links;
  - kinetic rate-law links;
  - redox couples and enabled redox couples;
  - reversible-metadata reactions with forward-only kinetic rate laws;
  - overall network compatibility status.
- `ResolvedReactionNetwork::solver_compatibility()` exposes the summary.
- `damalab-cli network` text and JSON reports now include solver-compatibility
  counts and status.

### Solver adapter validation gate

- `prepare_equilibrium_pack` and `prepare_kinetics_pack` now validate packs
  through `reaction_network_from_pack` before building solver-ready models.
  This ensures the equilibrium/kinetics views agree with the universal
  network's species/reaction conservation and link metadata without rewriting
  the working solvers.
- Kinetics links are checked for rate-law order species presence and aqueous
  phase in the universal network.
- NASA CEA gas/condensed packs remain on their separate element-potential
  model: they contain no reaction list in the current schema, so no network
  compatibility claim is invented for them.

### Reversibility handling

- Reaction metadata `reversible` remains metadata only; the solver does not
  invent reverse rate constants.
- When a reaction is marked `reversible` and has a linked kinetic rate law,
  the adapter emits a visible warning that the kinetic record supplies only a
  forward rate law; a separate sourced reverse reaction/rate law is required.
- Multi-reaction networks can represent reversible kinetics explicitly as two
  balanced reactions (forward and reverse), each with its own sourced rate
  law; a synthetic two-reaction fixture verifies both directions are preserved
  in the network matrix and in `prepare_kinetics_pack`.

### Tests added

- `crates/sim-core/tests/status_contract.rs`:
  stable status names/success predicate, error-to-status mappings, and
  `SimulationOutcome` implementation on a solved kinetics result.
- `crates/sim-data/tests/reaction_network.rs`:
  solver-compatibility counts for M6; reversible-metadata forward-only
  warning; multi-reaction forward/reverse network assembly and preparation.
- `crates/sim-cli/tests/network.rs`:
  text/JSON compatibility counts and status, including M6 phase/gas/redox
  reconciliation.

## Limitations and deferred work

- No new dataset was imported.
- General equilibrium coupling of arbitrary multiphase networks, pressure
  dependence, SIT/electrochemical/surface models, hybrid equilibrium-kinetics
  coupling, and broader rate-law schema support remain later phases.
- Existing solver equations were not rewritten; compatibility validation is
  additive and preserves prior results/tolerances.
