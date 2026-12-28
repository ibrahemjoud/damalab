# DamaLab

DamaLab is an open-source, offline chemistry lab simulator written in Rust with
`egui` + `wgpu` (`eframe`). It aims to calculate outcomes from species
properties rather than storing reaction outcomes.

Licence: **GPL-3.0-or-later** (see `LICENSE`).

This repository currently contains **M0** (workspace, CI, licence, app shell on
native/web/Android), **M1** (data-licence audit, versioned data schema,
validator, and typed units), and **M1.5** (scientific data foundation: origin/
accuracy/derivation provenance, import-record schema, SHA-256 hashing, and
offline import verification), source-model dataset conversion (schema v6),
**M2** (decay engine and CLI), **M3** (aqueous acid/base equilibrium engine,
curated data, CLI, and GUI tab), and **M4 in progress** (AgCl precipitation
and fixed-volume CO2 gas stages; redox and heat pending). The owner-approved USGS PHREEQC
3.8.6-17100, NASA CEA v3.3.4, IAEA LiveChart `ground_states` snapshot
(extraction_date 2023-10-18), and CHNOSZ v2.3.0 OBIGT `organic_aq.csv` are
stored unmodified under `data/imported/` with completed, owner-approved import
records, and converted or curated into validated generated packs under
`data/generated/`.

All four specification table checks now pass: M2 decay after one half-life,
pure water pH 7.00 ± 0.02, 0.001 mol/kg HCl pH ≈ 3.02 ± 0.05, and 0.1 mol/kg
acetic acid pH ≈ 2.88 ± 0.05. A sourced 0.001 mol/kg NaOH base check also
passes (pH ≈ 11.0 ± 0.05). The owner licensing decision and per-dataset
approvals are recorded in `DATA_LICENSES.md`.

## Workspace

| Crate | Purpose |
| --- | --- |
| `sim-core` | Typed SI quantities, `AccuracyLabel`, the M2 Bateman decay solver, and the M3/M4 aqueous equilibrium solver (Gibbs minimisation/KKT, Davies activity trait, pure solid phase precip/dissolution, fixed-volume ideal-gas components and gas mass action). No graphics, file, or network dependencies; builds for native and WebAssembly. |
| `sim-data` | Data-pack schema v6 (`DataPack`, source-model records, transformations, equilibrium model including pure solid phases and ideal-gas components, gas curation), PHREEQC/CHNOSZ curation and solver-model adapter, CHNOSZ/PHREEQC/NASA CEA/IAEA parsers, formula parser, unit symbols, validator, SHA-256 helper, import-record schema and validator, JSON Schemas. |
| `sim-addons` | Placeholder for data packs and later sandboxed Rhai scripts. |
| `sim-view` | egui UI: M3 Equilibrium Lab, M2 Decay Lab, and Data Browser over embedded validated generated packs; future bench/panels. |
| `sim-app` | eframe application: native binary `damalab`, web entry, Android `cdylib`. |
| `sim-cli` | Headless CLI: data-pack validator, import-record verifier, dataset converter, M3/M4 equilibrium curation and scenario runner, decay scenario runner, schema printer. |

Docs: [`docs/architecture.md`](docs/architecture.md) ·
[`docs/m3-equilibrium-review.md`](docs/m3-equilibrium-review.md) ·
[`DATA_LICENSES.md`](DATA_LICENSES.md) ·
[`data/README.md`](data/README.md) ·
[`schema/data-pack.schema.json`](schema/data-pack.schema.json) ·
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
cargo run -p sim-cli -- verify-import path/to/import-record.toml --root data/imported/dataset-id
cargo run -p sim-cli -- convert phreeqc data/imported/usgs-phreeqc-3.8.6-17100/import-record.toml data/imported/usgs-phreeqc-3.8.6-17100 phreeqc.dat data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json
cargo run -p sim-cli -- convert nasa-thermo data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 thermo.inp data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json
cargo run -p sim-cli -- convert nasa-transport data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 trans.inp data/generated/nasa-cea-v3.3.4-trans-inp/pack.json
cargo run -p sim-cli -- convert iaea-ground-states data/imported/iaea-livechart-ground-states-2023-10-18/import-record.toml data/imported/iaea-livechart-ground-states-2023-10-18 ground_states.csv data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run -p sim-cli -- decay scenario.toml --database data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run -p sim-cli -- curate equilibrium-m3 data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml data/imported/chnosz-v2.3.0-obigt-organic-aq data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- curate m4-agcl data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json data/generated/damalab-m4-agcl-davies-25c/pack.json
cargo run -p sim-cli -- equilibrium scenario.toml --database data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- schema > schema/data-pack.schema.json
cargo run -p sim-cli -- schema import-record > schema/import-record.schema.json
```

### Web

Install `trunk` 0.22.3 (or let CI download it), then:

```sh
cd crates/sim-app
trunk build --release     # output in crates/sim-app/dist/
trunk serve               # local development server
```

The web build loads its assets locally; no network access is required at run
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
- **Dataset conversion (schema v6):** `sim-data` parses the approved PHREEQC,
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
  (including SF branches treated as reported sinks). Ground-state data only:
  isomers/excited levels are not in this IAEA endpoint and decay heat is not
  yet implemented.
- **M3 (equilibrium):**
  - `sim-core::equilibrium` solves constrained aqueous Gibbs-energy
    minimisation as KKT element/charge balances plus mass-action equations,
    using damped Newton in log-molality variables, analytic Jacobian, and
    self-consistent activity coefficients. It reports pH from `a_H+`, ionic
    strength, water activity, species activities/molalities, residuals,
    convergence, warnings, and propagated accuracy. `sim-core::activity`
    defines an `ActivityModel` trait with a data-parameterised Davies
    implementation (no hardcoded `A`; warning above 0.5 mol/kg; no invented
    temperature dependence).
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
    `accuracy = unknown`; the `A = 0.509` and `0.5 mol/kg` warning threshold
    are labelled project-specification assumptions. Temperature is restricted
    to 298.15 K and pressure to 1 bar.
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
    nine embedded packs, including M4 phases and gas components.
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
- **M4 (in progress — precipitation and gas stages):**
  - Schema v6 adds optional pure solid phase records (`equilibrium.phases`) and
    pure ideal-gas component records (`equilibrium.gases`). All generated
    packs were regenerated at v6.
  - `sim-core::equilibrium` adds active-set solid phase equilibrium:
    appearance when `log10(IAP/K) > 1e-8` log units, removal when a present
    phase falls below `1e-12` mol, solid mass balances, saturation indices,
    phase-equilibrium residuals, and relative Gibbs energy including solids.
    Initial solids may dissolve. It also adds fixed-volume ideal-gas
    components with fugacity `f = p/(1 bar)`, gas mass-action rows
    `sum nu ln a_i - ln f_g - log10 K = 0`, gas element balances, gas residual
    reporting, and gas Gibbs contribution. Gas–aqueous equilibrium is solved
    simultaneously with aqueous and solid phases. Peng-Robinson nonideality,
    water vapour, and pressure dependence are not included.
  - Curated precipitation pack:
    `data/generated/damalab-m4-agcl-davies-25c/pack.json`
    (`damalab-cli curate m4-agcl` from the approved `wateq4f.dat` source
    pack): aqueous H+/OH-, Ag+, Na+, Cl-, NO3-, AgCl(aq), AgCl2-, AgCl3-2,
    AgCl4-3, AgNO3, AgOH, Ag(OH)2-, plus the Cerargyrite (AgCl) phase
    (`AgCl = Ag+ + Cl-`, `log10 K = -9.75`, wateq4f.dat line 3046).
    Source `-gamma` parameters are not used; Davies is applied to all ions
    (documented; PHREEQC cross-check uses stock extended Debye-Huckel for
    inorganic ions).
  - **AgCl check passes:** mixing 0.001 mol/kgw each of AgNO3 and NaCl gives
    **9.858434e-4 mol** AgCl precipitated vs PHREEQC 3.8.6-17100
    **9.858414e-4 mol** (difference ~0.0002%, acceptance tolerance 2% on
    amount). PHREEQC reference input/output are stored under
    `docs/reference/m4-phreeqc/`; test in `crates/sim-cli/tests/m4_reference.rs`.
    Initial-solid dissolution, undersaturated complete dissolution, pure-water
    absence, and element/charge conservation tests pass.
  - Curated gas pack:
    `data/generated/damalab-m4-co2-gas-davies-25c/pack.json`
    (`damalab-cli curate m4-co2-gas` from the approved `phreeqc.dat` source
    pack): H2O/H+/OH-, CO2(aq), HCO3-, CO3-2, and the `CO2(g)` ideal-gas
    component (`CO2(g) = CO2(aq)`, `phreeqc.dat` line 1204, analytical logK
    retained; source Peng-Robinson parameters not used).
    `damalab-cli equilibrium` scenarios accept `[gas_phase] volume_m3` and
    `[[gas_phase.initial]]`; the report prints gas amounts, partial pressures,
    fugacity, total pressure, and gas residual.
  - **CO2 gas check passes:** 0.01 mol CO2 with a 1 L fixed headspace at 25 °C
    gives DamaLab pH 4.3467, gas CO2 5.399760e-3 mol, dissolved C
    4.600240e-3 mol, and total pressure 13385.77 Pa vs PHREEQC 3.8.6-17100 pH
    4.3484, gas CO2 5.435531e-3 mol, dissolved C 4.564469e-3 mol, and
    13464.91 Pa (differences 0.0017 pH, 0.66% gas, 0.78% dissolved C, 0.59%
    pressure; test tolerances 0.01 pH / 2%). The main differences are
    DamaLab's ideal gas at 1 bar vs PHREEQC Peng-Robinson at 1 atm standard
    pressure and Davies vs stock extended Debye-Huckel activity. Initial-gas
    equilibration and carbon conservation tests are included.
  - Remaining M4 work (not yet implemented): redox with disabled-couple
    metadata, heat/enthalpy and heat-loss model, their PHREEQC comparisons,
    and expanded GUI support for M4 phase/gas results beyond the Data Browser.
- `eframe`'s `accesskit` feature is not enabled in M0 because eframe 0.38.1
  only allows it with the Android `game-activity` backend; the Android entry
  uses the `native-activity` backend. Revisit accessibility when the platform
  build setup is expanded.
- **Not yet implemented:** temperature-dependent Davies `A` and validated
  >25 °C ranges; Pitzer activity; M4 redox and heat; kinetics (M5);
  full 2D bench (M6); data packs/scripting (M7). M3/M4 output accuracy is
  `unknown` because upstream PHREEQC and CHNOSZ records carry no per-record
  accuracy labels.
