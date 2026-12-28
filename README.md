# DamaLab

DamaLab is an open-source, offline chemistry lab simulator written in Rust with
`egui` + `wgpu` (`eframe`). It aims to calculate outcomes from species
properties rather than storing reaction outcomes.

Licence: **GPL-3.0-or-later** (see `LICENSE`).

This repository currently contains **M0** (workspace, CI, licence, app shell on
native/web/Android), **M1** (data-licence audit, versioned data schema,
validator, and typed units), and **M1.5** (scientific data foundation: schema
v2 origin/accuracy/derivation provenance, import-record schema, SHA-256
hashing, and offline import verification), plus source-model dataset
conversion (schema v3), and **M2** (decay engine and CLI). The
owner-approved USGS PHREEQC 3.8.6-17100, NASA CEA v3.3.4, and IAEA LiveChart
`ground_states` snapshot (extraction_date 2023-10-18) are stored unmodified
under `data/imported/` with completed, owner-approved import records, and
converted into validated, source-faithful generated packs under
`data/generated/`. The M2 decay engine consumes the IAEA pack; no equilibrium
or chemistry solver consumes the PHREEQC/NASA packs yet. The owner licensing
decision and per-dataset approvals are recorded in `DATA_LICENSES.md`.

## Workspace

| Crate | Purpose |
| --- | --- |
| `sim-core` | Typed SI quantities, `AccuracyLabel` (with weakest-label propagation), and the M2 Bateman decay network solver. No graphics, file, or network dependencies; builds for native and WebAssembly. |
| `sim-data` | Data-pack schema v3 (`DataPack`, including source-model records and transformations), formula parser, unit symbols, validator, PHREEQC/NASA CEA/IAEA source parsers, SHA-256 helper, import-record schema (`ImportRecord`) and validator, JSON Schemas. |
| `sim-addons` | Placeholder for data packs and later sandboxed Rhai scripts. |
| `sim-view` | egui UI: M2 Decay Lab and Data Browser over embedded validated generated packs; future bench/panels. |
| `sim-app` | eframe application: native binary `damalab`, web entry, Android `cdylib`. |
| `sim-cli` | Headless CLI: data-pack validator, import-record verifier, dataset converter, decay scenario runner, schema printer. |

Docs: [`docs/architecture.md`](docs/architecture.md) ·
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

# Native application (Decay Lab + Data Browser tabs; embedded data)
cargo run -p sim-app --bin damalab

# Headless data-pack and import-record CLI
cargo run -p sim-cli -- validate path/to/pack.json
cargo run -p sim-cli -- verify-import path/to/import-record.toml --root data/imported/dataset-id
cargo run -p sim-cli -- convert phreeqc data/imported/usgs-phreeqc-3.8.6-17100/import-record.toml data/imported/usgs-phreeqc-3.8.6-17100 phreeqc.dat data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json
cargo run -p sim-cli -- convert nasa-thermo data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 thermo.inp data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json
cargo run -p sim-cli -- convert nasa-transport data/imported/nasa-cea-v3.3.4/import-record.toml data/imported/nasa-cea-v3.3.4 trans.inp data/generated/nasa-cea-v3.3.4-trans-inp/pack.json
cargo run -p sim-cli -- convert iaea-ground-states data/imported/iaea-livechart-ground-states-2023-10-18/import-record.toml data/imported/iaea-livechart-ground-states-2023-10-18 ground_states.csv data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
cargo run -p sim-cli -- decay scenario.toml --database data/generated/iaea-livechart-ground-states-2023-10-18/pack.json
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
- **Dataset conversion (schema v3):** `sim-data` parses the approved PHREEQC,
  NASA CEA, and IAEA ground-state files into validated, source-faithful
  generated packs under `data/generated/`
  (`usgs-phreeqc-3.8.6-17100-{phreeqc,wateq4f,pitzer}-dat/pack.json`,
  `nasa-cea-v3.3.4-{thermo,trans}-inp/pack.json`,
  `iaea-livechart-ground-states-2023-10-18/pack.json`). Schema v3 adds
  `SourceModelRecord` variants for PHREEQC master species, reactions, phases,
  Pitzer/gas/mean-gamma parameters and RATES programs; NASA CEA thermo
  headers/species and transport species; and IAEA ground-state nuclides
  (half-life, decay modes/percentages, Q-values), plus `TransformationRecord`
  entries with input file/hash/method/reason. Values and tokens are preserved
  from the source text; every model record has source id, source line, and
  accuracy `unknown` (the raw files do not state per-record accuracy).
  Solver-ready scalar conversion of PHREEQC/NASA data is not yet performed.
  COD remains deferred; other IAEA endpoints remain on hold.
- **M2:** `sim-core::decay` implements a Bateman-equation solver via matrix
  exponential (uniformization + scaling/squaring with double-double
  arithmetic) supporting branching and widely separated/near-equal half-lives.
  `sim-cli` builds decay networks from the imported IAEA ground-state pack and
  runs `<scenario.toml|json>` files with `damalab-cli decay` (atom inventories,
  activities, conservation/sink accounting, warnings, and source/model
  metadata). Real-data checks pass for Co-60 half-life and the U-238 chain
  (including SF branches treated as reported sinks). Ground-state data only:
  isomers/excited levels are not in this IAEA endpoint and decay heat is not
  yet implemented. Deferred: temperature/pressure-dependent scalar property
  models, isomer/excited-state and decay-radiation datasets, Pitzer/activity
  solver models, and UI attribution screens.
- `eframe`'s `accesskit` feature is not enabled in M0 because eframe 0.38.1
  only allows it with the Android `game-activity` backend; the Android entry
  uses the `native-activity` backend. Revisit accessibility when the platform
  build setup is expanded.
- The decay engine and the Decay Lab GUI consume the IAEA ground-state pack;
  the Data Browser shows all six generated packs. No equilibrium chemistry,
  precipitation, kinetics, or bench experiment UI exists yet. M3 and later
  milestones are not started.
