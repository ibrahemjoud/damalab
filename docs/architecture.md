# DamaLab Architecture (M0–M1)

## Crate boundaries

```
                 +------------------+
                 |     sim-core     |  typed SI units, later state/solvers
                 |  (no I/O, no UI) |
                 +---------+--------+
                           |
                 +---------v--------+
                 |     sim-data     |  schema, formulas, validator, units
                 +----+--------+----+
                      |        |
        +-------------+        +--------------+
        v                                       v
  +-----------+                           +----------+
  | sim-addons| (placeholder)             | sim-cli  | validate / schema
  +-----------+                           +----------+

  +-----------+     +------------------+     +------------------+
  |  sim-view | <-- | sim-app (bin)    |     | sim-app (lib)    |
  |  egui UI  |     | native + wasm    |     | Android cdylib   |
  +-----------+     +------------------+     +------------------+
```

- `sim-core` has no third-party dependencies, forbids unsafe code, and is
  checked for `wasm32-unknown-unknown`.
- `sim-data` depends on `sim-core`, `serde`, `serde_json`, `toml`, `schemars`,
  and `thiserror`. It has no network or UI dependencies.
- `sim-view` depends only on `egui`.
- `sim-app` has a native/web binary target (`damalab`, sharing `src/app.rs`)
  and a separate `cdylib` library target for Android (`android_main`). The
  binary does not depend on the Android `cdylib`.
- `sim-addons` is a placeholder until M7.
- `sim-cli` exposes the validator and schema printer without requiring a GUI.

## Platform plumbing

- Renderer: eframe 0.38.1 with its default `wgpu` backend (`glow` is not
  enabled).
- Native: `cargo run -p sim-app --bin damalab`.
- Web: Trunk 0.22.3 builds `crates/sim-app/index.html` and the `damalab`
  binary to WebAssembly. The web bootstrap has no external network assets.
- Android: `cargo apk build -p sim-app --lib` builds the `sim_app` `cdylib`
  with the `android-native-activity` backend. ABIs for M0: `arm64-v8a`
  (`aarch64`, devices) and `x86_64` (emulator). Package `org.damalab.app`,
  label `DamaLab`, min SDK 23, target SDK 36.
- Fonts: egui's default bundled fonts are disabled to keep the dependency
  tree under GPL-3.0-compatible licences. `sim-view` embeds DejaVu Sans
  (Bitstream Vera/DejaVu licence, `crates/sim-view/assets/DejaVu-LICENSE.txt`)
  and installs it at startup.
- `accesskit` is intentionally not enabled: eframe 0.38.1 rejects the
  `accesskit` feature with the `android-native-activity` backend. Revisit in a
  later milestone.
- Windows local cross-check used `x86_64-pc-windows-gnu` for the binary;
  CI builds the release `.exe` on a Windows MSVC runner.

## Typed units (`sim-core::units`)

All values are stored in SI base units. Newtypes reject NaN/infinity and
physically invalid values (negative amounts/masses/times, non-positive molar
mass, negative absolute temperature) and provide explicit conversions:

- `Amount` (mol), `Mass` (kg), `Volume` (m³), `Energy` (J), `Time` (s),
  `Pressure` (Pa), `MolarMass` (kg/mol), `MolarEnergy` (J/mol),
  `MolarEntropy` and `MolarHeatCapacity` (J/(mol·K)), `Molality` (mol/kg),
  `MolarConcentration` (mol/m³), `MassDensity` (kg/m³), `Radioactivity` (Bq),
  `FirstOrderRateConstant` (1/s).
- `Temperature` stores kelvin and converts to/from degree Celsius; negative
  kelvin is rejected.
- Standard-state constants: 298.15 K and 100 000 Pa (1 bar).

`sim-data::units::Unit` is the closed set of unit symbols accepted in data
files. Each unit knows its physical dimension and conversion factor to SI.
Temperature uses an affine conversion for absolute values. Unknown unit
strings fail deserialization; known units with the wrong dimension fail
validation.

## Data-pack schema (`sim-data::schema`)

Schema version: `1`. A pack contains:

- `schema_version`: must be `1`.
- `pack`: id, name, version, licence, optional description, and a
  `reference_state` that must be 298.15 K and 100 000 Pa.
- `sources`: each source has id, title, version, licence, accessed date
  (`YYYY-MM-DD`), optional URL, and optional notes.
- `elements`: atomic number, symbol, name, optional `standard_atomic_weight`.
- `species`: id, name, formula, integer charge, phase (`aqueous`, `gas`,
  `liquid`, `solid`), and a map of sourced properties.
- `reactions`: id, optional name, left/right stoichiometric terms, source,
  and optional sourced properties.

Every numeric value is a `Quantity`:

```toml
[species.properties.standard_molar_gibbs_energy]
value = -237.13
unit = "kJ/mol"
uncertainty = { kind = "not_stated" }        # or standard/expanded/range
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "source-id"
```

Supported property kinds and required dimensions:

| Property kind | Dimension |
| --- | --- |
| `standard_molar_gibbs_energy`, `standard_molar_enthalpy` | energy per amount |
| `standard_molar_entropy`, `standard_molar_heat_capacity` | energy per amount per temperature |
| `molar_mass`, `standard_atomic_weight` | mass per amount |
| `density` | mass per volume |
| `log10_equilibrium_constant`, `log10_acid_dissociation_constant`, `branching_ratio` | dimensionless |
| `solubility` | amount per mass |
| `half_life` | time |
| `decay_constant` | reciprocal time |
| `decay_energy` | energy |

For standard-state thermodynamic properties the temperature range must be a
valid range containing 298.15 K. Values that are physically required to be
positive (molar mass, density, heat capacity, half-life, decay constant) are
checked; branching ratios must be in `[0, 1]`; solubility and decay energy
must be non-negative.

`uncertainty` must be present as one of `not_stated`, `standard`, `expanded`
(with positive coverage factor), or `range` (min ≤ max). Provenance is not
optional: every `Quantity` names a source that must exist in `sources` with a
non-empty version and licence. The validator also rejects empty source
references and empty metadata fields.

### Formula parser (`sim-data::formula`)

- Supports all 118 element symbols, case-sensitive (first uppercase, optional
  second lowercase).
- Integer counts after elements/groups; zero counts are rejected.
- Nested `()` and `[]` groups; mismatched or unclosed brackets are rejected.
- Hydrate components separated by `·`, `*`, or `.`, with an optional leading
  component multiplier (`CuSO4·5H2O`).
- Charge is not part of a formula; it is stored in `SpeciesRecord.charge`.

### Reaction validation

Reactions must reference declared species, have finite positive coefficients,
and balance every element and the total charge within `1e-8`. Reactions also
need a source id. No reaction outcome is hardcoded in the core.

### JSON Schema

`schema/data-pack.schema.json` is generated from the Rust schema by
`damalab-cli schema` (via `schemars`) and checked for drift in CI. The Rust
validator is authoritative for semantic checks (provenance resolution,
temperature range, reaction balance, sign constraints).

## Testing in M0–M1

- Unit tests for quantities and conversions (`sim-core`).
- Formula parser tests, unit tests, and validator tests for valid packs,
  missing provenance, bad units, unbalanced elements/charge, reference state,
  metadata, uncertainty, temperature ranges, duplicates, and dates.
- The validator rejects malformed TOML/JSON at parse time.
- Data-source audit and licence status are in `DATA_LICENSES.md`.

## Known gaps / deferred

- Actual scientific data import, decay engine (M2), equilibrium (M3),
  precipitation/gases/redox/heat (M4), kinetics (M5), full 2D bench (M6), and
  data packs/scripting (M7) are not implemented.
- The schema currently covers chemistry species/elements/reactions. Isotope
  and decay-chain records will be added in M2 without redesigning the
  quantity/provenance model.
- Molarity-to-molality conversion needs sourced density data; it is not
  implemented and no default density is guessed.
- The owner licensing decision is recorded in `DATA_LICENSES.md`, but no
  scientific data may be imported until individual dataset checks are
  complete and the updated policy is approved. Import hashes, licence/notice
  retention, and imported-vs-generated separation still need enforcement in
  the schema/validator before the first import.
