# DamaLab — Repository Agent Instructions

These instructions apply to the entire repository. More specific `AGENTS.md` files in subdirectories may add constraints, but must not weaken the scientific-integrity, licensing, safety, or owner-approval rules below.

## 1. Project mission

Build **DamaLab**, an open-source, offline chemistry laboratory simulator in Rust for native desktop, WebAssembly/web, and Android.

The core scientific rule is:

> Outcomes must be calculated from validated species properties and explicit scientific models. Do not store or retrieve hardcoded reaction outcomes as a substitute for calculation.

DamaLab should be scientifically explainable: every displayed result should be traceable to its input data, model, assumptions, calculation method, and accuracy label.

The owner is the final authority on scope, scientific assumptions, dataset approval, milestone acceptance, and release decisions.

## 2. Known project baseline

According to the owner's report dated 2026-12-28:

- M0 and M1 have been implemented.
- Reported baseline commit: `9fc35f7` (`Implement M0 workspace and M1 data schema, validator, and licence audit`).
- The working tree was reported clean.
- Workspace crates: `sim-core`, `sim-data`, `sim-addons`, `sim-view`, `sim-app`, `sim-cli`.
- The current milestone is complete through M1, but the M1 data-source approval gate remains open.
- No third-party scientific datasets have been imported.
- M2 decay engine, solvers, kinetics, data packs, and release signing are not yet implemented.
- Reported test/build results belong to the owner's report. Do not claim to have rerun them unless you actually run them.

Treat the repository itself as authoritative for current code. Re-check `git status`, recent commits, workspace manifests, and relevant source files before making changes.

## 3. Non-negotiable scientific-integrity rules

1. **Never invent scientific values, sources, licence terms, reference results, or test output.**
2. Every imported scientific quantity must have:
   - value and unit;
   - uncertainty, or an explicit `not_stated`;
   - valid temperature range;
   - source reference, version/release, and licence;
   - access/retrieval date and original citation/URL where available.
3. Preserve source attribution, notices, copyright statements, and dataset-specific conditions.
4. Do not silently change, round, normalize, or overwrite imported source values. Store transformations as explicit derived values with a documented method.
5. Missing or insufficient data means `Unknown` or a clear solver/data error. Never fill gaps with guesses or convenient defaults.
6. Distinguish measured, calculated, estimated, scripted, and unknown values. Derived results inherit the weakest accuracy label among relevant inputs.
7. Every scientific result should expose its model, method, assumptions, applicable range, input sources, and relevant warnings.
8. Do not silently extrapolate beyond a model or dataset's validated range. Mark estimates and explain the extrapolation.
9. Conservation checks must be explicit: element balance, charge balance, and—where applicable—mass, energy, and nuclear transformation accounting.
10. A parser accepting a formula does not prove that the species exists, is stable, or has scientifically valid properties.

## 4. Dataset and licence gate — currently OPEN

**No new third-party scientific dataset may be imported or bundled until the owner explicitly approves the exact source/dataset and its licence conditions.**

The current `DATA_LICENSES.md` is an audit proposal, not blanket permission to import a provider's entire collection. Approval must be dataset/file/version specific.

Current audit dispositions (check `DATA_LICENSES.md` for evidence and conditions):

- USGS-authored PHREEQC candidates: proposed for approval with required notices, attribution, modification marking, and per-file checks. This is not yet owner approval.
- NASA CEA data: proposed for approval with Apache-2.0 licence and NOTICE retention. This is not yet owner approval.
- Crystallography Open Database: proposed for approval under CC0-1.0 with requested acknowledgement. This is not yet owner approval.
- IAEA: HOLD pending dataset-level and third-party-content checks.
- CODATA, ENSDF/NNDC, NIST WebBook, PubChem bulk, LLNL, MINTEQ, ThermoChimie: do not import unless their status is re-audited and the owner approves.
- Never infer rights from free public access, a citation instruction, a website's general terms, or the licence of associated software.

For every imported dataset, record exact upstream version, file name, SHA-256 hash, URL, access date, licence/notice, source references, and any modifications. Keep third-party data licensing distinct from DamaLab's GPL-3.0-or-later code licence.

For algorithm development before data approval, use clearly marked **synthetic test fixtures** only. Never present synthetic fixtures as measured or production scientific data.

## 5. Scientific model boundaries

- Equilibrium thermodynamics, kinetics, and reaction mechanisms are different concepts. Thermodynamic favourability does not imply a fast or accessible reaction.
- Do not enable a kinetic pathway merely because a balanced equation can be written.
- Rate laws and Arrhenius parameters may be used only when their source, units, conditions, and validity range are recorded.
- For aqueous systems, distinguish molarity, molality, activity, and activity coefficient. Keep units consistent in ionic strength calculations.
- Define pH using hydrogen-ion activity, not concentration alone.
- Davies is an approximate activity model with a limited validity range. Follow the specification's warning threshold, and do not imply universal accuracy. Do not invent temperature dependence.
- Equilibrium solvers must report convergence status, residuals, constraint violations, and failure reasons. A plausible-looking number is not proof of convergence.
- Phase appearance/disappearance and trace species require numerically stable handling.
- Heat calculations must state whether the system is isothermal, adiabatic, or coupled to a heat-loss model.
- Nuclear decay data and chemistry data must remain distinguishable. Decay branches must conserve nucleon/charge accounting as represented by the adopted nuclear data.

## 6. Safety and scope boundaries

Respect the exclusions in the project specification. Do not add explosive-performance modelling, hazardous-agent synthesis routes, fission-chain/criticality functionality, or operational instructions for making hazardous substances. If a requested feature crosses those boundaries, explain the issue and propose a safe educational alternative.

## 7. Architecture and code quality

- Keep `sim-core` independent of graphics, filesystem, and network dependencies.
- Keep platform/UI code out of scientific calculations.
- Prefer small, typed, testable modules and explicit interfaces.
- Use typed SI quantities internally; avoid unlabelled `f64` values at API boundaries where a unit-bearing type is appropriate.
- Validate external/user/data input. Do not use `unwrap` or `expect` on untrusted input or fallible runtime paths.
- Return actionable errors; do not swallow solver failures.
- Keep deterministic calculations reproducible for the same inputs, dataset version, and solver configuration, within documented numerical tolerances.
- Do not add dependencies without checking current stable version, maintenance, licence compatibility, target support, and build impact. Update `Cargo.lock` intentionally.
- Avoid introducing network access into runtime functionality.
- Preserve existing crate boundaries unless a concrete, documented reason justifies a change.

## 8. Testing requirements

Use tests that independently establish correctness:

- Unit tests for formulas, units, parsing, and validation.
- Property tests for conservation laws and invariants.
- Analytic tests where an exact or well-established solution exists.
- Published/reference benchmarks only when the source and matching model/data are identified.
- Differential comparison with reference tools only when the input data, assumptions, units, and model settings are aligned.
- Never weaken tolerances or remove failing tests merely to obtain a green build.
- If a reference value cannot be established, mark the test ignored with a clear reason and tell the owner.
- Distinguish tests actually run from tests merely added.

Use the repository's real commands and targets. At minimum, consider:
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo check -p sim-core --target wasm32-unknown-unknown`
- relevant CLI schema/data-validation commands
- platform builds affected by the change

Do not claim a platform works solely because another platform compiles.

## 9. Milestone workflow

Work on **one milestone at a time**.

Before editing:
1. Read this file and the project specification.
2. Inspect `git status`, branch, recent commits, workspace manifests, and relevant code.
3. State the milestone goal, files likely to change, dependencies/risks, and acceptance tests.
4. Identify unclear or scientifically questionable requirements; do not silently reinterpret them.

During implementation:
- Keep changes scoped to the approved milestone.
- Do not start later milestones opportunistically.
- Do not import data while the data approval gate is open.
- Do not alter the licence, platform architecture, crate boundaries, or scientific assumptions without explaining the impact.

At the end of the milestone:
1. Run relevant tests and checks.
2. Report exact commands and actual results.
3. List files changed and key design decisions.
4. List scientific data added, with exact source/version/licence, or state that none was added.
5. State limitations, failed/unrun checks, and open questions.
6. Show `git diff --stat` and `git status`.
7. **Stop and wait for owner review. Do not proceed to the next milestone or commit unless explicitly requested.**

## 10. Reporting style

Be precise and candid. Separate:
- verified facts from assumptions;
- source data from synthetic fixtures;
- measured values from calculated or estimated values;
- tests run from tests not run;
- implementation complete from platform/runtime verified.

Never fabricate successful output. If something fails, preserve the failure details and explain the next diagnostic step.
