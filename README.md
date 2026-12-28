# DamaLab

DamaLab is an open-source, offline chemistry lab simulator written in Rust with
`egui` + `wgpu` (`eframe`). It aims to calculate outcomes from species
properties rather than storing reaction outcomes.

Licence: **GPL-3.0-or-later** (see `LICENSE`).

This repository currently contains **M0** (workspace, CI, licence, app shell on
native/web/Android), **M1** (data-licence audit, versioned data schema,
validator, and typed units), and **M1.5** (scientific data foundation: origin/
accuracy/derivation provenance, import-record schema, SHA-256 hashing, and
offline import verification), source-model dataset conversion (schema v8),
**M2** (decay engine and CLI), **M3** (aqueous acid/base equilibrium engine,
curated data, CLI, and GUI tab), **M4** (precipitation, fixed-volume gases,
Fe/O2 redox with disabled slow-couple metadata, and reaction heat/heat-loss
estimates), and **M5** (time-dependent isothermal kinetics with Arrhenius
mass-action rate laws, adaptive stiff integration, and synthetic analytic
verification; production kinetic data remain gated). The owner-approved USGS PHREEQC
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
| `sim-core` | Typed SI quantities, `AccuracyLabel`, the M2 Bateman decay solver, the M3/M4 aqueous equilibrium solver (Gibbs minimisation/KKT, Davies activity trait, pure solid phase precip/dissolution, fixed-volume ideal-gas components and gas mass action, closed-system redox via balanced reactions, reaction enthalpy and heat/adiabatic/loss estimates), and the M5 kinetics solver (TR-BDF2 adaptive stiff integration, Arrhenius mass-action rate laws, conservation checks). No graphics, file, or network dependencies; builds for native and WebAssembly. |
| `sim-data` | Data-pack schema v8 (`DataPack`, source-model records, transformations, equilibrium model including pure solid phases, ideal-gas components, redox-couple metadata, reaction enthalpy and solvent heat capacity, kinetics model and validation), PHREEQC/CHNOSZ/NASA curation and solver-model adapter, CHNOSZ/PHREEQC/NASA CEA/IAEA parsers, formula parser, unit symbols, validator, SHA-256 helper, import-record schema and validator, JSON Schemas. |
| `sim-addons` | Placeholder for data packs and later sandboxed Rhai scripts. |
| `sim-view` | egui UI: M3 Equilibrium Lab, M2 Decay Lab, and Data Browser over embedded validated generated packs; future bench/panels. |
| `sim-app` | eframe application: native binary `damalab`, web entry, Android `cdylib`. |
| `sim-cli` | Headless CLI: data-pack validator, import-record verifier, dataset converter, M3/M4 equilibrium curation and scenario runner (solids, gases, redox metadata, heat options), M5 kinetics scenario runner, decay scenario runner, schema printer. |

Docs: [`docs/architecture.md`](docs/architecture.md) ·
[`docs/m3-equilibrium-review.md`](docs/m3-equilibrium-review.md) ·
[`docs/m5-kinetics-review.md`](docs/m5-kinetics-review.md) ·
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
cargo run -p sim-cli -- curate m4-co2-gas data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json data/generated/damalab-m4-co2-gas-davies-25c/pack.json
cargo run -p sim-cli -- curate m4-fe-o2-redox data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json
cargo run -p sim-cli -- equilibrium scenario.toml --database data/generated/damalab-m3-aqueous-davies-25c/pack.json
cargo run -p sim-cli -- kinetics scenario.toml --database path/to/kinetics-pack.json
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
- **Dataset conversion (schema v8):** `sim-data` parses the approved PHREEQC,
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
    ten embedded packs, including M4 phases, gas components, redox-couple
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
    **Estimated** under the owner-approved M4 scope. Adiabatic/lossy
    temperature estimates use a lumped Newton-cooling model with
    user-supplied room temperature, coefficient and duration; they ignore
    re-equilibration at the shifted temperature. Missing thermochemical data
    returns heat unavailable with a reason, never a guessed value.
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
    (75.350557 J/(mol K), NASA interval 273.15–373.15 K). **PHREEQC gas
    check passes:** 0.01 mol CO2 with 1 L fixed headspace at 25 °C gives
    DamaLab pH 4.3467, gas CO2 5.399760e-3 mol, dissolved C 4.600240e-3 mol
    and total pressure 13385.77 Pa vs PHREEQC pH 4.3484, gas CO2
    5.435531e-3 mol, dissolved C 4.564469e-3 mol and 13464.91 Pa
    (differences 0.0017 pH / 0.66% gas / 0.78% dissolved C / 0.59% pressure;
    tolerances 0.01 pH / 2%).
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
    (0.001 mol initial) gives DamaLab pH 3.4521, O2(g) 5.6921e-4 mol,
    O2(aq) 1.807934e-4 mol/kg, Fe+3 3.7915e-5, FeOH+2 5.2097e-4,
    Fe(OH)2+ 4.1157e-4 vs PHREEQC pH 3.4499, O2(g) 5.7121e-4 mol,
    O2(aq) 1.78903e-4, Fe+3 3.6916e-5, FeOH+2 5.2207e-4,
    Fe(OH)2+ 4.1113e-4 (tolerances 0.01 pH / 2% O2 / 5% major Fe species;
    all observed differences <3%). O2 consumption also matches Fe(III)/4
    stoichiometry to <0.1%.
  - **CO2 heat check passes:** for explicit initial CO2 gas (0.01 mol in
    1 L headspace, 1 kg water, 25 °C) DamaLab isothermal
    `delta H = -91.5124 J` (heat released 91.5124 J) vs a PHREEQC 3.8.6-17100
    reference enthalpy balance of `-90.8895 J` (0.69% difference; tolerance
    2%; dominated by 1 bar vs 1 atm gas standard pressure and the gas/
    aqueous split). Every reported heat figure is labelled Estimated.
    Adiabatic and lossy temperature estimates follow the documented
    constant-enthalpy/solvent-heat-capacity formulas, ignore re-equilibration,
    and are checked against independent closure tests; additions specified
    only as element totals report heat unavailable with a reason. Reference
    decks and outputs are in `docs/reference/m4-phreeqc/`; tests are in
    `crates/sim-cli/tests/m4_reference.rs`.
  - **Tests:** `sim-data` covers M4 pack provenance/reproducibility, phase/
    gas/redox/heat fields and validation; `sim-cli` covers PHREEQC
    comparisons, initial-solid dissolution, initial-gas equilibration,
    carbon/O2/energy conservation, adiabatic/lossy formulas, invalid heat
    options, and CLI reports including visible disabled-couple notes. The
    GUI Data Browser embeds and displays the new M4 packs and their redox/heat
    metadata; the dedicated interactive bench is M6.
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
    state (no Peng-Robinson/water vapour); Davies for all ions; equilibrium
    only (timing Unknown, no kinetic rates); redox packs omit disabled N/S/C
    species; heat uses solvent water heat capacity only (solute partial molar
    heat capacities not included) and constant reaction enthalpy; adiabatic/
    lossy estimates do not re-solve equilibrium at shifted temperature;
    upstream PHREEQC/NASA/CHNOSZ records carry `accuracy = unknown`.
- **M5 (time-dependent kinetics — synthetic analytic verification; production rate data gated):**
  - Schema v8 adds an optional top-level `kinetics` block with explicit
    species list, balanced-reaction references, mass-action rate laws
    (integer orders 1 or 2), Arrhenius pre-exponential factors with
    order-matched units (`1/s`, `m3/(mol*s)`), activation energies and full
    parameter provenance/uncertainty/temperature ranges. All generated packs
    were regenerated at schema v8; no new data pack was added.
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
- `eframe`'s `accesskit` feature is not enabled in M0 because eframe 0.38.1
  only allows it with the Android `game-activity` backend; the Android entry
  uses the `native-activity` backend. Revisit accessibility when the platform
  build setup is expanded.
- **Not yet implemented:** temperature-dependent Davies `A` and validated
  >25 °C ranges; Pitzer activity; production sourced kinetic rate data
  (schema/solver exists, synthetic fixtures only); full 2D bench (M6); data
  packs/scripting (M7). M3/M4 output accuracy is `unknown` because upstream
  PHREEQC, NASA and CHNOSZ records carry no per-record accuracy labels.
