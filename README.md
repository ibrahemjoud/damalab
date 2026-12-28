# DamaLab

DamaLab is an open-source, offline chemistry lab simulator written in Rust with
`egui` + `wgpu` (`eframe`). It aims to calculate outcomes from species
properties rather than storing reaction outcomes.

Licence: **GPL-3.0-or-later** (see `LICENSE`).

This repository currently contains **M0** (workspace, CI, licence, app shell on
native/web/Android), **M1** (data-licence audit, versioned data schema,
validator, and typed units), and **M1.5** (scientific data foundation: schema
v2 origin/accuracy/derivation provenance, import-record schema, SHA-256
hashing, and offline import verification). No third-party scientific data or
reaction solver is bundled yet; the owner licensing decision is recorded in
`DATA_LICENSES.md`, no dataset check is complete, and the import gate remains
closed.

## Workspace

| Crate | Purpose |
| --- | --- |
| `sim-core` | Typed SI quantities and `AccuracyLabel` (with weakest-label propagation); future state and solvers. No graphics, file, or network dependencies; builds for native and WebAssembly. |
| `sim-data` | Data-pack schema v2 (`DataPack`), formula parser, unit symbols, validator, SHA-256 helper, import-record schema (`ImportRecord`) and validator, JSON Schemas. |
| `sim-addons` | Placeholder for data packs and later sandboxed Rhai scripts. |
| `sim-view` | egui views; currently the empty M0 shell. |
| `sim-app` | eframe application: native binary `damalab`, web entry, Android `cdylib`. |
| `sim-cli` | Headless CLI: data-pack validator, import-record verifier, schema printer. |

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

# Native application
cargo run -p sim-app --bin damalab

# Headless data-pack and import-record CLI
cargo run -p sim-cli -- validate path/to/pack.toml
cargo run -p sim-cli -- verify-import path/to/import-record.toml --root data/imported/dataset-id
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
  `DATA_LICENSES.md`; **no third-party data is bundled or may be imported**
  until individual dataset checks are complete and approved. M1 is complete
  technically and the owner decision is recorded; the per-dataset import gate
  remains closed.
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
  tested with synthetic fixtures only. **No scientific data was imported, no
  dataset check was completed, and M2 has not started.** Deferred to later
  import milestones: PHREEQC/NASA/COD parsers, temperature/pressure-dependent
  property models, isotope/decay records, Pitzer/activity models, and UI
  attribution screens.
- `eframe`'s `accesskit` feature is not enabled in M0 because eframe 0.38.1
  only allows it with the Android `game-activity` backend; the Android entry
  uses the `native-activity` backend. Revisit accessibility when the platform
  build setup is expanded.
- No scientific values, reaction outcomes, solvers, or kinetics are present
  yet. M2 (decay engine) and later milestones are not started.
