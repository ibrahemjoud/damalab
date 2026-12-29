# Universal chemistry layer review (schema v10; activity records migrated to schema v11)

Status: implementation complete for owner review; not committed.

## Owner-approved design choices implemented

1. **Per-source catalogs** — separate generated `ThermoCatalog` files, no
   automatic cross-database merge of incompatible standard states.
2. **Source-faithful redox by default with fallback** — aqueous models eliminate
   electrons using the source `O2/H2O` reference reaction; if the reference is
   unavailable or a secondary species becomes unreachable, it is omitted with
   an explicit note and the model falls back to frozen redox. `FrozenRedox` is
   also selectable explicitly; frozen-redox models omit isolated O2 and refuse
   reagent formulas whose element oxidation state is not represented in the
   model (e.g. FeCl3 Fe(+3) in a Fe(+2)-only model) instead of silently
   changing oxidation state. The former ~6e-14 mol/kg O2(aq) trace in Ca/C
   frozen-redox models came from retaining O2 as an isolated basis species
   even after the O2/H2O redox reference was removed; it is now omitted from
   frozen-redox Ca/C species and gas lists. Active redox runs emit visible
   oxidation-state-change warnings with element, from/to states and reason.
3. **Pitzer activity model implemented now** — from `pitzer.dat` parameter
   records; restricted to 298.15 K because the approved source does not state
   a validated temperature range; `Etheta` unsymmetric mixing is not implemented
   and is recorded in the model note.
4. **Molecule pipeline** — database lookup → pure-Rust Joback-Reid estimation
   from SMILES → optional native xTB adapter (not in WebAssembly) → explicit
   `Unknown`. The MIT `thermo` Joback table was added under
   `data/imported/calebbell-thermo-joback-2026-12-29` with import record and
   attribution. RDKit/Indigo are not currently bundled because they are not
   available in this environment; a pure-Rust SMILES parser is used.
5. **Schema direction** — DataPack schema v10 plus independent catalog schema
   version 1; all generated packs/catalogs regenerated; schema JSON files
   updated. `serde_json` now enables `float_roundtrip` so scientific floats
   round-trip exactly.
6. **All phases in one change** — catalogs, automatic model builder, Pitzer,
   NASA gas solver, molecule pipeline, coverage report and UI/CLI integration.

## Per-source catalogs (`data/generated/catalogs/`)

Built by `damalab-cli catalog build`:

| Catalog | Species | Reactions | Phases/gases | Pitzer params | Exclusions |
| --- | ---: | ---: | ---: | ---: | ---: |
| `catalog-phreeqc.json` | 227 | 201 | 56 | 0 | 29 |
| `catalog-wateq4f.json` | 347 | 305 | 217 | 0 | 125 |
| `catalog-pitzer.json` | 30 | 13 | 29 | 264 | 51 |
| `catalog-nasa-cea.json` | 2,005 | 0 | 0 | 0 | 106 |
| `catalog-chnosz.json` | 617 | 0 | 0 | 0 | 23 |

Every exclusion is stored in the catalog conversion report with source line,
record kind, record name and reason. Common exclusions:

- PHREEQC pseudo-elements / redox-uncoupled markers (`Hdg`, `Oxg`, `Mtg`,
  `Ntg`, `Sg`, `E`, `Fulvate`, `Humate`) and species containing them;
- phase formulas using characters unsupported by the current formula parser
  (for example `:` hydrate separators) or gas pseudo-phases;
- exchange/surface species and RATES programs (preserved in raw source packs,
  not solver-ready; RATES are never executed or reinterpreted);
- NASA CEA reactant-only records with no thermodynamic intervals, fractional
  composition records, and duplicate polymorph records (unique IDs include
  source line when names collide); charged gas species are converted into the
  catalog but excluded from the neutral gas solver slice with explicit
  omissions.

Raw imported files are unchanged. Every catalog record keeps source id, source
line and accuracy (`unknown` where upstream records do not state accuracy).
Equilibrium result-level labels follow
[`accuracy-policy.md`](accuracy-policy.md): evaluated imported sources with
checked reference comparisons give `calculated` inside declared ranges and
activity validity, `estimated` outside validity or with estimated inputs, and
`unknown` only when no evaluated source basis exists.

## Automatic element-driven model assembly (`sim-data::model_builder`)

`build_model_from_catalog(catalog, elements, options)`:

- normalizes requested symbols against the periodic table; unknown symbols or
  elements absent from the selected catalog return an explicit error listing
  available elements;
- **aqueous**: adds implicit H/O water, selects catalog species whose element
  composition is a subset of selected elements, chooses basis species from the
  catalog's primary master species plus `H2O`, `H+`, `O2`, filters reactions to
  the selected set, eliminates electrons with the source O2/H2O reference
  (combining analytical logK models), computes species closure from basis
  reactions (removing unreachable species and their phases), and selects phases
  and gases whose dissolution terms are fully active. It produces a schema v10
  pack with `model_selection` provenance and validates/prepares it;
- **NASA CEA**: selects gas/condensed species whose composition is a subset of
  selected elements, keeps species with valid NASA-9 intervals, excludes
  charged gas species from the neutral ideal-gas solver slice (counted in
  omissions), and emits a `gas_equilibrium` schema v10 pack with validation;
- activity model defaults to Davies for phreeqc/wateq4f and Pitzer for
  pitzer.dat; override `--activity davies|pitzer` is available.

## Solver extensions

### Aqueous Pitzer activity (`sim-core::pitzer`)

Composition-aware `ActivityModel::evaluate` returns `ln gamma_i`, derivative
matrix `d ln gamma_i / d m_j`, ionic strength and optional water activity and
derivatives. Davies adapts its existing formula; Pitzer implements:

- binary `B0/B1/B2/C0` parameters, default alpha values (2.0 for monovalent;
  1.4/12.0 for 2-2), `B'` derivative;
- same-sign `THETA`, triple `PSI`, neutral `LAMBDA`, triple neutral-ion `ZETA`;
- `A_phi` derived from project-specification Davies `A=0.509` as
  `A_phi = A*ln(10)/3`; universal `b=1.2`; both recorded in a generated
  assumption source with provenance;
- water activity from the Pitzer excess Gibbs function with finite-difference
  derivatives for Newton; `Etheta` omitted and documented.

Unit check: 1 mol/kg NaCl with standard NaCl Pitzer parameters gives
`gamma_Na+ ≈ gamma_Cl- ≈ 0.658` (reference ~0.657), tested both directly and
through an automatically built `pitzer.dat` pack.

### NASA CEA ideal-gas/pure-condensed equilibrium (`sim-core::gas_equilibrium`)

- Fixed-T/P ideal gas mixture + pure condensed phases with NASA-9 standard
  Gibbs polynomials.
- Element-potential formulation with softmax gas mole fractions, condensed
  active set, damped Newton with line search, initial potentials from stable
  elemental reference states (per-atom Gibbs).
- Reports species amounts/mole fractions, partial pressures, condensed
  presence/amounts, element residuals, convergence iterations, active-set
  changes, method, standard-state note, accuracy and timing `Unknown`.
- The solver API includes an optional charge constraint, but the automatic
  builder currently supplies neutral gas species only; charged gas species are
  preserved in catalogs and omitted from neutral solver slices with reported
  reasons. This is a disclosed limitation, not silent omission.

## Tiered molecule pipeline (`sim-data::molecule`)

1. **Database** — exact id/name matches or formula candidates across supplied
   catalogs, with catalog id, match kind, source/line, phase, accuracy and any
   available G/H or NASA interval flag. Formula-only matches are labeled as
   formula matches; a SMILES is not claimed identical to a catalog species
   without structure identifiers.
2. **Estimation** — pure-Rust SMILES parser (atoms/bonds/rings/branches,
   aromatic lowercase, bracket charges/H, common organic elements) and
   Joback-Reid group classification using the MIT `thermo` parameter table.
   Available outputs: ideal-gas formation H/G, Cp(T) polynomial coefficients,
   Tb, Tm, Tc, Pc, Vc, Hfus, Hvap; labelled `estimated`, with applicability and
   warnings that aqueous solvation, pKa, redox potentials, activity
   coefficients and kinetics remain Unknown. Verified against the upstream
   acetone example (`Hf = -217830 J/mol`, `Gf = -154540 J/mol`, `Tb =
   322.11 K`).
3. **Quantum** — optional native adapter. `probe_quantum_engine` detects an
   external `xtb` executable on PATH; `run_native_xtb` (CLI `quantum` or
   `molecule --xyz`) runs GFN2-xTB single-point only on an explicit XYZ
   geometry and reports raw total energy (Hartree/J), explicitly not a
   formation Gibbs energy without reference-state/thermal corrections. If
   `xtb` is absent or on WebAssembly, the tier is unavailable with a reason.
   No network download is ever attempted.
4. **Unknown** — default when tiers do not apply, with structured reasons.

## Coverage report (`damalab-cli coverage`, Universal Lab panel)

Schema-versioned JSON containing:

- per-catalog conversion/exclusion reconciliation and full exclusion lists;
- all 118 element rows: catalogs present, aqueous/gas/condensed counts,
  thermo-record presence, Joback atom-domain flag, availability status;
- optional selection closure species count and selected-element status;
- optional molecule pipeline result;
- tier capability summary (database, estimation, native quantum, WASM);
- explicit caveats that coverage is finite and not universal.

## Schema changes

- **DataPack v10**:
  - optional top-level `gas_equilibrium` (`GasEquilibriumModel`,
    `GasCondensedSpeciesRecord`, `GasThermoIntervalRecord` with NASA-9
    coefficients);
  - optional top-level `model_selection` (`ModelSelectionRecord`: catalog id/
    version, selected elements, mode, redox policy, activity model, omitted
    count, note);
  - `ActivityModelRecord::Pitzer { model }` (`PitzerModelRecord`,
    `PitzerParameterRecord`);
  - `Log10KModelRecord::NasaPolynomial { intervals }` with piecewise reaction
    coefficients;
  - validation for all new records, reconciliation checks and model-selection
    metadata.
- **ThermoCatalog schema version 1** (`schema/thermo-catalog.schema.json`):
  metadata, sources/transformations, normalized species/reactions/phases with
  signed terms, logK models, enthalpy, NASA intervals, Pitzer parameters,
  primary master/reference maps and conversion report.
- **CoverageReport schema version 1** (`schema/coverage-report.schema.json`)
  and **MoleculeAnalysis** schema (`schema/molecule-analysis.schema.json`).
- Existing 11 generated packs were regenerated at schema v10 via their
  original conversion/curation commands; all remain validated. M6 combined
  legacy pack retained for regression compatibility.

## UI integration

- Default tab is now **Universal Lab**: catalog selection (phreeqc, wateq4f,
  pitzer, NASA CEA, CHNOSZ), all-118 periodic symbol selector (green available
  / blue selected / grey unavailable), automatic species list and counts,
  build automatic model, load built aqueous model into Lab Bench, coverage
  summary, molecule pipeline panel with Joback details/database matches/quantum
  availability/Unknown reasons, and catalog exclusion summary.
- Universal Lab **interactive 2D models**: the initial screen auto-builds the
  selected automatic model. Aqueous models embed the shared 2D vessel
  (`sim-view::vessel`) with the same vessel styles, stirring RPM, heater
  setpoint, dosing, phase summary and results as Bench. NASA CEA models embed
  a 2D gas/condensed chamber with animated species-coloured gas particles,
  condensed-phase deposit layers, live T/P sliders and drag temperature
  control. The 2D drawings are schematic; computed values come only from the
  solvers.
- Lab Bench default now receives an automatically assembled wateq4f model for
  selected default elements (H,O,Na,Cl,Ag,N,Ca,K,F,C,Fe); `BenchState::set_pack`
  allows swapping to any auto-built aqueous model. Legacy Bench unit tests use
  the explicit M6 pack directly.
- Embedded catalogs add ~4.5 MB JSON to the GUI; compile size is reported in
  verification. No runtime network access.

## Limitations and risks to owner review

- **Not literally any molecule/element**: any element/formula input is accepted,
  but elements without approved catalog records return explicit errors; only
  supported Joback organic structures estimate; quantum is optional native and
  raw-energy-only; aqueous solvation/pKa/redox/kinetics remain Unknown unless
  separately validated.
- Aqueous generated Davies slices declare 273.15–372.7 K (schema v11; capped
  below the 0.1 MPa boiling point because pressure/vapor-liquid phase handling
  is not modelled) with source-derived IAPWS A(T) and source analytical/van't
  Hoff logK expressions where available; reactions lacking source enthalpy are
  held constant in T and explicitly labelled estimated. Pitzer uses IAPWS A_phi(T), approved
  multi-coefficient PHREEQC temperature expressions when every active parameter
  is multi-coefficient, and strictly 298.15 K-only single-value parameters
  otherwise; `Etheta` remains a separate follow-up. Legacy curated packs remain
  298.15 K only because their curated source/logK ranges are 298.15 K. See
  `docs/activity-temperature-review.md`.
- NASA CEA full catalog conversion includes ions, but neutral gas solver slice
  excludes charged species; high-T ionization/plasma equilibrium is not
  enabled. Gas solver has been tested on C/H/O neutral equilibrium.
- PHREEQC phases with unsupported formula syntax (e.g., colon hydrates) and
  exchange/surface/RATES records are excluded and reported; RATES are not
  kinetic models.
- CHNOSZ catalog is lookup/coverage data only; no automatic CHNOSZ standalone
  equilibrium builder is implemented (per-source catalogs are not merged with
  PHREEQC in auto mode).
- RDKit/Indigo native libraries are not bundled; pure-Rust SMILES parser and
  Joback classification support common organic structures and return Unknown
  for unsupported groups/elements.
- Quantum xTB execution path is untested locally because `xtb` is not installed
  in this environment; absence path and WASM gating are tested.
- Joback table is third-party MIT parameter data; provenance/import record
  recorded in `DATA_LICENSES.md`; owner should confirm exact snapshot/table
  approval.
- `serde_json` float_roundtrip feature was enabled to make f64 round trips
  deterministic; this is a feature change to an existing dependency, no new
  crate.

## Verification (run locally)

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test --workspace` — **208 passed, 0 failed, 0 ignored** (29 suites).
- `cargo check -p sim-core|sim-data|sim-view|sim-app --target wasm32-unknown-unknown` — passed (all four).
- `cargo build -p sim-app --bin damalab` (native debug) — passed.
- `damalab-cli validate` — all 11 generated packs valid.
- `damalab-cli verify-import` — all 5 import records (USGS, NASA, IAEA, CHNOSZ, CalebBell/thermo Joback) verified.
- `damalab-cli schema` diffs against `schema/{data-pack,thermo-catalog,coverage-report,molecule-analysis,import-record}.schema.json` — no drift.
- CLI/catalog reproducibility tests reproduce `catalog-phreeqc.json` and committed legacy curated packs byte-for-byte; catalog tests reproduce phreeqc, NASA CEA and CHNOSZ catalogs from their approved sources.
- Not run locally: Trunk web bundle, Windows/Android builds, interactive GUI platform runtime and real native xTB execution (no `xtb` executable installed). WASM compile checks pass; quantum xTB path is native-only and gated with explicit unavailable results on WASM/absence.
