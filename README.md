<p align="center">
  <img src="DamaLab.png" width="128" height="128" alt="DamaLab icon" />
</p>

# DamaLab

**Live web app (GitHub Pages):** <https://ibrahemjoud.github.io/damalab/>  
**Source repository:** <https://github.com/ibrahemjoud/damalab>

DamaLab is an open-source, offline chemistry lab simulator written in Rust with
`egui` + `wgpu` (`eframe`). It aims to calculate outcomes from species
properties rather than storing reaction outcomes.

Licence: **GPL-3.0-or-later** (see `LICENSE`).

Project icon: source artwork is `DamaLab.svg` / `DamaLab.png`; web, desktop
window, Windows executable, Android launcher, and social-preview assets are
generated with `scripts/generate-icons.py`.

This repository currently contains **M0** (workspace, CI, licence, app shell on
native/web/Android), **M1** (data-licence audit, versioned data schema,
validator, and typed units), and **M1.5** (scientific data foundation: origin/
accuracy/derivation provenance, import-record schema, SHA-256 hashing, and
offline import verification), source-model dataset conversion (schema v13;
legacy v11/v12 accepted),
**M2** (decay engine and CLI), **M3** (aqueous acid/base equilibrium engine,
curated data, CLI, and GUI tab), **M4** (precipitation, fixed-volume gases,
Fe/O2 redox with disabled slow-couple metadata, and reaction heat/heat-loss
estimates), and **M5** (time-dependent isothermal kinetics with Arrhenius
mass-action rate laws, adaptive stiff integration, and synthetic analytic
verification; production kinetic data remain gated), **M6** (2D bench,
effects, probes, panels, accuracy inspector, guided experiments, periodic
table/isotopes and menu views), and the **universal chemistry layer**
(per-source full PHREEQC/NASA CEA/CHNOSZ catalogs, automatic element-driven
model assembly, Pitzer activity model, ideal-gas/pure-condensed equilibrium,
coverage reports and tiered molecule pipeline), and the **universal reaction
foundation** (unified species/reaction representation, sparse stoichiometric
matrix, exact rational balancing, conservation diagnostics, schema v13
optional structure/reaction metadata, CLI `network` inspection and Universal
Lab network diagnostics). The owner-approved USGS PHREEQC
3.8.6-17100, NASA CEA v3.3.4, IAEA LiveChart `ground_states` snapshot
(extraction_date 2023-10-18), and CHNOSZ v2.3.0 OBIGT `organic_aq.csv` are
stored unmodified under `data/imported/` with completed, owner-approved import
records, and converted or curated into validated generated packs under
`data/generated/`. On 2026-12-30 the owner additionally directed importing and
using COD crystal structures (3 selected CIFs), one 90-reaction Open Reaction
Database shard, and NASA/JPL Chemical Kinetics Evaluation 19 (JPL Publication
19-5, 13 Table 1B HOx rows extracted; full PDF archived); see
[`docs/reference-datasets.md`](docs/reference-datasets.md).

All four specification table checks now pass: M2 decay after one half-life,
pure water pH 7.00 ± 0.02, 0.001 mol/kg HCl pH ≈ 3.02 ± 0.05, and 0.1 mol/kg
acetic acid pH ≈ 2.88 ± 0.05. A sourced 0.001 mol/kg NaOH base check also
passes (pH ≈ 11.0 ± 0.05). The owner licensing decision and per-dataset
approvals are recorded in `DATA_LICENSES.md`.

## Workspace

| Crate | Purpose |
| --- | --- |
| `sim-core` | Typed SI quantities, `AccuracyLabel`, M2 Bateman decay, aqueous equilibrium solver (Gibbs minimisation/KKT, Davies and Pitzer activity models with composition-aware evaluation, pure solids, fixed-volume ideal gases, closed-system redox, reaction heat estimates), ideal-gas/pure-condensed element-potential equilibrium solver for NASA CEA data, and M5 TR-BDF2 kinetics. No graphics, file, or network dependencies; builds for native and WebAssembly. |
| `sim-data` | Schema v13 (`DataPack` with optional species structure references and reaction metadata; legacy v11/v12 accepted; Pitzer parameters, NASA-polynomial logK, gas/condensed model and model-selection provenance), separate per-source `ThermoCatalog` schema v1, full mechanical PHREEQC/NASA CEA/CHNOSZ catalog conversion with reconciliation/exclusion reports, automatic element-driven model builder, coverage report, tiered molecule pipeline (database lookup + pure-Rust Joback estimation + optional native xTB adapter), reaction-network adapter, Pitzer/PHREEQC/NASA curation and solver adapters, parsers/validator/schema generator. |
| `sim-addons` | Placeholder for data packs and later sandboxed Rhai scripts. |
| `sim-view` | egui UI: **Universal Lab** (catalog/element selection, automatic species list, model assembly, interactive 2D aqueous vessel, interactive 2D NASA gas/condensed chamber, coverage, molecule pipeline), M6 2D Bench, guided Experiments, Periodic table & isotopes, Settings/Add-ons/3D placeholders, M3 Equilibrium Lab, M2 Decay Lab, Data Browser over embedded packs/catalogs. |
| `sim-app` | eframe application: native binary `damalab`, web entry, Android `cdylib`. |
| `sim-cli` | Headless CLI: validator, import verifier/converter, catalog builder, automatic model builder, aqueous/gas equilibrium runners, Pitzer/Davies reports, molecule pipeline, coverage report, kinetics/decay, schema printer. |

Docs: [`docs/architecture.md`](docs/architecture.md) · [`docs/game-ui.md`](docs/game-ui.md) ·
[`docs/accuracy-policy.md`](docs/accuracy-policy.md) ·
[`docs/m3-equilibrium-review.md`](docs/m3-equilibrium-review.md) ·
[`docs/m5-kinetics-review.md`](docs/m5-kinetics-review.md) ·
[`docs/m6-bench-review.md`](docs/m6-bench-review.md) ·
[`docs/universal-chemistry-review.md`](docs/universal-chemistry-review.md) ·
[`DATA_LICENSES.md`](DATA_LICENSES.md) ·
[`data/README.md`](data/README.md) ·
[`schema/data-pack.schema.json`](schema/data-pack.schema.json) ·
[`schema/thermo-catalog.schema.json`](schema/thermo-catalog.schema.json) ·
[`schema/coverage-report.schema.json`](schema/coverage-report.schema.json) ·
[`schema/molecule-analysis.schema.json`](schema/molecule-analysis.schema.json) ·
[`schema/import-record.schema.json`](schema/import-record.schema.json).

The bundled UI font is DejaVu Sans (Bitstream Vera/DejaVu licence) in
`crates/sim-view/assets/`; its licence text is kept alongside it.

## Build and test

Prerequisites: Rust stable pinned by `rust-toolchain.toml` (tested with
1.99.1), plus platform toolchains for web/Android/Windows.

```sh
# Formatting, lints, tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Native application (Equilibrium Lab + Decay Lab + Data Browser; embedded data)
cargo run -p sim-app --bin damalab

# Headless data-pack and import-record CLI
cargo run -p sim-cli -- validate path/to/pack.json
cargo run -p sim-cli -- network data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- network data/generated/damalab-m3-aqueous-davies-25c/pack.json --json
cargo run -p sim-cli -- balance --species 'H2=H2:0' --species 'O2=O2:0' --species 'H2O=H2O:0' --reactants H2,O2 --products H2O
cargo run -p sim-cli -- crystal data/generated/cod-crystal-structures-2026-12-30/catalog.json --pack data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- jpl data/generated/nasa-jpl-evaluation-19-2020/catalog.json --reaction 'OH + O3' --temperature 298.15
cargo run -p sim-cli -- ord data/generated/open-reaction-database-2026-12-30/catalog.json --query 'C1CCNCC1'
cargo run -p sim-cli -- curate cod data/imported/cod-crystal-structures-2026-12-30/import-record.toml data/imported/cod-crystal-structures-2026-12-30 data/generated/cod-crystal-structures-2026-12-30/catalog.json
cargo run -p sim-cli -- verify-import path/to/import-record.toml --root data/imported/dataset-id
cargo run -p sim-cli -- convert phreeqc data/imported/usgs-phreeqc-3.8.6-17100/import-record.toml data/imported/usgs-phreeqc-3.8.6-17100 phreeqc.dat data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json
cargo run -p sim-cli -- convert nasa-thermo data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 thermo.inp data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json
cargo run -p sim-cli -- convert nasa-transport data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 trans.inp data/generated/nasa-cea-v3.3.4-trans-inp/pack.json
cargo run -p sim-cli -- convert iaea-ground-states data/imported/iaea-livechart-ground-states-2023-10-18/import-record.toml data/imported/iaea-livechart-ground-states-2023-10-18 ground_states.csv data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run -p sim-cli -- decay scenario.toml --database data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run --release -p sim-cli -- decay-audit --database data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run -p sim-cli -- curate equilibrium-m3 data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml data/imported/chnosz-v2.3.0-obigt-organic-aq data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- curate m4-agcl data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json data/generated/damalab-m4-agcl-davies-25c/pack.json
cargo run -p sim-cli -- curate m4-co2-gas data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json data/generated/damalab-m4-co2-gas-davies-25c/pack.json
cargo run -p sim-cli -- curate m4-fe-o2-redox data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json
cargo run -p sim-cli -- equilibrium scenario.toml --database data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- gas-equilibrium --database path/to/gas-pack.json --temperature 1000 --pressure 100000 --elements C=0.1,H=0.4,O=0.2
cargo run -p sim-cli -- catalog build phreeqc data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/generated/catalogs/catalog-phreeqc.json
cargo run -p sim-cli -- catalog build nasa data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json data/generated/catalogs/catalog-nasa-cea.json
cargo run -p sim-cli -- model build data/generated/catalogs/catalog-phreeqc.json --elements H,O,Na,Cl --output /tmp/auto_model.json
cargo run -p sim-cli -- molecule "CC(=O)C" --catalog data/generated/catalogs/catalog-chnosz.json
cargo run -p sim-cli -- coverage --catalog data/generated/catalogs/catalog-phreeqc.json --elements H,O,Na,Cl
cargo run -p sim-cli -- kinetics scenario.toml --database path/to/kinetics-pack.json
cargo run -p sim-cli -- schema > schema/data-pack.schema.json
cargo run -p sim-cli -- schema catalog > schema/thermo-catalog.schema.json
cargo run -p sim-cli -- schema coverage > schema/coverage-report.schema.json
cargo run -p sim-cli -- schema molecule > schema/molecule-analysis.schema.json
cargo run -p sim-cli -- schema import-record > schema/import-record.schema.json
```

### Web

Install `trunk` 0.22.3, the `wasm32-unknown-unknown` target, and
`wasm-bindgen-cli` 0.2.131 (matching `Cargo.lock`), then:

```sh
scripts/build-web.sh --release   # builds the solver Web Worker + app; output in crates/sim-app/dist/
cd crates/sim-app && trunk serve # local development after one worker build
```

The script compiles the dedicated solver worker
(`crates/sim-view/src/worker_bin.rs`), runs `wasm-bindgen --target no-modules`
into `crates/sim-app/worker-dist/`, and then runs Trunk. A prebuilt copy of the
worker JavaScript and wasm is committed there so a plain
`cd crates/sim-app && trunk build --release` (used by CI) also works; re-run
the script after changing the worker source. The web app and the solver worker
both load only locally bundled assets; no network access is required at run
time.

### Windows

On Windows (MSVC toolchain):

```powershell
cargo build --release -p sim-app --bin damalab
# artifact: target\release\damalab.exe
```

CI also builds this on `windows-latest`.

### Android

Requirements: Android SDK, NDK, JDK, `cargo-apk` 0.10.0, and the
`aarch64-linux-android` Rust target. Example local command used for M0:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_ROOT="$ANDROID_HOME/ndk/30.0.16248370"
cargo apk build -p sim-app --lib
# debug APK: target/debug/apk/sim-app.apk
```

The package ID is `org.damalab.app`, the label is `DamaLab`, minimum SDK is 23,
target SDK is 36, and the M0 build targets are `arm64-v8a` (`aarch64`, devices)
and `x86_64` (emulator). The M0 artifact is debug-signed with the standard
local Android debug keystore; no release keystore is committed.

## Current status and known limits

- **M0:** native Linux build launched under the local display; the web build
  rendered the DamaLab shell in headless Chromium (Playwright); the Android
  debug APK launched on an x86_64 emulator (Android 37.2, `-gpu lavapipe`)
  and rendered the shell; the Windows debug `.exe` was cross-compiled for
  `x86_64-pc-windows-gnu` and launched under Wine with `WGPU_BACKEND=vulkan`.
  It has not yet been run on a real Windows machine or ARM Android device;
  CI builds the Windows MSVC release executable and both Android ABIs.
- **M1:** data schema, formula parser, unit validation, provenance checks,
  reaction balance checks, and CLI validator are implemented with tests and a
  generated JSON Schema. The owner licensing decision and audit are in
  `DATA_LICENSES.md`; no dataset may be imported without a completed,
  owner-approved dataset check.
- **M1.5:** schema version 2 adds explicit `origin` separation
  (`synthetic_fixture`, `imported`, `generated`), accuracy labels, derivation
  and original-value records, and mandatory imported-source provenance.
  Validator fixes cover SI-converted bounds (including percent branching
  ratios), log-constant units and reference temperatures, uncertainty range
  containment, calendar dates, duplicate element/species/reaction-term checks,
  property-kind record restrictions, and finite reaction-balance arithmetic.
  The machine-readable `ImportRecord` schema (with SHA-256 file hashes,
  licence/notice roles, references, attribution, modification audit, and
  reviewer/owner sign-off) and `damalab-cli verify-import` are implemented and
  tested with synthetic fixtures.
- **Imported raw datasets (post-M1.5):** USGS PHREEQC 3.8.6-17100
  (`phreeqc.dat`, `wateq4f.dat`, `pitzer.dat`, `NOTICE`), NASA CEA v3.3.4
  (`thermo.inp`, `trans.inp`, `LICENSE.txt`, `NOTICE.txt`), and IAEA LiveChart
  `ground_states` snapshot (`ground_states.csv`, terms and API guide) are
  stored unmodified under `data/imported/` with completed, owner-approved
  import records; `verify-import` passes for all three.
- **Dataset conversion (schema v13; legacy v11/v12 accepted):** `sim-data` parses the approved PHREEQC,
  NASA CEA, and IAEA ground-state files into validated, source-faithful
  generated packs under `data/generated/`
  (`usgs-phreeqc-3.8.6-17100-{phreeqc,wateq4f,pitzer}-dat/pack.json`,
  `nasa-cea-v3.3.4-{thermo,trans}-inp/pack.json`,
  `iaea-livechart-ground-states-2023-10-18/pack.json`). Schema v5 adds an
  optional solver-ready `equilibrium` block while retaining the source-faithful
  record types. Values and tokens are preserved from the source text; every
  source-model record has source id, source line, and accuracy `unknown` (the
  raw files do not state per-record accuracy). COD remains deferred; other
  IAEA endpoints remain on hold.
- **M2:** `sim-core::decay` implements a Bateman-equation solver via matrix
  exponential (uniformization + scaling/squaring with quad-double
  arithmetic) supporting branching and widely separated/near-equal half-lives.
  Rate ratios below 1e-48 return an explicit stiffness error; unmodelled
  branches are routed through an explicit sink compartment; every solve checks
  atom conservation (`tracked + sink = initial` within 1e-10 relative) and
  returns an error if violated. Stiff analytic Bateman tests use expected
  values generated independently by `scripts/decay_bateman_reference.py`
  (Python stdlib Decimal, 120 digits).
  `sim-cli` builds decay networks from the imported IAEA ground-state pack and
  runs `<scenario.toml|json>` files with `damalab-cli decay` (atom inventories,
  activities, conservation/sink accounting, warnings, and source/model
  metadata). Real-data checks pass for Co-60 half-life and the U-238 chain
  (including SF branches treated as reported sinks). Source branch sums above
  100% are explicitly warned and normalized for the stochastic solver (source
  values remain unchanged in the pack); sums below 100% route the unlisted
  remainder to the explicit sink. Half-life values carrying source operators
  `LT`, `AP`, `GT` or `GE` are labelled **estimated** in the CLI/UI/report;
  other IAEA records remain `accuracy = unknown`. Every decaying chain carries
  a ground-state/isomer caveat, and chains containing the Cs-137 -> Ba-137 or
  Th-234 -> Pa-234 ground-state transitions emit chain-specific isomer
  warnings naming the omitted Ba-137m / Pa-234m states. A Q-value-based
  decay-heat estimate (per-nuclide and total watts, with mapped/unaccounted
  activity) is reported with explicit assumptions and unknown source accuracy;
  neutrino/gamma escape, isomer cascades and modes without source Q mappings
  are not modelled. `damalab-cli decay-audit` runs every IAEA ground-state
  nuclide through the solver at four fixed spans (1 µs, 1 s, 1 year,
  1e10 years) and reports every build/solve error and per-span counts; see
  [`docs/m2-decay-audit.md`](docs/m2-decay-audit.md).
- **M3 (equilibrium):**
  - `sim-core::equilibrium` solves constrained aqueous Gibbs-energy
    minimisation as KKT element/charge balances plus mass-action equations,
    using damped Newton in log-molality variables, analytic Jacobian, and
    self-consistent activity coefficients. It reports pH from `a_H+`, ionic
    strength, water activity, species activities/molalities, residuals,
    convergence, warnings, and propagated accuracy. `sim-core::activity`
    defines an `ActivityModel` trait; `sim-core::water` implements the IAPWS
    SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static
    dielectric constant used to derive Debye-Huckel `A(T)` and Pitzer
    `A_phi(T)` (no fitted temperature polynomial; warning above 0.5 mol/kg).
  - `data/generated/damalab-m3-aqueous-davies-25c/pack.json` is reproducibly
    curated with `damalab-cli curate equilibrium-m3` from specific
    `phreeqc.dat` records (water autoprotolysis line 212; HCl association line
    228, analytical expression precedence noted; Na+ spectator line 90; H2O
    molar mass from PHREEQC gfw lines 13/17) and CHNOSZ v2.3.0
    `organic_aq.csv` records (acetic acid line 63; acetate line 88). The
    acetic-acid dissociation `log10 K = -4.757203...` is explicitly derived
    from the CHNOSZ Gibbs energies with `G(H+,aq)=0` convention and documented
    in the pack/provenance; original source values and files are retained. The
    pack stores source lines, hashes, provenance, and honest
    `accuracy = unknown`; the `0.5 mol/kg` warning threshold is a
    project-specification assumption and Davies `A(T)` is derived from IAPWS
    water properties (A = 0.509776 at 298.15 K; accuracy calculated). This
    curated M3 pack is restricted to its declared 298.15 K range and 1 bar by
    its curated logK/source records.
  - `damalab-cli equilibrium scenario.toml --database <pack>` runs scenarios;
    the report prints data sources/licences, method, assumptions, accuracy,
    convergence and conservation residuals, pH, species table, and warnings.
  - Acceptance: pure water at 25 °C gives pH 6.9974 (target 7.00 ±0.02),
    0.001 mol/kg HCl gives pH 3.0156 (target ≈3.02 ±0.05), 0.1 mol/kg acetic
    acid gives pH 2.8816 (target 2.88 ±0.05), and a sourced strong-base check
    gives 0.001 mol/kg NaOH pH 10.9793 (~11.0 ±0.05); element balances are
    ~1e-14 relative. All M3 table checks pass.
  - `sim-view` adds an **Equilibrium Lab** tab for pure water, HCl, NaOH and
    acetic-acid presets plus free reagent/amount input at 25 °C, showing pH,
    species, residuals, warnings, and provenance. The Data Browser shows all
    eleven embedded packs, including M4 phases, gas components, redox-couple
    metadata and heat-capacity records.
  - **PHREEQC reference comparison:** PHREEQC 3.8.6-17100 was built from the
    USGS source archive and run as a local test tool against the approved
    `phreeqc.dat` (plus an input-only custom acetate species pair using the
    CHNOSZ-derived logK). It reproduces the four DamaLab cases within 0.001 pH
    unit and 1% relative ionic strength; see
    [`docs/m3-equilibrium-review.md`](docs/m3-equilibrium-review.md) for input
    decks, values, model differences and limitations.
  - Synthetic-fixture tests cover a weak monoprotic acid, synthetic strong
    acid, random HCl property checks (mass/charge conservation, monotonic pH,
    Davies warning), and failure paths. These fixtures are marked synthetic
    and are not production scientific data.
  - The chemist-facing review packet (models, assumptions, ranges, gaps,
    validation evidence and questions) is
    [`docs/m3-equilibrium-review.md`](docs/m3-equilibrium-review.md).
- **M4 (precipitation, gases, redox, heat — ready for owner review):**
  - Schema v7 adds pure solid phase records (`equilibrium.phases`), pure
    ideal-gas component records (`equilibrium.gases`), redox-couple metadata
    (`equilibrium.redox_couples`, enabled/disabled with mandatory visible note
    for disabled couples), optional reaction/dissolution enthalpies on logK,
    phase and gas records, and optional solvent molar heat capacity. All
    generated packs were regenerated at v7; source Model records and raw
    imports remain untouched.
  - `sim-core::equilibrium` adds active-set solid phase equilibrium
    (appearance when `log10(IAP/K) > 1e-8` log units, removal below `1e-12`
    mol, saturation indices, solid balances/Gibbs terms), fixed-volume
    ideal-gas components (`f = p/(1 bar)`, gas mass action, balances and
    residual), closed-system redox through balanced reactions with no
    separate electron species, and reaction heat (`delta H` from complete
    enthalpy data, solvent-only heat capacity, isothermal/adiabatic/lossy
    modes). Every heat figure (delta H, heat released, modelled heat
    capacity, estimated final temperature, heat accuracy) is labelled
    **Estimated** under the owner-approved M4 scope. Neutral strong-electrolyte
    reagent formulas such as NaOH and HCl are mapped to initial aqueous
    ions/basis species so sourced reaction enthalpies give reaction heat
    (0.001 mol NaOH + 0.001 mol HCl gives -56.353 J with USGS PHREEQC source
    attribution); formulas without a conservative decomposition or missing
    species enthalpies return heat unavailable with an explicit reason, never
    a guessed value. Adiabatic/lossy temperature estimates use a lumped
    Newton-cooling model with user-supplied room temperature, coefficient and
    duration; they ignore re-equilibration at the shifted temperature.
    Peng-Robinson nonideality, water vapour, kinetic rate laws, solute partial
    molar heat capacities, pressure dependence and temperatures beyond
    298.15 K remain out of scope.
  - Curated precipitation pack:
    `data/generated/damalab-m4-agcl-davies-25c/pack.json`
    (`damalab-cli curate m4-agcl` from approved `wateq4f.dat`): aqueous
    H+/OH-, Ag+, Na+, Cl-, NO3-, AgCl(aq), AgCl2-, AgCl3-2, AgCl4-3, AgNO3,
    AgOH, Ag(OH)2-, plus Cerargyrite (`AgCl = Ag+ + Cl-`, `log10 K = -9.75`,
    wateq4f.dat line 3046). **PHREEQC check passes:** 0.001 mol/kgw AgNO3 +
    0.001 mol/kgw NaCl gives 9.858434e-4 mol AgCl vs PHREEQC
    9.858414e-4 mol (difference ~0.0002%, tolerance 2% on amount).
  - Curated CO2 gas pack:
    `data/generated/damalab-m4-co2-gas-davies-25c/pack.json`
    (`damalab-cli curate m4-co2-gas` from approved `phreeqc.dat` +
    `nasa-cea-v3.3.4` `thermo.inp`): H2O/H+/OH-, CO2(aq), HCO3-, CO3-2 and
    `CO2(g)` (`CO2(g) = CO2(aq)`, line 1204); PHREEQC `-delta_h` reaction
    enthalpies retained, water autoprotolysis enthalpy derived from the
    PHREEQC analytical logK expression, and solvent H2O(L) molar heat
    capacity evaluated from NASA CEA `thermo.inp` at 298.15 K
    (75.350557 J/(mol K), NASA interval 273.15–373.15 K). PHREEQC gas logK
    values are defined at the 1 atm standard state (PHREEQC manual:
    `GAS_PHASE` pressure and CO2 Henry constant use atm); curated PHREEQC gas
    records convert `log10 K_bar = log10 K_atm - log10(1.01325)` to DamaLab's
    1 bar standard state, while NASA CEA gas data already use bar. **PHREEQC
    gas check passes:** 0.01 mol CO2 with 1 L fixed headspace at 25 °C gives
    DamaLab pH 4.3483, gas CO2 5.432352e-3 mol, dissolved C 4.567649e-3 mol
    and total pressure 13466.57 Pa vs PHREEQC pH 4.3484, gas CO2
    5.435531e-3 mol, dissolved C 4.564469e-3 mol and 13464.91 Pa
    (differences 0.00013 pH / 0.058% gas / 0.070% dissolved C / 0.012%
    pressure; original tolerance 0.01 pH / 2%, tighter gas-standard-state
    check 0.003 pH / 0.2% gas).
  - Curated Fe/O2 redox pack:
    `data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json`
    (`damalab-cli curate m4-fe-o2-redox` from approved `phreeqc.dat`):
    20 aqueous species (water/O2/Cl/Fe(II)/Fe(III) hydrolysis and chloride
    complexes), O2(g), and a derived balanced reaction
    `4Fe+2 + O2(aq) + 4H+ = 4Fe+3 + 2H2O` with
    `log10 K = 4*(-13.02) - (-86.08) = 34.0` from phreeqc.dat lines 520 and
    218. No electron species is introduced; elements and charge close the
    closed system. The pack marks the Fe/O2 couple enabled (equilibrium only;
    timing Unknown) and explicitly disables nitrogen, sulfur and carbon redox
    couples with visible `DISABLED` notes (no sourced rate laws; the
    specification's N2/nitrate example is recorded). **PHREEQC redox check
    passes:** FeCl2 0.001 mol + Cl 0.002 mol with 0.1 L O2 headspace
    (0.001 mol initial) gives DamaLab pH 3.4522, O2(g) 5.710099e-4 mol,
    O2(aq) 1.789935e-4 mol/kg, Fe+3 3.7925e-5, FeOH+2 5.2097e-4,
    Fe(OH)2+ 4.1154e-4 vs PHREEQC pH 3.4499, O2(g) 5.7121e-4 mol,
    O2(aq) 1.78903e-4, Fe+3 3.6916e-5, FeOH+2 5.2207e-4,
    Fe(OH)2+ 4.1113e-4 (original tolerances 0.01 pH / 2% O2 / 5% major Fe
    species; tighter gas-standard-state check 0.003 pH / 0.5% O2, observed
    O2 differences 0.035% gas / 0.051% aqueous, pH 0.0023). O2 consumption
    also matches Fe(III)/4 stoichiometry to <0.1%.
  - **CO2 heat check passes:** for explicit initial CO2 gas (0.01 mol in
    1 L headspace, 1 kg water, 25 °C) DamaLab isothermal
    `delta H = -90.8626 J` (heat released 90.8626 J) vs a PHREEQC 3.8.6-17100
    reference enthalpy balance of `-90.8895 J` (0.030% difference; tolerance
    2% after converting the PHREEQC gas logK from atm to bar). Every reported
    heat figure is labelled Estimated.
    Adiabatic and lossy temperature estimates follow the documented
    constant-enthalpy/solvent-heat-capacity formulas, ignore re-equilibration,
    and are checked against independent closure tests; reagent formulas that
    do not have a conservative initial-species decomposition report heat
    unavailable with a reason. M3 now also stores PHREEQC-analytical-derived
    water autoprotolysis and HCl association reaction enthalpies for
    formula-reagent heat (M6/M3 NaOH + HCl check -56.353 J). Reference decks
    and outputs are in `docs/reference/m4-phreeqc/`; tests are in
    `crates/sim-cli/tests/m4_reference.rs`.
  - **Tests:** `sim-data` covers M4 pack provenance/reproducibility, phase/
    gas/redox/heat fields and validation; `sim-cli` covers PHREEQC
    comparisons, initial-solid dissolution, initial-gas equilibration,
    carbon/O2/energy conservation, adiabatic/lossy formulas, invalid heat
    options, and CLI reports including visible disabled-couple notes. The
    GUI Data Browser embeds and displays the new M4 packs and their redox/heat
    metadata; M6 adds the interactive Bench, panels and accuracy inspector.
  - **Owner review follow-ups (recorded 2026-12-28):**
    Fe/O2 + disabled N/S/C couples accepted as the equilibrium-only baseline
    (timing Unknown); heat scope accepted with every heat figure labelled
    Estimated and adiabatic/lossy results ignoring re-equilibration; approved
    `wateq4f.dat` was checked for missing Fe-complex enthalpies and **also
    lacks `-delta_h` for FeCl+ (line 1590), FeCl2+ (line 279) and FeCl3
    (line 283)**, so no new source was considered and Fe/O2 heat remains
    unavailable; the previously completed decay items remain in `161d3e8`.
    M5 was subsequently started by the owner and is documented below.
  - Limits/open items: only 298.15 K / 1 bar; ideal gas at 1 bar standard
    state (PHREEQC-sourced gas logK converted from atm to bar; NASA CEA gas
    data use bar natively; no Peng-Robinson/water vapour); Davies for all
    ions; equilibrium
    only (timing Unknown, no kinetic rates); redox packs omit disabled N/S/C
    species; heat uses solvent water heat capacity only (solute partial molar
    heat capacities not included) and constant reaction enthalpy; adiabatic/
    lossy estimates do not re-solve equilibrium at shifted temperature;
    upstream PHREEQC/NASA/CHNOSZ records carry `accuracy = unknown`.
- **Temperature-dependent activity (schema v11):** see
  [`docs/activity-temperature-review.md`](docs/activity-temperature-review.md)
  for IAPWS water-property correlations, derived `A(T)`/`A_phi(T)`, Pitzer
  multi-coefficient rule, single-value 298.15 K-only rule, declared heating
  ranges and verification values.

- **M5 (time-dependent kinetics — synthetic analytic verification; production rate data gated):**
  - Schema v8 adds an optional top-level `kinetics` block with explicit
    species list, balanced-reaction references, mass-action rate laws
    (integer orders 1 or 2), Arrhenius pre-exponential factors with
    order-matched units (`1/s`, `m3/(mol*s)`), activation energies and full
    parameter provenance/uncertainty/temperature ranges. Generated packs are
    now regenerated at schema v13; M5 added no new data pack. Core kinetics
    also supports `KineticRateLaw::GeneralMassAction` for positive empirical
    orders with modified Arrhenius `A T^n exp(-Ea/(R T))` (synthetic analytic
    tests only); schema v13 serializes this law with sourced `KineticValue`
    fields and total orders 1 or 2 matching available rate-constant units.
  - `sim-core::kinetics` integrates constant-volume isothermal batch networks
    with TR-BDF2 (L-stable second-order), step-doubling Richardson
    extrapolation, Newton iterations with an analytic Jacobian, adaptive step
    control, explicit non-convergence errors and post-solve element/charge
    conservation checks.
  - `damalab-cli kinetics scenario.toml|json --database <kinetics-pack.json>`
    runs a scenario and prints method/assumptions, rate laws and provenance,
    integration statistics, conservation residuals, time states, amounts,
    concentrations and rates. A sample scenario uses `schema_version = 1`,
    `temperature_k`, `volume_m3`, `[[initial]]` (`species`, `amount_mol`) and
    `[[times]]` (`value`, time `unit`).
  - **Synthetic tests only:** analytic first-order (`A -> B`), second-order
    equal and unequal initial concentrations (`A + B -> C`), Arrhenius
    temperature scaling, stiff sequential first-order chain
    (`k1 = 1e6 s^-1`, `k2 = 1 s^-1`) vs Bateman solution, charged-species
    conservation, validator failure paths and CLI report tests pass. These
    fixtures are explicitly marked synthetic and are not scientific data.
  - **Data status:** approved `phreeqc.dat`/`wateq4f.dat` contain PHREEQC
    `RATES` scripts (Basic code) rather than structured rate-law records; no
    script was reinterpreted as production kinetic data. No new kinetic
    dataset was imported; the data-licence gate remains open. See
    [`docs/m5-kinetics-review.md`](docs/m5-kinetics-review.md) for equations,
    assumptions, verification values and open questions.
  - Limits: isothermal constant volume; mass-action integer orders 1/2 only;
    no activity-coefficient correction, equilibrium coupling, heat/energy
    coupling or variable volume; timing remains Unknown for equilibrium-only
    data packs; no Kinetics Lab GUI yet.
- **Game bench (M-A through M-F implemented):**
  - The user-facing **Bench** tab is a direct-manipulation game scene drawn with a
    custom wgpu callback inside egui. Bench, Challenge and Mystery modes have no
    sliders, numeric input fields or +/- steppers.
  - **M-A:** tilt-to-pour bottles/wash bottle, fixed 100 ms input increments,
    draggable pH probe, solver pH and live pH curve, accuracy inspector,
    rewind/redo of engine inputs.
  - **M-B:** burette (stopcock arc; one 0.05 mL drop per engine input, up to 30
    drops/s, bottle-loaded), solid jars + spatula + balance (author nominal
    molar masses for weighing; engine receives declared moles), 1/5/10 mL
    pipettes, 1 L sealed flask, hotplate temperature-boundary requests, cosmetic
    stirrer, thermometer, CO2 hold valve, waste bin.
  - **M-C:** illustrative species-colour blending from solver molalities
    (unassigned species colourless and listed), computed precipitate particles
    only when solid exists, gas-mole-increase bubbles, computed pressure readout,
    heat-estimate thermal tint, and "Heat unavailable" with no number when the
    engine has no estimate.
  - **M-D:** five data-driven challenges scored from real solver states (see
    `data/game/challenges.toml`), star ratings with actual numbers; a lab
    notebook that derives net species-change equations, conditions, results and
    badges and exports Markdown.
  - **M-E:** Science view with species, molalities, activity coefficients,
    activities, phases, gas, residuals, convergence, balances and provenance;
    optional off-by-default sound cues from original CC0-dedicated local WAVs.
  - **M-F:** five mystery cases where pH and reagent-addition tests run through
    the engine; Science view/notebook stay locked until correct identification.
    A headless test verifies the engine-generated test signatures distinguish
    all five candidates.
  - **Virtual Lab solution preparation (clean bench):** the Sandbox starts
    with **no default glassware**. The Tools cabinet (far left, scrollable
    dark cabinet) can add any number of empty Beaker/Erlenmeyer flask/Sealed
    flask instances by click or drag, numbered per type; each vessel keeps an
    independent timeline, solver cache, rewind/redo state and solution. Tap a
    vessel to select it, drag to arrange, or drop it on the recessed storage
    shelf above the workspace to put it away with its solution intact. The
    shelf starts at 1 row (5 slots), expands up to 3 rows (15 slots), and can
    be hidden for a larger focus view; tools/chemicals can also be staged on
    it and dragged back or clicked for their action. The Chemicals cabinet
    (far right, scrollable) has a text filter and All/Solutions/Solids/Gas
    chips, distinct padlock styling for engine-locked items, draggable reagent
    cards (pour by swing-arc; drop on a deployed burette to load), solid cards
    (drag onto a vessel or tap-to-scoop/tap-to-add), CO2 gas (drag/hold on a
    vessel), compact 1/5/10 mL pipette mini-cards, wash bottle, burette, pH
    probe, thermometer, stir bar and Waste drop zone. The bench scene itself
    paints only the wall, shelf, glassware holder and heater; flask/vessel
    cards are in Tools, never pre-placed. Heater/Stir act only on the active
    vessel seated on the heater plate, with an explicit refusal message and
    plate label otherwise. Shelf controls sit inline in the top toolbar beside
    Redo and Sound (Hide/Show shelf, + Row, − Row, used/capacity; no dropdown).
    Hiding the shelf enlarges the bench focus view. A compact scene HUD shows
    active-vessel/no-solvent status; notifications are dismissible floating
    toasts. The old Readouts button is replaced by a **pH probe thought
    bubble** that appears only while the pH probe is attached on the bench;
    clicking it hides Tools and Chemicals and opens a zoom view with a
    scrollable readout box on the left and enlarged glassware + probe on the
    right (`← Bench` restores Tools and Chemicals with fresh scroll areas; a
    deployed burette is included in the zoom viewport and is always painted in
    front of the shelf). Dropping a probe anywhere on a water-containing vessel
    attaches it. Whole vessels (and pipettes/solids) can be removed by dropping
    them on the Waste beaker; the deployed burette can be dragged by its
    stand/tube to reposition it and dropped on the shelf or Waste. The top navigation groups primary lab modes in the bar and
    secondary/reference views (Notebook, Equilibrium, Decay, Periodic table,
    Data Browser, Add-ons, Settings, 3D later) in a **More** dropdown. Add
    wash-bottle water and reagents/solids to each vessel to prepare custom
    solutions; empty/no-solvent vessels are marked not calculated rather than
    solved with invented data. Challenges and Mysteries remain single fixed
    vessels; there is no liquid transfer between vessels and reagent pours
    still add solute moles plus tracked volume only (only wash-bottle water
    changes solvent water mass). Sandbox Reset bench returns to the clean
    empty bench and clears the shelf.
  - Solver work stays off the UI thread: native worker thread and dedicated
    solver Web Worker (own wasm module, no shared memory/COOP-COEP). Bottle and
    solid recipes are trial-solved by the engine at startup; unsupported sulfur
    is locked with the engine's refusal text.
  - Honest limits: the curated pack is 298.15 K only, so hotplate holds are
    refused at the declared range limit; no external heat-input model exists.
    Dispensed volume is tracked accounting, not equilibrium solution volume.
    Aqueous reagent/burette/pipette additions add solute moles only; wash bottle
    adds solvent mass. All vessels use fixed ideal-gas headspace. Colours,
    particles, bubbles, stirring, sounds and easing are cosmetic mappings from
    solver outputs; reaction timing is Unknown. Full details and the
    presentation-only inventory are in [`docs/game-ui.md`](docs/game-ui.md).
  - Old numeric full-lab bench moved unchanged to `sim_view::legacy_bench` for
    legacy tests/guided-lab route; it is not Bench/Challenge/Mystery mode.
- **M6 (2D full virtual lab bench and inspector; legacy curated combined model retained):**
  - `sim-view::bench` is a single persistent **full virtual lab**, not a fixed
    experiment selector: one beaker/flask accepts free-form reagents by
    amount (mol) or concentration (mol/L + delivered volume mL), water mass,
    gas headspace volume, initial CO2/O2 gas amounts, heat mode, stirrer and
    heater controls. All approved curated chemistry is available together
    through the combined pack
    `data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json`
    (`damalab-cli curate m6-lab` merging the approved M3 aqueous, M4 AgCl,
    M4 CO2 gas/heat and M4 Fe/O2 redox packs, plus selected Ca/K/F species and
    Calcite/Fluorite phases selected from the approved `phreeqc.dat` source
    pack): acid/base, buffers, Ca/K/F chemistry (for example Ca(OH)2, KOH, HF),
    AgCl/calcite/fluorite precipitation, CO2 gas/heat and Fe/O2 redox can
    coexist in the same vessel.
  - The combined model uses schema v13 (legacy v11/v12) `species_components` conservation
    overrides for organic carbon: `CH3COOH`/`CH3COO-` conserve a separate
    `C_org` component while inorganic C(+4) (CO2/HCO3-/CO3-2) uses `C`.
    This preserves the approved disabled carbon-redox policy while allowing
    organic acid and carbonate/CO2/Fe-O2 chemistry in one solution. The
    package documents the only duplicate-reaction resolution (canonical
    `phreeqc.dat` line 212 water autoprotolysis with derived enthalpy,
    replacing the standalone wateq4f line 676 record in the combined pack).
    Selected Ca/K/F additions are: species `Ca+2`, `K+`, `F-`, `CaOH+`,
    `CaCO3`, `CaHCO3+`, `HF`, `HF2-`, `NaF`, `KHCO3`; phases `calcite` and
    `fluorite` (46 aqueous species, 33 reactions, 13 basis species, 3 phases).
  - The Bench draws a schematic beaker/flask with computed-state-driven
    illustrative effects (pH-based liquid colour, white precipitate particles,
    animated gas bubbles, stirrer mark, heater glow; explicitly schematic).
    Probe buttons show pH, thermometer, gas pressure, solid phase and reaction
    heat; clicking a value or species row opens the **Accuracy inspector**
    (label, value, method, assumptions, sources, warnings). A filterable
    **species table** and **history graph** (pH, estimated temperature, solid
    or gas vs observation step; timing Unknown) sit below. The Decay Lab also
    shows a cached parent-atoms-vs-time graph.
  - **Coverage is finite and honest:** quick buttons include HCl, NaOH, KOH,
    Ca(OH)2, HF, NaCl, NaF, CaCl2, AgNO3, CH3COOH, CO2, FeCl2 and FeCl3.
    Arbitrary formulas can be typed, but any element or oxidation pool without
    approved thermodynamic data (for example S in H2SO4, or carbon in glucose
    C6H12O6) is rejected with an explicit unavailable/data error; DamaLab does
    not invent missing species, element thermodynamics or reaction outcomes.
    Universally available "any molecule/substance/element" equilibrium
    simulation is therefore not claimed; coverage grows only through
    owner-approved data curation.
  - **Experiments** provides optional guided **recipes** loaded into the same
    full lab (AgCl precipitation, acetic-acid/NaOH, CO2 gas+heat, Fe/O2 redox)
    plus a Co-60 Decay Lab shortcut; they do not switch models. Other menu
    views are Periodic table & isotopes (embedded IAEA ground-state data),
    Data Browser, Settings (illustrative-effects toggle), Add-ons (M7
    placeholder) and 3D view (coming later).
  - **Interactive equipment:** four schematic vessel styles (beaker,
    Erlenmeyer flask, test tube, round-bottom flask), stirrer/hotplate with
    live 0–1500 rpm slider and animated stir bar/vortex, heater toggle bounded
    to the active declared range (automatic aqueous models cap at 372.7 K,
    below the 0.1 MPa boiling point), solid-phase dosing (pure solids from the
    active model), CO2/O2 + additional gas-component inputs, and a phase
    summary for liquid/gas/solids. Heating re-solves equilibrium at the
    selected setpoint on automatically assembled Davies models over their
    declared 273.15–372.7 K range using IAPWS-derived A(T) and source
    analytical/van't Hoff logK expressions (missing-enthalpy reactions held
    constant in T are labelled estimated); automatic Pitzer models are
    declared 273.15–372.7 K only when every active interaction has a
    multi-coefficient source record, otherwise 298.15 K only. The heater slider
    is bounded to the active model's declared
    range; legacy curated packs remain 298.15 K-only and out-of-range requests
    return explicit range errors. Stirring RPM is an operating/display record
    only: equilibrium assumes complete mixing and no mixing-rate model is
    available. Concentration dosing computes moles = C × L and does not add
    delivered solvent volume to model water mass. M5 has no production rate
    pack, so no synthetic kinetic fixture is presented as a production
    experiment.
  - Tests cover full-lab recipes and mixed chemistry (AgCl + acetic acid +
    CO2 + Fe/O2 in one vessel), Ca(OH)2/KOH/HF chemistry, calcite/fluorite
    precipitation, organic-carbon separation, C_org/C/Ag/Fe balances, CO2
    gas/heat, concentration dosing, heater range rejection, unsupported
    reagent/formula rejection, periodic table/isotope extraction,
    combined-pack reproducibility, and headless egui rendering of Bench plus
    all menu views.
    See [`docs/m6-bench-review.md`](docs/m6-bench-review.md).
- **Phase 2 general reaction networks (implemented for owner review):** see
  [`docs/phase2-general-networks.md`](docs/phase2-general-networks.md) for the
  common `SimulationStatus`/`SimulationOutcome` interface, solver-error status
  mapping, network/solver compatibility summary, reversible forward-only
  warning, multi-reaction reversible fixtures, and the adapter validation gate
  in equilibrium/kinetics preparation. No new datasets were imported and no
  solver equations/tolerances were changed.
- **Imported reference datasets (owner-directed 2026-12-30):** COD crystal
  structure catalog (three solids matched to M6 phases), ORD 90-reaction lookup
  catalog, and NASA/JPL Evaluation 19 Table 1B HOx kinetics reference catalog.
  See [`docs/reference-datasets.md`](docs/reference-datasets.md). They are
  available as explicit reference/CLI/UI catalogs and are not silently
  injected into solver parameters; JPL's repository CC0 metadata and PDF
  copyright notice conflict is recorded.
- **Universal reaction foundation (schema v13):** see
  [`docs/reaction-foundation.md`](docs/reaction-foundation.md) for unified
  species/reaction/network types, exact balancing, conservation checks, schema
  v12+ optional structure/reaction metadata, compatibility with legacy v11/v12
  packs, CLI `network` command and UI diagnostics. `docs/licence-alternatives.md`
  records research candidates only; no new dataset was imported.
- **Universal chemistry (schema v13; legacy v11/v12 accepted, per-source catalogs and automatic model builder):**
  - Five machine-generated per-source catalogs under `data/generated/catalogs/`:
    full approved `phreeqc.dat` (227 species, 201 reactions, 56 phases),
    `wateq4f.dat` (347 species, 305 reactions, 217 phases), `pitzer.dat`
    (30 species, 13 reactions, 29 phases, 264 Pitzer parameter records),
    NASA CEA `thermo.inp` (2,005 species with NASA-9 Gibbs polynomial
    intervals), and CHNOSZ OBIGT (617 organic aqueous species). Conversion is
    deterministic and records every excluded source record with a reason
    (pseudo-elements, unsupported hydrate formulas, exchange/surface/RATES
    records, reactant-only entries); raw imported files remain untouched.
  - `sim-data::model_builder` automatically selects species/reactions/phases
    from selected elements, performs basis/reaction closure, eliminates the
    electron with an O2/H2O reference, and reports unavailable elements or
    omitted records. Aqueous models can use Davies with IAPWS-derived `A(T)`
    (declared 273.15–372.7 K, capped below the 0.1 MPa boiling point) or
    Pitzer with IAPWS-derived `A_phi(T)` and
    source interaction parameters (`pitzer.dat`): multi-coefficient records
    use the approved PHREEQC temperature expression, single-value records are
    strictly 298.15 K-only, and unsymmetric-mixing `Etheta` remains a separate
    follow-up. NASA CEA
    selections build ideal-gas/pure-condensed models with a new element-
    potential Newton solver; charged CEA species are converted and preserved in
    the catalog but excluded from the neutral gas solver slice with reported
    omissions.
  - CLI: `catalog build`, `model build`, `molecule`, `quantum`, `coverage`,
    `gas-equilibrium`, plus `schema catalog|coverage|molecule`. The GUI starts
    in a new **Universal Lab** view with catalog chooser, all-118-element
    selector, automatic species list, build/load-into-Bench action, coverage
    summary, molecule pipeline panel, and **interactive 2D models inline**:
    automatically assembled aqueous models embed the shared 2D vessel
    (vessel styles, stirring RPM, heater setpoint, dosing, phase summary and
    results), while NASA CEA models show an interactive 2D gas/condensed
    chamber with animated species-coloured particles, condensed deposit
    layers, live T/P sliders and drag temperature control. The Lab Bench
    default model is now automatically built from embedded `wateq4f` catalog
    elements (legacy M6 pack/recipes remain available for regression tests).
  - Bench equipment includes beaker/Erlenmeyer/test-tube/round-bottom vessel
    drawings, interactive stirring RPM and heater setpoint, solid-phase dosing,
    extra gas components, liquid/solid/gas phase summary and a phase-rich
    schematic vessel (solid layer/particles, gas headspace cloud/bubbles,
    stirred vortex and heater glow). Automatically assembled Davies models
    declare an estimated 273.15–372.7 K range for interactive heating (capped
    below the 0.1 MPa boiling point); automatic Pitzer models require
    multi-coefficient parameters for wider heating, and legacy packs remain
    298.15 K-only with explicit errors.
  - Molecule pipeline implements database lookup across catalogs → structure-
    based Joback-Reid estimation (pure Rust, MIT `thermo` JOBACK_GROUPS table;
    explicitly `estimated`, gas/pure-component only, no aqueous solvation/pKa/
    redox/kinetics) → optional native GFN2-xTB adapter (detect/run on explicit
    XYZ only when external `xtb` exists; unavailable in WebAssembly and not
    run automatically) → explicit `Unknown` with reasons.
  - Coverage report (`generate_coverage_report`/`damalab-cli coverage`) gives
    all 118 elements, catalog conversion/exclusion reconciliation, selection
    species counts and molecule analysis. Coverage is finite: only elements/
    species in approved catalogs or documented estimation groups are
    available, never invented.
  - Frozen-redox models preserve input oxidation state: unrepresented states
    (for example FeCl3 Fe(+3) with a Fe(+2)-only frozen model) are refused with
    a clear error instead of being silently reduced, and isolated O2 is omitted
    so it cannot be created from nothing. In particular Ca/C frozen-redox
    models omit O2(aq) (the earlier ~6e-14 trace was an artifact of retaining
    an isolated O2 basis species under frozen-redox filtering) and O2(g).
    Active redox runs emit a visible oxidation-state-change warning naming
    element, from/to state, and reason.
  - Tests cover catalog reproducibility, automatic fluorite model from
    elements, Pitzer NaCl activity coefficient ≈0.658 at 1 mol/kg, frozen-redox
    fallback and FeCl3/NaOH oxidation-state refusal, wateq4f Cu sulfate/chloride
    convergence with and without frozen redox (including competing-phase active
    sets and trace-species pruning warnings), NASA C/H/O gas equilibrium mass
    action/balance closure, Joback acetone/ethanol/acetic-acid/benzene checks,
    molecule tier precedence, coverage counts, CLI commands and headless
    Universal Lab rendering.
    See [`docs/universal-chemistry-review.md`](docs/universal-chemistry-review.md).
- `eframe`'s `accesskit` feature is not enabled in M0 because eframe 0.38.1
  only allows it with the Android `game-activity` backend; the Android entry
  uses the `native-activity` backend. Revisit accessibility when the platform
  build setup is expanded.
- **Not yet implemented / limits:** validated (non-estimated) temperature
  dependence beyond 25 °C; Pitzer >25 °C and `Etheta` unsymmetric mixing;
  charged gas ions in the neutral CEA solver slice; Pitzer/WATEQ/SIT activity
  models beyond Davies and Pitzer; production sourced kinetic rate data
  (schema/solver exists, synthetic fixtures only); mixing-rate/
  diffusion-limited models (stirring is perfect-mixing only); aqueous
  solvation/pKa/redox estimation from structure; bundled RDKit/Indigo native
  integration (pure-Rust SMILES parser is used; optional quantum requires
  external native xTB); interactive Kinetics Lab; add-ons/data packs (M7);
  benchmarks/release (M8); 3D view. M3/M4/universal aqueous output accuracy
  remains `unknown` where upstream PHREEQC/NASA/CHNOSZ records carry no
  per-record accuracy labels; Joback and shifted-temperature extrapolations are
  `estimated`.
