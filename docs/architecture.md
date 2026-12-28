# DamaLab Architecture (M0–M3: data foundation, decay, equilibrium)

## Crate boundaries

```
                 +------------------+
                 |     sim-core     |  typed SI units, accuracy labels, decay + equilibrium solvers
                 |  (no I/O, no UI) |
                 +---------+--------+
                           |
                 +---------v--------+
                 |     sim-data     |  schema v6, formulas, validator, units,
                 |  (no fs/network) |  parsers/curation, SHA-256, import records, model adapter
                 +----+--------+----+
                      |        |
        +-------------+        +--------------+
        v                                       v
  +-----------+                           +----------+
  | sim-addons| (placeholder)             | sim-cli  | validate / verify-import / convert / curate / equilibrium / decay / schema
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
- `sim-view` depends on `egui`, `sim-core`, and `sim-data`; it embeds the nine validated generated packs at compile time and owns only presentation/interaction state.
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

## Data-pack schema v6 (`sim-data::schema`)

Schema version: `6`. Schema v1–v5 packs are rejected with an actionable
migration message because mandatory provenance/source-model/equilibrium
fields cannot be invented silently. Schema v5 added the solver-ready
`equilibrium` block (aqueous + pure solids); schema v6 adds pure ideal-gas
component records. Existing generated packs were regenerated at v6.

A pack contains:

- `schema_version`: must be `6`.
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
- `source_models`: source-faithful model records converted from imported
  datasets (PHREEQC database and NASA CEA thermo/transport records).
- `transformations`: conversion records referencing the unmodified input file
  path, SHA-256, parser method, reason, and original-retention flag.
- `equilibrium` (optional): solver-ready aqueous model containing species and
  reaction references, basis species, solvent molar mass, `log10 K(T)` models
  (constant, van't Hoff, or PHREEQC analytical expression), activity model
  and parameters, water-activity model, standard-state notes, pure solid
  phase records (`phases`) with formula, aqueous `lhs`/`rhs` dissolution
  reaction (`solid + lhs = rhs`), logK model and provenance, and (schema v6)
  pure ideal-gas records (`gases`) with formula, aqueous dissolution
  `lhs`/`rhs` (`gas + lhs = rhs`), logK model and provenance. All top-level
  `species` remain aqueous; phases and gases are declared in their own blocks.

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
  source must retain the `original` value. Packs with `source_models` or
  `transformations` must be generated packs, and every transformation must
  reference an imported source with a valid relative input path, 64-hex
  SHA-256, method, reason, and `original_retained = true`.

### Source-model records

`SourceModelRecord` (internally tagged by `kind`) preserves imported source
data that is not yet converted into solver-curated scalar quantities:

- PHREEQC: `phreeqc_master_species`, `phreeqc_species`, `phreeqc_phase`,
  `phreeqc_gas_binary_parameter`, `phreeqc_pitzer_parameter`,
  `phreeqc_mean_gamma`, `phreeqc_rate_program`. Every record has `source`,
  `source_line`, `accuracy`, and source-faithful fields. Reaction/phase
  options store the source option name (without leading `-`, lower-case) and
  exact argument tokens in order; semicolon-separated source options are split
  into separate entries. Supported options are validated for numeric arity
  and units as written (`log_k`, `delta_h`, `analytic`, `analytical`,
  `analytical_expression`, `gamma`, `vm`, `viscosity`, `dw`, `mass_balance`,
  `no_check`, `omega`, `p_c`, `t_c`). Pitzer rows retain the source
  subkeyword, 2/3 components, and 1–6 numeric values. RATES programs retain
  script lines verbatim between `-start` and `-end`.
- NASA CEA: `nasa_thermo_header` (global temperature breakpoints/date),
  `nasa_thermo_species` (section, name, reference text, date, raw phase code,
  molecular weight in g/mol, standard enthalpy in J/mol, element/electron
  counts, declared interval count, thermodynamic intervals with temperature
  bounds, exponents, nine template coefficients, extra source field, and
  source line; reactant-only records retain their temperature bounds/extra
  field), and `nasa_transport_species` (name, optional second name, reference,
  declared viscosity/conductivity interval counts, and property intervals with
  four source coefficients and source line).
- IAEA LiveChart: `iaea_ground_state` records (Z, N, mass number, symbol,
  energy/spin, half-life text/operator/uncertainty/unit/seconds/uncertainty,
  stable flag, up to three decay modes with branch percent/uncertainty, Q
  values with uncertainties, ENSDF publication cut-off/authors, extraction
  date, source line). Values are parsed from the `ground_states` CSV without
  normalization; `mass_number` is checked as Z+N.

Conversion rules:

- Numeric values are parsed from source text without unit conversion. All
  records use `accuracy = unknown` because the source files do not state
  per-record accuracy labels; the raw files are retained under `data/imported/`.
- PHREEQC comments are stripped for parsing; non-UTF-8 comment bytes (present
  in `phreeqc.dat`/`pitzer.dat`) are decoded with a Latin-1 fallback and do
  not affect scientific tokens. NASA fixed-width fields follow the formats in
  NASA CEA `database_compile.f90`.
- Source anomalies are preserved rather than "fixed": NASA thermo contains 11
  intervals with low bound >= high bound (e.g. `Br2(cr)` 300.0 to 265.9),
  reactant-only entries, and duplicate transport species names (all entries
  kept in order). IAEA `ground_states` contains only ground states (no isomers
  or excited levels) and some unstable nuclides lack half-life/mode data; these
  are preserved and the decay adapter reports/errors rather than inventing
  missing values. Validation checks finiteness/non-negativity but does not
  reorder or rewrite source bounds.
- `phreeqc.dat`, `wateq4f.dat`, and `pitzer.dat` convert to separate packs
  with exact source counts; `thermo.inp` and `trans.inp` convert similarly;
  the IAEA `ground_states.csv` snapshot converts to a 3,386-record pack.
  Generated packs remain source-faithful records; scalar solver models for
  PHREEQC/NASA (temperature-dependent property representations and unit
  conversions) are a later curation step. The IAEA pack is consumed by the M2
  decay adapter.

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

### Equilibrium model data (schema v6)

The optional `equilibrium` block is validated with the rest of the pack:

- It is rejected on imported packs; curated models belong in generated packs.
- `equilibrium.solvent_species` must name a neutral aqueous species; all
  species in an equilibrium pack must be aqueous; pure solid phases and ideal
  gas components are declared separately in `equilibrium.phases` and
  `equilibrium.gases`.
- `equilibrium.basis_species` must be unique, known aqueous species and
  include the solvent; `basis species + reactions = species`, and every
  reaction in the pack must have exactly one `log_k_models` record.
- Each `equilibrium_log_k` has a finite `constant`, `van_t_hoff` or
  `analytical` (1–6 coefficients) model, uncertainty, a valid temperature
  range containing 298.15 K, a declared source, an accuracy label, and an
  optional positive source line. Analytical evaluation uses PHREEQC's
  documented `A1 + A2*T + A3/T + A4*log10(T) + A5/T^2 + A6*T^2` (T in K).
- The Davies activity record stores the sourced dimensionless `A` parameter
  (its temperature range is the model validity range) and the sourced
  ionic-strength warning threshold in mol/kg. Values use `EquilibriumValue`,
  which mirrors `Quantity` but permits `accuracy = unknown` for curated
  data whose upstream source states no per-record accuracy.
- The M3 curated pack is generated reproducibly from the source-faithful
  PHREEQC pack and verified CHNOSZ import:
  `damalab-cli curate equilibrium-m3 <phreeqc-pack.json> <chnosz-import-record>
  <chnosz-root-dir> <output.json>`. It selects `phreeqc.dat` water
  autoprotolysis, HCl association and Na+ spectator records, plus CHNOSZ
  `organic_aq.csv` acetic acid and acetate records. PHREEQC values/coefficients
  are copied unchanged; the acetic-acid dissociation `log10 K` is explicitly
  derived from the CHNOSZ Gibbs energies (`G(CH3COO-) - G(CH3COOH)` with the
  `G(H+,aq)=0` convention) and documented in the record. Source lines, raw-file
  hashes and licences are retained; a generated assumptions source records the
  specification's `A = 0.509` and warning threshold 0.5 mol/kg. The 298.15 K /
  1 bar scope is explicit.
- `sim-data::chnosz::parse_chnosz_organic_aq` parses the approved GPL-3 CHNOSZ
  OBIGT CSV with quote-aware CSV handling, optional `NA` numeric values, and
  source line numbers; it is used by M3 curation and tested on synthetic CSV
  plus the approved imported file.
- M4 precipitation data: `damalab-cli curate m4-agcl <wateq4f-source-pack.json>
  <output.json>` builds the Ag/AgCl pack from the approved `wateq4f.dat`
  source pack. It selects H2O/H+/OH-, Ag+/Na+/Cl-/NO3-, AgCl(aq), AgCl2-,
  AgCl3-2, AgCl4-3, AgNO3, AgOH, Ag(OH)2- and Cerargyrite (`AgCl = Ag+ +
  Cl-`, log10 K = -9.75). All aqueous species are validated for element/charge
  balance; the phase record is validated as `solid + lhs = rhs` against its
  formula. Source `-gamma` parameters are retained in raw data but not used:
  the curated model applies Davies to every ion and documents that choice.
- M4 gas data: `damalab-cli curate m4-co2-gas <phreeqc-source-pack.json>
  <output.json>` builds the CO2 gas pack from the approved `phreeqc.dat`
  source pack. It selects H2O/H+/OH-, CO2(aq), HCO3-, CO3-2 and `CO2(g)`
  (line 1204, analytical logK), validates the gas dissolution reaction as
  `gas + lhs = rhs` against its formula and charge, and documents that the
  ideal gas uses `f = p/(1 bar)` in a fixed-volume headspace with no
  Peng-Robinson or water-vapour model. Source Peng-Robinson parameters remain
  in the raw/source-faithful data but are not used.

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
dates, id/path/hash formats, required roles, and approval consistency. Three
completed, owner-approved import records exist under `data/imported/`
(`usgs-phreeqc-3.8.6-17100`, `nasa-cea-v3.3.4`,
`iaea-livechart-ground-states-2023-10-18`, and
`chnosz-v2.3.0-obigt-organic-aq`); all pass `verify-import`.

## Hashing and CLI

- `sim-data::digest::sha256_hex` computes lowercase SHA-256 over bytes using
  `sha2`; tests use published SHA-256 known-answer vectors.
- `damalab-cli schema` / `schema import-record` print the JSON Schemas.
- `damalab-cli validate <pack.toml|pack.json>` parses and validates a data
  pack (schema v6).
- `damalab-cli verify-import <record.toml|record.json> --root <dir>` parses
  and validates an import record, then reads each listed file under `--root`,
  checks path containment (including canonicalized symlink escape), and
  compares its SHA-256 with the recorded hash. It is read-only and offline.
- `damalab-cli convert <phreeqc|nasa-thermo|nasa-transport|iaea-ground-states>
  <import-record> <root-dir> <file-name> <output.json>` requires a valid
  owner-approved import record, verifies the imported files and hashes, parses
  one data file, builds a generated schema v6 pack with transformation
  provenance, validates it, and writes pretty JSON.
- `damalab-cli decay <scenario.toml|scenario.json> --database <pack.json>`
  runs a decay scenario against the IAEA ground-state generated pack and
  prints a report (model, assumptions, source/licence metadata, warnings,
  atom inventories, activities, tracked/sink totals). Scenario schema version
  1 contains `initial` entries (`nuclide` as `Symbol-MassNumber`, `atoms`) and
  `times` entries (`value`, `unit` time Unit symbol such as `s`, `min`, `h`,
  `d`, `yr`).
- `damalab-cli curate equilibrium-m3 <phreeqc-source-pack.json>
  <chnosz-import-record> <chnosz-root-dir> <output.json>` verifies the CHNOSZ
  import and reproduces the curated M3 aqueous acid/base pack from the
  approved PHREEQC and CHNOSZ sources, then validates it.
- `damalab-cli equilibrium <scenario.toml|scenario.json> --database
  <curated-pack.json>` runs an aqueous equilibrium scenario and prints
  sources/licences, method/assumptions, accuracy, convergence and conservation
  residuals, pH, ionic strength, water activity, species table, solid-phase
  table (initial/final/change moles and saturation index), and warnings.
  Scenario schema version 1 contains `temperature_k`, `pressure_pa`,
  `water_mass_kg`, optional `additions` of neutral `{ formula, amount_mol }`
  reagents, and optional `initial_solids` of `{ phase, amount_mol }`. M3/M4
  precipitation stage support 298.15 K and 1 bar only; other conditions return
  explicit errors.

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
  - `data/imported/iaea-livechart-ground-states-2023-10-18/`:
    `ground_states.csv`, `IAEA-TERMS-OF-USE.html`,
    `IAEA-LiveChart-API-guide.html`, `import-record.toml`.
  - `data/imported/chnosz-v2.3.0-obigt-organic-aq/`: `organic_aq.csv`,
    `LICENSE` (GPL-3), `DESCRIPTION`, `import-record.toml`.
- Currently generated (validated schema v6 packs):
  - `data/generated/usgs-phreeqc-3.8.6-17100-{phreeqc,wateq4f,pitzer}-dat/pack.json`
  - `data/generated/nasa-cea-v3.3.4-{thermo,trans}-inp/pack.json`
  - `data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`
  - `data/generated/damalab-m3-aqueous-davies-25c/pack.json` (curated M3)
  - `data/generated/damalab-m4-agcl-davies-25c/pack.json` (curated M4
    precipitation stage)
  - `data/generated/damalab-m4-co2-gas-davies-25c/pack.json` (curated M4
    fixed-volume CO2 gas stage)
- The IAEA pack is consumed by M2 decay; the curated aqueous acid/base pack
  is consumed by M3 equilibrium; the M4 Ag/AgCl pack is consumed by the
  precipitation CLI stage and tests. Source-faithful PHREEQC/NASA packs are
  inputs to curation, not direct solver inputs. CHNOSZ raw data is parsed
  directly by M3 curation and retained under `data/imported/`.

## GUI (`sim-view`)

- `install_fonts` installs the bundled DejaVu Sans font.
- `DamaLabShell` has three tabs: **Equilibrium Lab** (`equilibrium_lab.rs`),
  **Decay Lab** (`decay_lab.rs`), and **Data Browser** (`browser.rs`). They use
  embedded generated packs from `packs.rs` (`include_str!` of the committed
  `data/generated/*/pack.json` files), so native, web, and Android builds need
  no runtime filesystem or network access.
- Equilibrium Lab prepares the embedded curated M3 model through
  `sim_data::prepare_equilibrium_pack`, offers pure-water / 0.001 m HCl / 0.1 m
  HCl presets and free reagent/amount/water-mass inputs at 25 °C and 1 bar,
  calls `sim_core::equilibrium::solve_equilibrium`, and displays pH, accuracy,
  convergence, ionic strength, water activity, species/activity table,
  residuals, warnings, and model/source assumptions. It does not contain
  chemistry formulas or constants; acetate is noted as unavailable.
- Decay Lab builds an `IaeaGroundStateDataset` from the embedded IAEA pack
  once, offers searchable nuclide selection (limited to 80 shown matches),
  quick presets computed from the source half-life, atom/time inputs with
  time-unit selection, and runs the shared `sim-core::decay` solver. Results
  show a nuclide/atoms/activity table sorted by atom count, warnings, tracked
  and unmodelled-sink totals, and model/assumption/accuracy details.
- Data Browser selects any embedded pack, loads/validates it through
  `sim_data::load_json`, shows pack/source/licence/attribution/transformation
  metadata and per-kind record counts, and provides a searchable record list.
- The GUI contains no scientific formulas or data constants; the IAEA adapter
  (`sim_data::IaeaGroundStateDataset`) and `sim-core::decay` own the model.

## Decay engine (M2, `sim-core::decay`)

- `NuclideId { protons, neutrons }`, `DecayBranch { daughter: Option<...>,
  fraction, mode }`, `Nuclide`, `DecayNetwork`, `DecayState`, and
  `daughter_from_mode(z, n, mode)` mapping supported modes to daughters.
- `DecayNetwork::solve` exposes only the reachable sub-network from the
  initial nuclides, builds a column-stochastic transition matrix augmented by
  one explicit absorbing sink compartment, and evaluates its matrix
  exponential by uniformization (Poisson series) plus scaling and squaring,
  using quad-double arithmetic (four non-overlapping f64 components) for the
  matrix entries. This retains slow-parent decay even when a reachable
  daughter is many orders of magnitude shorter, handles branching and
  near-equal half-lives, and avoids the cancellation of naive Bateman
  formulas.
- Stiffness bound: if the smallest non-zero rate / largest rate in the
  reachable network is below `1e-48`, `solve` returns
  `DecayError::StiffnessLimit` instead of computing an inaccurate result.
  Scaling steps above 1000 and non-finite scaling intermediates also return
  explicit numerical errors.
- Conservation: all unmodelled branches and missing branch fractions are
  routed into the explicit sink state; every solve (including zero-time and
  stable-only cases) passes through a post-solve check that final tracked
  atoms plus sink atoms equal initial atoms within `1e-10` relative, with
  non-negative finite amounts. Violations return
  `DecayError::Conservation`.
- Branch fractions from the IAEA adapter are `source branch_percent /
  sum(branch_percent)` per nuclide (documented in each report); branches with
  no tracked single daughter (SF, cluster emission, unsupported modes) are
  explicit sink branches and are reported as warnings. Missing half-life or
  branching data on a reachable nuclide is an error, never guessed.
- Analytic stiff-chain tests use closed-form Bateman values generated
  independently at 120-digit Decimal precision by
  `scripts/decay_bateman_reference.py` (for example 4.5-billion-year parent
  with 1e-12 s and 1e-22 s daughters, and a stiff branching sink case).
- `sim-cli`'s decay scenario runner and report formatter print source/licence
  metadata, model assumptions, accuracy (`unknown`, inherited from source
  model records), warnings, initial inventory, per-time atom/activity tables,
  tracked totals, and sink accounting.

## Equilibrium engine (M3, `sim-core::equilibrium`)

- `Log10KModel` evaluates `constant`, constant-enthalpy `van't Hoff`, or the
  PHREEQC six-coefficient `analytical` expression. `AqueousModel` validates
  unique species, one solvent, basis/reaction closure (`basis + reactions =
  species`), element/charge-balanced reactions, and solvable standard-state
  potential equations (basis gauge fixed to zero).
- The `ActivityModel` trait supplies `(ln gamma, d ln gamma/dI)` and a valid
  temperature range/accuracy; `DaviesActivity` implements
  `log10 gamma = -A z^2 (sqrt(I)/(1+sqrt(I)) - 0.3 I)` with data-supplied
  `A`, explicit range checking (no invented temperature dependence), zero for
  neutral species, and a data-supplied ionic-strength warning threshold.
  `solve_equilibrium` uses the ideal mole-fraction water activity model
  explicitly; Pitzer is future work.
- For an input (`T`, 1 bar, water mass, neutral element additions) the solver
  computes solvent and element totals, removes species whose element total is
  zero (so pure water does not need fictitious chloride traces), selects
  independent element/charge constraints by Gaussian rank with an augmented
  consistency check, and verifies the active model is square
  (`constraint rank + independent reactions = active species`).
- The KKT system is solved in scaled log-molality variables plus log solvent
  amount using damped Newton with an analytic Jacobian (including Davies
  derivative through ionic strength) and several generic starting points.
  Convergence requires max relative element balance and charge balance
  <= 1e-10 (with a double-precision absolute floor for redundant rows such as
  charge in pure water) and max mass-action residual <= 1e-9 log10.
  Failures return `NonConvergence`/`SingularMatrix`/model errors, never a
  plausible-looking success.
- Results report pH = `-log10(a_H+)`, ionic strength, water activity, species
  molality/coefficient/activity/moles, relative `G/(RT)` in the declared
  standard-state gauge, per-element/charge residuals, iterations, warnings,
  and weakest-label accuracy. Ionic strength above the Davies threshold warns
  and weakens accuracy to at most `Estimated`; PHREEQC-derived inputs remain
  `Unknown`. M3 scope is aqueous acid/base only: no phases, gases, redox,
  pressure dependence, or heat. (M4 adds pure solids and ideal gases in
  separate curated packs; see below.)
- M4 precipitation extends the same solver with pure solid phases. Aqueous
  mass-action/balance equations are augmented by phase equilibrium rows
  `solid + lhs = rhs` (unit solid activity; `log10(IAP/K) = SI`) and one log
  amount variable per present phase. An active-set loop starts with no solid
  present, adds the most supersaturated available phase when
  `SI > 1e-8`, removes a phase whose equilibrium amount falls below
  `1e-12 mol`, and recomputes; absent phases report `SI <= 0`. Initial solid
  amounts contribute to element totals and are reported as
  initial/final/change. Phase Gibbs potentials and element balances include
  solids; phase-equilibrium residuals are part of convergence and reporting.
  This mechanism handles precipitation and complete/partial dissolution while
  preserving M3 aqueous behavior. M4 gas equilibrium adds active gas
  components when a positive fixed headspace volume is supplied and their
  elements have positive input totals. Gas amounts are additional log-amount
  unknowns, gas mass action is `Σν ln a_i − ln f_g − ln10 log10K = 0` with
  `f_g = p/(1 bar)` and ideal gas `p_g = n_g R T / V`, gas elements enter
  element totals/balances, and gas Gibbs contributions and
  `max_gas_equilibrium_log10_residual` are reported. No Peng-Robinson
  nonideality, water vapour, pressure dependence, redox, or heat is included.

## Testing in M0–M3

- `sim-core`: typed quantities/conversions, accuracy-label weakest
  propagation, analytic decay tests (one half-life 50%, two-step near-equal
  half-lives, multiscale parent/daughter, stiff 1e-12 s and 1e-22 s chains
  against independent 120-digit Decimal Bateman values, stiff branching/sink,
  stiffness-limit error, conservation-check rejection, stable/zero time, mode
  mapping).
- `sim-data`: formula parser, unit conversion/percent handling, SHA-256 known
  answers/format, schema v6 pack validation (provenance, origin separation,
  accuracy/derivation, units/reference temperatures, uncertainty, calendar
  dates, duplicates, property restrictions, reaction balance overflow and
  duplicate terms, source-model records and transformations), import-record
  validation, JSON/TOML round trips, schema generation, synthetic
  PHREEQC/NASA/IAEA/CHNOSZ parser tests, and integration tests against the
  approved imported files and generated packs (counts, representative values,
  source anomalies, hashes).
- `sim-core` additional: analytical logK, Davies warning/accuracy, synthetic
  pure water/strong acid, pressure/temperature rejection.
- `sim-data` additional: curated M3 pack provenance/reproducibility from both
  approved sources, CHNOSZ parser tests and real imported CSV coverage, schema
  v6 equilibrium validation, solver-model preparation.
- `sim-cli` reference comparison: `tests/m3_reference.rs` compares DamaLab pH
  and ionic strength against actual PHREEQC 3.8.6-17100 runs recorded in
  `docs/m3-equilibrium-review.md` (tolerance 0.01 pH / 1% relative ionic
  strength); PHREEQC is a test tool, not a dependency, and the binary is not
  committed.
- `sim-cli` M4 tests: `tests/m4_reference.rs` checks AgCl precipitation
  against a recorded PHREEQC 3.8.6-17100/`wateq4f.dat` run (amount tolerance
  2%; observed difference ~0.0002%), plus initial-solid partial and complete
  dissolution, absent phase in pure water, saturation index, and element/charge
  conservation. `sim-data` tests cover M4 pack provenance/reproducibility and
  phase validation. Reference input/output are in `docs/reference/m4-phreeqc/`.
- M4 gas implementation/tests: fixed-volume ideal-gas equilibrium is added to
  the same KKT solver (`gas + lhs = rhs`, fugacity `p/(1 bar)`, gas balances,
  gas Gibbs term, gas residual reporting). `crates/sim-data/tests/m4_co2_gas.rs`
  checks pack provenance/reproducibility and gas validation;
  `crates/sim-cli/tests/m4_reference.rs` checks the CO2 fixed-volume case
  against PHREEQC (pH within 0.01, gas/dissolved amounts and pressure within
  2%; observed differences 0.0017 pH / 0.66% gas / 0.78% dissolved C / 0.59%
  pressure), initial-gas equilibration, gas-law/activity self-consistency, and
  carbon conservation. `crates/sim-cli/tests/cli.rs` checks `curate
  m4-co2-gas` reproducibility and the gas-phase report.
- `sim-view`: all nine embedded packs load/validate; embedded IAEA Decay Lab
  Co-60 half-life and Equilibrium Lab pure-water/HCl/acetic-acid computation.
- `sim-cli`: schema command output, v6 validation/v1 rejection, offline file
  verification success/tamper/missing/path traversal/symlink escape/missing
  licence role, dataset conversion/curation reproducibility, real IAEA Co-60
  and U-238 decay scenarios, CLI `equilibrium` pure-water (pH 6.9974),
  0.001 m HCl (pH 3.0156) and 0.1 m acetic-acid (pH 2.8816) acceptance checks,
  a sourced 0.001 m NaOH base check (pH 10.9793), unsupported-temperature
  rejection, synthetic weak-acid fixture, and property checks over HCl,
  neutralization and acetic-acid scenarios for element/charge conservation,
  monotonic pH, and Davies warning. No acceptance test is ignored.
- Data-source audit, approval status, and mandatory requirements are in
  `DATA_LICENSES.md`.

## Known gaps / deferred

- Raw USGS PHREEQC 3.8.6-17100, NASA CEA v3.3.4, IAEA LiveChart
  `ground_states`, and CHNOSZ v2.3.0 OBIGT `organic_aq.csv` files are imported
  (owner-approved 2026-12-28) and either converted into source-faithful packs
  or parsed for curation. The IAEA pack is consumed by M2 and the curated
  PHREEQC + CHNOSZ subset by M3. COD remains deferred; other IAEA endpoints
  remain on hold.
- M3 is complete for the specification table checks, with actual PHREEQC
  reference runs recorded and reviewed in `docs/m3-equilibrium-review.md`.
  M4 precipitation stage is implemented and the AgNO3 + NaCl -> AgCl check
  matches PHREEQC within 0.0002% on amount (tolerance 2%); see
  `docs/reference/m4-phreeqc/`. Gas stage (schema v6, CO2 pack, fixed-volume
  ideal-gas solver, PHREEQC comparison) is implemented. Remaining M4 work:
  redox (including disabled/slow couple metadata), heat, their PHREEQC
  comparisons, and expanded GUI support for solid/gas results.
- Shared model limits: only 298.15 K and 1 bar are enabled because the curated
  records and Davies `A` lack source-stated wider validity ranges and no
  temperature-dependent `A` source is approved; PHREEQC- and CHNOSZ-derived
  inputs and all results carry `accuracy = unknown`; Davies A = 0.509 and the
  0.5 mol/kg warning threshold are project-specification assumptions labelled
  `estimated`; water activity is ideal mole-fraction; the PHREEQC cross-check
  uses stock inorganic activity parameters rather than an identical Davies
  model; M4 precipitation/gas packs apply Davies rather than source `-gamma`
  parameters (and gas packs use ideal gas at 1 bar, not PHREEQC
  Peng-Robinson/1 atm); no Pitzer, redox, kinetics, pressure dependence, or
  heat are implemented.
- Deferred to later curation/solver milestones: NASA polynomial/transport
  evaluation and broader PHREEQC species/phase curation, pressure
  applicability and source-native reference-state conversion records;
  temperature-dependent Davies `A` and validity ranges; Pitzer/activity
  parameters; crystallographic records/units; source data anomalies noted
  above need scientific review before use (not silently corrected).
- PHREEQC non-UTF-8 comment bytes and NASA fixed-width parsing quirks are
  handled in the parsers, but the generated model records are an intermediate
  source-faithful layer, not a validated thermodynamic model.
- M2 decay limitations: IAEA `ground_states` contains ground states only (no
  isomers/excited levels or radiation spectra), branch percentages are
  normalized per nuclide by the decay adapter, unsupported/cluster/SF modes
  are explicit sink branches reported as warnings, and decay heat/radiation
  transport are not implemented yet.
- M4 redox and heat are not implemented yet; M4 precipitation and gas are the
  current partial stages. Kinetics (M5), the full 2D bench/experiment UI (M6),
  and data packs/scripting (M7) are not implemented. The current GUI is the
  Equilibrium Lab, Decay Lab, and Data Browser only.
- `sim-core` quantity newtypes still derive `Default`/manual defaults that can
  bypass constructor invariants (e.g. `Temperature::default()` is 0 K);
  revisit when state types are designed.
- Reaction/Formula model has no electron or isotope-aware balance and no
  kinetic-blocking metadata yet; those belong to later milestones.
- `AGENTS.md` and the `.opencode/` agent pack were committed unchanged and
  still contain earlier pre-decision baseline wording; reconcile only with
  owner approval.
