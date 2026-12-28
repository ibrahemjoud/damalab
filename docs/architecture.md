# DamaLab Architecture (M0–M1.5)

## Crate boundaries

```
                 +------------------+
                 |     sim-core     |  typed SI units, accuracy labels, future solvers
                 |  (no I/O, no UI) |
                 +---------+--------+
                           |
                 +---------v--------+
                 |     sim-data     |  schema v2, formulas, validator, units,
                 |  (no fs/network) |  SHA-256 helper, import-record schema
                 +----+--------+----+
                      |        |
        +-------------+        +--------------+
        v                                       v
  +-----------+                           +----------+
  | sim-addons| (placeholder)             | sim-cli  | validate / verify-import / schema
  +-----------+                           +----------+

  +-----------+     +------------------+     +------------------+
  |  sim-view | <-- | sim-app (bin)    |     | sim-app (lib)    |
  |  egui UI  |     | native + wasm    |     | Android cdylib   |
  +-----------+     +------------------+     +------------------+
```

- `sim-core` has no third-party dependencies, forbids unsafe code, and is
  checked for `wasm32-unknown-unknown`. It contains typed SI quantities and
  the shared `AccuracyLabel` type.
- `sim-data` depends on `sim-core`, `serde`, `serde_json`, `toml`, `schemars`,
  `thiserror`, and `sha2` (pinned `=0.11.3`, MIT OR Apache-2.0). Hashing is a
  pure byte function; `sim-data` has no filesystem, network, or UI
  dependencies and is checked for `wasm32-unknown-unknown`.
- `sim-view` depends only on `egui`.
- `sim-app` has a native/web binary target (`damalab`, sharing `src/app.rs`)
  and a separate `cdylib` library target for Android (`android_main`). The
  binary does not depend on the Android `cdylib`.
- `sim-addons` is a placeholder until M7.
- `sim-cli` exposes the validator, import-file verifier, and schema printer
  without requiring a GUI. Its verification logic lives in `src/lib.rs` and is
  unit/integration tested.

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

## Typed units and accuracy (`sim-core`)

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
- Standard-state constants: 298.15 K and 100 000 Pa (1 bar), shared by
  `sim-data` rather than duplicated.

`AccuracyLabel` has the specification's five labels in strength order:
`Measured`, `Calculated`, `Estimated`, `Scripted`, `Unknown`. `weakest`
returns the less certain of two labels and is used to enforce that derived
values are never labelled stronger than their weakest input. `sim-data`
mirrors the enum for serialization/schema generation and converts to/from the
`sim-core` type.

`sim-data::units::Unit` is the closed set of unit symbols accepted in data
files. Each unit knows its physical dimension and conversion factor to SI.
Temperature uses an affine conversion for absolute values. Unknown unit
strings fail deserialization; known units with the wrong dimension fail
validation. `Quantity::to_si()` returns the finite SI value (or `None` if
conversion overflows).

## Data-pack schema v2 (`sim-data::schema`)

Schema version: `2`. Schema v1 packs are rejected with an actionable migration
message because mandatory provenance/origin fields cannot be invented
silently. No production packs exist yet.

A pack contains:

- `schema_version`: must be `2`.
- `pack`: id, name, version, licence, optional description, `reference_state`
  (must be 298.15 K and 100 000 Pa), and `origin`.
- `sources`: each source has id, title, version, licence, accessed date
  (`YYYY-MM-DD`, calendar-validated), `origin`, `reference`, `attribution`,
  optional `upstream_version`, `dataset_id`, `url`, and `notes`.
- `elements`: atomic number, symbol, name, optional `standard_atomic_weight`.
- `species`: id, name, formula, integer charge, phase (`aqueous`, `gas`,
  `liquid`, `solid`), and a map of sourced properties.
- `reactions`: id, optional name, left/right stoichiometric terms, source,
  and optional sourced properties.

### Origin separation

- `Origin::SyntheticFixture`: test-only placeholder data. All sources must be
  synthetic fixtures and values/references/attributions must clearly say they
  are not scientific data. Values must not be labelled `Measured`.
- `Origin::Imported`: represents one imported dataset. It must contain exactly
  one source with `origin = imported`; the pack licence must match that
  source's licence (imported data must not be relicensed as GPL). The source
  must declare `reference`, `attribution`, `upstream_version`, `dataset_id`,
  `url`, `accessed`, and `licence`. Imported packs must not contain
  derivations; derived/transformed values belong in a generated pack.
- `Origin::Generated`: DamaLab-calculated or derived data. Every quantity must
  carry a derivation record; sources may be `generated` or `imported`, not
  `synthetic_fixture`. A derivation whose `quantity.source` is an imported
  source must retain the `original` value.

### Quantity, accuracy, and derivation

Every numeric value is a `Quantity`:

```toml
[species.properties.standard_molar_gibbs_energy]
value = 0.0
unit = "kJ/mol"
uncertainty = { kind = "not_stated" }        # or standard/expanded/range
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "fixture"
accuracy = "unknown"                         # synthetic fixture only
```

Fields:

- `value` (finite), `unit`, `uncertainty`, `temperature_range`, `source`.
- `accuracy`: required `AccuracyLabel`. Numeric values in imported/generated
  packs must not have `Unknown` accuracy; synthetic fixtures may use `Unknown`
  but not `Measured`.
- `derivation`: optional `Derivation` with non-empty `method`, `reason`, and
  `inputs` (each input names a declared source, description, and accuracy).
  Derived accuracy must be no stronger than the weakest input. Optional
  `original` retains the unmodified value/unit/source when a value was
  transformed, normalized, or rounded.

Supported property kinds and required dimensions:

| Property kind | Dimension | Allowed on |
| --- | --- | --- |
| `standard_molar_gibbs_energy`, `standard_molar_enthalpy` | energy per amount | species, reactions |
| `standard_molar_entropy`, `standard_molar_heat_capacity` | energy per amount per temperature | species, reactions |
| `molar_mass` | mass per amount | species |
| `standard_atomic_weight` | mass per amount | element record only |
| `density` | mass per volume | species |
| `log10_equilibrium_constant` | dimensionless (`1` only) | reactions |
| `log10_acid_dissociation_constant` | dimensionless (`1` only) | species |
| `branching_ratio` | dimensionless (`1` or `%`) | species |
| `solubility` | amount per mass | species |
| `half_life` | time | species |
| `decay_constant` | reciprocal time | species |
| `decay_energy` | energy | species |

`log10_acid_dissociation_constant` is documented as `log10 Ka` (not `pKa`);
`log10_equilibrium_constant` is for the reaction written left-to-right.

Validation rules include:

- Standard-state thermodynamic kinds (`standard_molar_gibbs_energy`,
  `standard_molar_enthalpy`, `standard_molar_entropy`,
  `standard_molar_heat_capacity`, `log10_equilibrium_constant`,
  `log10_acid_dissociation_constant`) require a valid temperature range
  containing 298.15 K; `not_applicable` is rejected for these.
- Physical bounds are applied after conversion to SI. `%` is allowed only for
  `branching_ratio` (`50%` = 0.5) and is rejected for log constants.
- Uncertainty ranges must contain the value; standard/expanded uncertainties
  must be finite, non-negative, with positive finite coverage factor where
  applicable.
- Positive/range constraints: molar mass, atomic weight, density, heat
  capacity, half-life, and decay constant must be positive; solubility and
  decay energy non-negative; branching ratio in `[0, 1]` after conversion.
- Duplicate element records, duplicate species/reaction/source ids, duplicate
  reaction-side terms, and duplicate file paths are rejected.
- Reaction element/charge balance uses finite-checked accumulation to avoid
  overflow/NaN holes; the balance tolerance remains `1e-8`.

### Formula parser (`sim-data::formula`)

- Supports all 118 element symbols, case-sensitive (first uppercase, optional
  second lowercase).
- Integer counts after elements/groups; zero counts are rejected.
- Nested `()` and `[]` groups; mismatched or unclosed brackets are rejected.
- Hydrate components separated by `·`, `*`, or `.`, with an optional leading
  component multiplier (`CuSO4·5H2O`).
- Charge is not part of a formula; it is stored in `SpeciesRecord.charge`.
- Current limits: integer counts only, no electron or isotope notation
  (deferred to later chemistry/decay data models).

### JSON Schema

- `schema/data-pack.schema.json` is generated by `damalab-cli schema` from
  the Rust schema via `schemars`.
- `schema/import-record.schema.json` is generated by
  `damalab-cli schema import-record`.
- Both are checked for drift in CI. The Rust validators are authoritative for
  semantic checks.

## Import-record schema (`sim-data::import`)

`ImportRecord` schema version `1` is the machine-readable form of the
dataset-check template in `DATA_LICENSES.md`. Fields:

- `schema_version` (`1`), `dataset_id`, `maintainer`, `upstream_location`,
  `upstream_version`, `accessed`, `licence`, `origin` (`imported`).
- `references` (non-empty citation list with optional DOI/URL) and
  `attribution`.
- `files` (non-empty; relative forward-slash path without traversal, lowercase
  64-hex SHA-256, role `data`/`licence`/`notice`/`reference`/`other`). At
  least one `data` file and one `licence` or `notice` file are required;
  paths must be unique.
- `modifications`: `none` or `documented` with non-empty records containing
  `target`, `method`, `reason`, `original`, `derived`, optional
  `tool_version`.
- `check`: `completed_by`, `completed_date`, `owner_approved`,
  `owner_approval_date`/`owner_approval_reference` (required when approved,
  absent when not), optional `notes`.

Validator (`validate_import_record`) enforces field presence, calendar-valid
dates, id/path/hash formats, required roles, and approval consistency. Two
completed, owner-approved import records exist under `data/imported/`
(`usgs-phreeqc-3.8.6-17100` and `nasa-cea-v3.3.4`); both pass
`verify-import`.

## Hashing and CLI

- `sim-data::digest::sha256_hex` computes lowercase SHA-256 over bytes using
  `sha2`; tests use published SHA-256 known-answer vectors.
- `damalab-cli schema` / `schema import-record` print the JSON Schemas.
- `damalab-cli validate <pack.toml|pack.json>` parses and validates a data
  pack (schema v2).
- `damalab-cli verify-import <record.toml|record.json> --root <dir>` parses
  and validates an import record, then reads each listed file under `--root`,
  checks path containment (including canonicalized symlink escape), and
  compares its SHA-256 with the recorded hash. It is read-only and offline.

## Data layout and separation

- `data/imported/<dataset-id>/` is reserved for unmodified upstream files,
  original licence/notice files, references, and the completed import record.
- `data/generated/<pack-id>/` is reserved for DamaLab-generated/calculated
  data with method, accuracy label, and inputs.
- `.gitattributes` marks both areas `-text` so exact bytes and SHA-256 hashes
  are stable across platforms. `data/README.md` records the convention.
- Currently imported (raw, unmodified, owner-approved 2026-12-28):
  - `data/imported/usgs-phreeqc-3.8.6-17100/`: `phreeqc.dat`, `wateq4f.dat`,
    `pitzer.dat`, `NOTICE`, `import-record.toml`.
  - `data/imported/nasa-cea-v3.3.4/`: `thermo.inp`, `trans.inp`,
    `LICENSE.txt`, `NOTICE.txt`, `import-record.toml`.
- No generated data or parsed DamaLab data packs exist yet; the raw files are
  not yet consumed by code.

## Testing in M0–M1.5

- `sim-core`: typed quantities/conversions and accuracy-label weakest
  propagation.
- `sim-data`: formula parser, unit conversion/percent handling, SHA-256 known
  answers/format, schema v2 pack validation (provenance, origin separation,
  accuracy/derivation, units/reference temperatures, uncertainty, calendar
  dates, duplicates, property restrictions, reaction balance overflow and
  duplicate terms), import-record validation, JSON/TOML round trips, schema
  generation.
- `sim-cli`: schema command output, v2 validation/v1 rejection, offline file
  verification success/tamper/missing/path traversal/symlink escape/missing
  licence role, using temporary synthetic fixtures only.
- Data-source audit, approval status, and mandatory requirements are in
  `DATA_LICENSES.md`.

## Known gaps / deferred

- Raw USGS PHREEQC 3.8.6-17100 and NASA CEA v3.3.4 files are imported and
  hash-verified, but not yet parsed into DamaLab data packs. COD and IAEA data
  are not imported.
- Deferred to later import-preparation milestones: PHREEQC/NASA/COD parsers
  and conversion pipelines; temperature-dependent property models (PHREEQC
  log K expressions, NASA polynomials/transport), pressure applicability and
  source-native reference-state conversion records; Pitzer/activity
  parameters; crystallographic records/units.
- Decay engine (M2), equilibrium (M3), precipitation/gases/redox/heat (M4),
  kinetics (M5), full 2D bench (M6), and data packs/scripting (M7) are not
  implemented. M2 production nuclear data is blocked (IAEA on hold,
  ENSDF/NNDC not approved); M2 may use clearly marked synthetic fixtures only
  unless an exact nuclear dataset is reviewed and approved.
- `sim-core` quantity newtypes still derive `Default`/manual defaults that can
  bypass constructor invariants (e.g. `Temperature::default()` is 0 K);
  revisit when state types are designed.
- Reaction/Formula model has no electron or isotope-aware balance and no
  kinetic-blocking metadata yet; those belong to later milestones.
- `AGENTS.md` and the `.opencode/` agent pack are untracked and still describe
  the earlier pre-decision status; reconcile/commit only with owner approval.
