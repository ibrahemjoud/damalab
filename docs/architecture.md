# DamaLab Architecture (M0–M6 + universal catalogs/automatic lab)

## Crate boundaries

```
                 +------------------+
                 |     sim-core     |  typed SI units, accuracy, decay + aqueous/gas equilibrium solvers
                 |  (no I/O, no UI) |
                 +---------+--------+
                           |
                 +---------v--------+
                 |     sim-data     |  schema v13 (legacy v11/v12 accepted), catalogs, auto model builder, molecule pipeline, coverage, validator, units,
                 |  (no fs/network) |  parsers/curation, SHA-256, import records, reaction-network adapter
                 +----+--------+----+
                      |        |
        +-------------+        +--------------+
        v                                       v
  +-----------+                           +----------+
  | sim-addons| (placeholder)             | sim-cli  | validate / catalog / model / molecule / coverage / equilibrium / gas / decay / schema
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
  `thiserror`, `sha2` and `schemars`/`serde_json` with `float_roundtrip` for exact f64 round trips. Hashing is a
  pure byte function; `sim-data` has no filesystem, network, or UI
  dependencies and is checked for `wasm32-unknown-unknown`.
- `sim-view` depends on `egui`, `sim-core`, `sim-data` (and `serde_json` for embedded catalog parsing); it embeds eleven validated generated packs and five generated thermodynamic catalogs at compile time and owns only presentation/interaction state.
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

## Data-pack schema v13 (`sim-data::schema`)

Schema version: `13`. Legacy schema v11 and v12 packs are accepted and
upgraded in memory (new optional fields default to absent); schema v1–v10
packs are rejected with an actionable migration message because mandatory
provenance/source-model/equilibrium fields cannot be invented silently.
**Schema v12** added optional `species[].structure` molecular-structure
references and optional `reactions[].metadata` (reversibility, mechanism,
catalysts, declared conditions, pressure-dependence reference, note), all
skipped from serialization when absent. **Schema v13** adds the optional
`KineticRateLawRecord::GeneralMassAction` variant with sourced
`KineticValue` fields for orders, pre-exponential, activation energy and
modified-Arrhenius temperature exponent (`k(T) = A T^b exp(-Ea/(R T))`);
schema v13 requires positive orders with total order 1 or 2 so the rate
constant unit is unambiguous. Schema v5 added the solver-ready `equilibrium` block
(aqueous + pure solids); schema v6 added pure ideal-gas component records;
schema v7 added redox-couple metadata, optional reaction enthalpies and
optional solvent molar heat capacity; schema v9 added an optional `kinetics`
block for isothermal mass-action networks; schema v10 added
`activity_model.pitzer` (with `PitzerModelRecord` parameters),
`Log10KModelRecord::NasaPolynomial` intervals, top-level optional
`gas_equilibrium` (ideal gas + pure condensed species with NASA-9 Gibbs
intervals), and optional `model_selection` provenance for automatically
assembled model slices. **Schema v11** makes activity-model temperature
dependence explicit: `Davies` and `Pitzer` records reference the approved
`water_properties = iapws` formulation (IAPWS SR6-08(2011) liquid-water
density at 0.1 MPa and IAPWS R8-97 static dielectric constant), carry explicit
declared `temperature_range` and `accuracy` fields, derive `A(T)`/`A_phi(T)`
from IAPWS instead of a fixed numeric `A`/`A_phi`, and use source
`PitzerParameterRecord::values` with 1 coefficient = 298.15 K only or 2-6
coefficients = PHREEQC temperature expression. Existing generated packs were
regenerated at v11.

A pack contains:

- `schema_version`: must be `11`.
- `pack`: id, name, version, licence, optional description, `reference_state`
  (must be 298.15 K and 100 000 Pa), and `origin`. Schema v10 optional fields:
  `gas_equilibrium` and `model_selection` are absent from legacy packs.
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
  reaction (`solid + lhs = rhs`), logK model and provenance; pure ideal-gas
  records (`gases`) with formula, aqueous dissolution `lhs`/`rhs`
  (`gas + lhs = rhs`), logK model and provenance; redox-couple records
  (`redox_couples`) with status enabled/disabled, element list, reaction ids
  for enabled couples and a mandatory visible note for disabled couples;
  optional reaction/dissolution enthalpy `EquilibriumValue`s on logK, phase
  and gas records; and optional solvent molar heat capacity. All top-level
  `species` remain aqueous; phases, gases and redox metadata are declared in
  their own blocks. `species_components` optionally maps an aqueous species id
  to explicit conservation-component counts, overriding formula-derived
  composition for balance bookkeeping; the combined M6 lab uses this to keep
  organic carbon (`CH3COOH`/`CH3COO-`, component `C_org`) separate from
  inorganic C(+4) while the carbon redox couple is disabled. Component names
  are conservation identifiers, not new chemical elements; input builders map
  neutral reagent formulas matching an overridden species to those components.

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

### Equilibrium and kinetics model data (schema v9/v10)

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
- The Davies activity record names the approved `water_properties` formulation
  (`iapws`), its declared `temperature_range`, accuracy label, and sourced
  ionic-strength warning threshold in mol/kg; `A(T)` is derived from IAPWS
  water density/dielectric properties at solve time (the v11 activity
  extension is retained in schema v13). Values use
  `EquilibriumValue`, which mirrors `Quantity` but permits
  `accuracy = unknown` for curated data whose upstream source states no
  per-record accuracy.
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
  specification's `0.5 mol/kg` warning threshold; `A(T)` is derived from the
  approved IAPWS water-property formulation (A = 0.509776 at 298.15 K,
  accuracy calculated). The curated pack's 298.15 K / 1 bar scope is explicit
  through its logK/phase/gas ranges.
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
- M4 gas/heat data: `damalab-cli curate m4-co2-gas <phreeqc-source-pack.json>
  <nasa-thermo-source-pack.json> <output.json>` builds the CO2 gas/heat pack
  from the approved `phreeqc.dat` and NASA CEA `thermo.inp` source packs. It
  selects H2O/H+/OH-, CO2(aq), HCO3-, CO3-2 and `CO2(g)` (line 1204,
  analytical logK), retains PHREEQC `-delta_h` reaction/gas enthalpies, derives
  water autoprotolysis enthalpy at 298.15 K from the analytical logK
  expression via `delta H = R T^2 ln(10) d(log10K)/dT` (documented in the
  record), and evaluates solvent H2O(L) molar heat capacity at 298.15 K from
  the NASA interval line 12483 (273.15–373.15 K) as
  `Cp = R sum c_i T^e_i` = 75.350557 J/(mol K). It validates the gas
  dissolution reaction as `gas + lhs = rhs` against its formula and charge,
  and documents that the ideal gas uses `f = p/(1 bar)` in a fixed-volume
  headspace with no Peng-Robinson or water-vapour model. Because PHREEQC gas
  logK values use the 1 atm standard state (PHREEQC manual), the curated gas
  logK is converted by `log10 K_bar = log10 K_atm - log10(1.01325)`; NASA CEA
  gas data use the 1 bar standard state directly. Source Peng-Robinson
  parameters remain in the raw/source-faithful data but are not used. The
  NASA source (Apache-2.0, thermo.inp hash retained) is included in the
  curated pack with a second transformation record.
- M4 redox data: `damalab-cli curate m4-fe-o2-redox <phreeqc-source-pack.json>
  <output.json>` builds the Fe/O2 redox pack from the approved `phreeqc.dat`
  source pack. It selects 20 aqueous species (H2O/H+/OH-, O2(aq), Cl-, Fe+2,
  Fe+3, Fe(II)/Fe(III) hydrolysis and chloride complexes) plus O2(g) line
  1217 and derives `4Fe+2 + O2(aq) + 4H+ = 4Fe+3 + 2H2O` with
  `log10 K = 4*(-13.02) - (-86.08) = 34.0` from lines 520 and 218. No electron
  species is added; closed-system element and charge balances determine the
  redox distribution. Redox metadata marks `fe_oxygen` enabled (equilibrium
  only; timing Unknown) and disables `nitrogen`, `sulfur` and `carbon` with
  non-empty visible notes and no active reaction links. Disabled policy is
  attributed to generated source `damalab-m4-redox-policy` (project
  specification, not imported data). Approved `wateq4f.dat` was also checked
  for missing Fe-chloride enthalpies and likewise has no `-delta_h` for
  FeCl+ (line 1590), FeCl2+ (line 279) or FeCl3 (line 283); no new source was
  considered and the Fe/O2 pack reports heat unavailable rather than guessing.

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
  pack (schema v13; legacy v11/v12 accepted).
- `damalab-cli network <pack> [--json]` resolves and reports the universal
  reaction network, including aqueous/solid/gas species with phase labels,
  declared reactions, generated phase/gas dissolution reactions, redox couples
  and sparse stoichiometric-matrix entries with row/column ordering.
- `damalab-cli balance --species ID=FORMULA:CHARGE [--species ...]
  --reactants ID,... --products ID,...` exactly balances an explicitly
  declared species list; ambiguous/underdetermined redox systems are refused.
- `damalab-cli crystal`, `jpl`, `ord` and `curate cod` expose the imported
  reference catalogs (COD crystal structures with solid-phase formula matches,
  JPL Evaluation 19 Table 1B HOx kinetics with sourced Arrhenius/uncertainty
  evaluation, ORD literature-reaction lookup). See
  `docs/reference-datasets.md`; these reference catalogs do not silently alter
  equilibrium/kinetics solver parameters.
- `damalab-cli verify-import <record.toml|record.json> --root <dir>` parses
  and validates an import record, then reads each listed file under `--root`,
  checks path containment (including canonicalized symlink escape), and
  compares its SHA-256 with the recorded hash. It is read-only and offline.
- `damalab-cli convert <phreeqc|nasa-thermo|nasa-transport|iaea-ground-states>
  <import-record> <root-dir> <file-name> <output.json>` requires a valid
  owner-approved import record, verifies the imported files and hashes, parses
  one data file, builds a generated schema v13 pack with transformation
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
  residuals, pH, ionic strength, water activity, species table, gas phase
  table (initial/final moles, partial pressure, fugacity, total pressure),
  solid-phase table (initial/final/change moles and saturation index), redox
  couple metadata (with visible `DISABLED` notes), reaction heat section
  (mode, delta H, heat released, modelled heat capacity, estimated final
  temperature, accuracy and assumptions or unavailability reason), and
  warnings. Scenario schema version 1 contains `temperature_k`,
  `pressure_pa`, `water_mass_kg`, optional `additions` of neutral
  `{ formula, amount_mol }` reagents, optional `initial_solids` of
  `{ phase, amount_mol }`, optional `gas_phase` (`volume_m3`, `initial` list of
  `{ gas, amount_mol }`), and optional `heat` (`mode` = `isothermal` default,
  `adiabatic`, or `lossy` with required `room_temperature_k`,
  `heat_loss_coefficient_w_per_k`, `duration_s`). M3/M4 support 298.15 K and
  1 bar only; other conditions return explicit errors.

- `damalab-cli kinetics <scenario.toml|scenario.json> --database
  <kinetics-pack.json>` runs an isothermal constant-volume mass-action
  kinetics scenario and prints sources/licences, method/assumptions, timing
  status, rate laws with parameter provenance, integration statistics,
  element/charge conservation residuals, warnings and observation states
  (species amounts, concentrations and rates). Scenario schema version 1
  contains `temperature_k`, `volume_m3`, optional `initial` entries
  (`species`, `amount_mol`) and `times` entries (`value`, time `Unit`).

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
- Currently generated (validated schema v13 packs; legacy v11/v12 accepted):
  - `data/generated/usgs-phreeqc-3.8.6-17100-{phreeqc,wateq4f,pitzer}-dat/pack.json`
  - `data/generated/nasa-cea-v3.3.4-{thermo,trans}-inp/pack.json`
  - `data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`
  - `data/generated/damalab-m3-aqueous-davies-25c/pack.json` (curated M3)
  - `data/generated/damalab-m4-agcl-davies-25c/pack.json` (curated M4
    precipitation stage)
  - `data/generated/damalab-m4-co2-gas-davies-25c/pack.json` (curated M4
    fixed-volume CO2 gas + enthalpy/heat-capacity stage)
  - `data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json` (curated M4
    Fe/O2 redox stage with disabled slow-couple metadata)
  - `data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json` (combined M6
    full virtual lab model from the four curated packs plus selected Ca/K/F
    species and calcite/fluorite phases from the approved `phreeqc.dat` source
    pack, with `C_org` organic carbon conservation and canonical phreeqc.dat
    line 212 water autoprotolysis; reproducible via `damalab-cli curate
    m6-lab`)
  - `data/generated/catalogs/catalog-{phreeqc,wateq4f,pitzer,nasa-cea,chnosz}.json`
    (schema v1 per-source thermodynamic catalogs built mechanically from the
    raw approved datasets/source-faithful packs; reproducible with
    `damalab-cli catalog build`; embedded in the GUI)
- The IAEA pack is consumed by M2 decay; the curated aqueous acid/base pack
  is consumed by M3 equilibrium; the M4 Ag/AgCl pack is consumed by the
  precipitation, gas and redox CLI stages and tests; the M4 CO2 gas pack also
  supplies heat data. Source-faithful PHREEQC/NASA packs are inputs to
  curation, not direct solver inputs. CHNOSZ raw data is parsed
  directly by M3 curation and retained under `data/imported/`.

## Phase 2 network validation and status interface

- `sim-core::status` defines `SimulationStatus` (`success`,
  `success_with_warnings`, `unsupported_model`, `missing_data`,
  `out_of_validity_range`, `non_convergence`, `numerical_failure`,
  `invalid_chemical_system`) and the `SimulationOutcome` trait implemented by
  equilibrium, kinetics and gas/condensed solutions. Solver error enums map to
  the same statuses, and CLI reports print `status:`.
- `ResolvedReactionNetwork::solver_compatibility()` summarizes declared
  reactions, generated phase/gas dissolution reactions, equilibrium logK and
  kinetic rate-law links, redox couples and reversible-forward-only kinetic
  warnings; `damalab-cli network` prints the summary in text and JSON.
- `prepare_equilibrium_pack` and `prepare_kinetics_pack` call the reaction
  network validator before constructing solver models; this is a validation
  gate only and does not rewrite solver equations. NASA CEA gas/condensed
  packs remain on their element-potential adapter without a fabricated
  reaction network.
- Reversible reaction metadata linked to a forward-only kinetic rate law emits
  an explicit warning; explicit reverse reactions with their own sourced rate
  laws are supported as multi-reaction networks (synthetic fixture tested).
- Details and limitations: `docs/phase2-general-networks.md`.

## Universal reaction foundation (schema v13)

`sim-core::species`, `sim-core::reaction`, `sim-core::stoichiometry` and
`sim-core::network` provide a solver-facing universal representation:

- `Species` carries id/name/formula/composition/charge/phase/class/optional
  structure reference/optional sourced molar mass/provenance reference.
- `Reaction` carries canonical signed terms (products positive, reactants
  negative), reversibility metadata, mechanism/rate-law/equilibrium/pressure
  references, catalyst indices, declared conditions and provenance reference.
  Missing metadata remains `Unspecified`/`None` and is never inferred.
- `StoichiometricMatrix` is a sparse column-major matrix `S ∈ R^(N×M)` with
  `dn/dt = S r`; `check_conservation` validates element/component and charge
  residuals within the documented tolerance.
- `balance_reaction` performs exact rational nullspace balancing for
  integer-composition species and rejects ambiguous, infeasible, unknown,
  duplicate or overflow cases.
- `ReactionNetwork::new` validates species/reactions and conservation before
  use.
- `sim-data::reaction_network_from_pack` adapts schema v11/v12/v13 packs into the
  core network, applies `equilibrium.species_components` overrides, maps
  optional structure/reaction metadata, and links reactions to existing logK
  and kinetic records without modifying solver behavior.
- Solid phases and gases are added as phase-labelled species with generated
  dissolution reactions and explicit origins; redox couples are exported with
  enabled/disabled status, elements, linked reactions and notes.
- CLI `damalab-cli network <pack> [--json]` reports network dimensions,
  phase-labelled equations, reaction origins, redox couples, conservation
  checks, links, sources, warnings and sparse stoichiometric-matrix entries;
  the Universal Lab UI shows the same phase/gas/redox diagnostics for its
  automatically built model. `damalab-cli balance` supports explicit species
  lists and refuses ambiguous redox cases.

## Universal chemistry layer (schema v13; earlier v10/v11 features retained)

### Per-source catalogs (`sim-data::catalog`)

`ThermoCatalog` schema version 1 is a separate generated artifact per source:
`catalog-phreeqc.json`, `catalog-wateq4f.json`, `catalog-pitzer.json`,
`catalog-nasa-cea.json`, `catalog-chnosz.json`. It stores normalized species,
signed reaction terms, phase/gas dissolution records, Pitzer parameters,
element/reference maps, NASA-9 intervals, full source/transformation
provenance and a `CatalogConversionReport` with every exclusion and reason.
Catalogs are built mechanically from the source-faithful packs by
`damalab-cli catalog build phreeqc|nasa|chnosz`; no species list is curated by
hand. PHREEQC pseudo-elements/redox-uncoupled gas markers (`Hdg`, `Oxg`,
`Mtg`, `Ntg`, `Sg`, `E`, `Fulvate`, `Humate`), unsupported hydrate formula
characters and exchange/surface/RATES programs are excluded from solver records
with report entries (the raw source file and raw records remain untouched).
NASA CEA charged species and reactant-only records are preserved/reported;
the neutral gas solver slice currently excludes charged gas species.

### Automatic model builder (`sim-data::model_builder`)

`build_model_from_catalog(catalog, elements, options)` normalizes requested
symbols against the periodic table and returns an explicit error listing
available elements when a selection has no approved records. For aqueous
catalogs it adds implicit H/O water, selects all catalog species whose
composition is a subset of selected elements, chooses basis species from
declared primary masters plus O2, filters reactions to the selected closure,
eliminates electrons using the source O2/H2O reference reaction
(`SourceFaithfulWithFallback`; `FrozenRedox` omits electron reactions,
unreachable secondary species, and the isolated O2/H2O basis/gas so O2 cannot
be created without a redox couple), and generates phases/gases whose
dissolution terms are fully active. Source reactions retain their
`log_k`/analytical models and source lines; combined electron-eliminated
models become analytical logK polynomials. Generated packs carry
`model_selection` provenance and default to Davies or Pitzer based on the
catalog (Pitzer parameters filtered to active species). For NASA CEA catalogs
it builds `gas_equilibrium` species from selected elements using the catalog
NASA-9 intervals. Resulting packs are validated by the normal DataPack
validator before return.

Frozen-redox input preservation is enforced in
`sim-data::build_aqueous_input_for_pack`: reagent formulas are assigned
conservative oxidation states and rejected with an explicit error when a
needed element oxidation state is absent from the frozen model (for example
FeCl3 Fe(+3) in a model containing only Fe(+2) species). Active redox models
emit a visible `oxidation-state change` warning naming the element, initial
and final states, and the closed-system redox-equilibrium reason whenever a
calculation changes an element's oxidation state.

### Solver extensions (`sim-core`)

- `ActivityModel` now supports composition-aware `evaluate`, returning
  `ln gamma_i`, the derivative matrix `d ln gamma_i / d m_j`, ionic strength,
  and optional water activity/derivatives. `sim-core::water` implements IAPWS
  SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static
  dielectric constant, deriving `A(T)` and `A_phi(T) = A(T) ln(10)/3` from SI
  constants. Davies uses `A(T)`; `PitzerActivity` implements the standard
  Pitzer binary `B0/B1/B2/C0`, same-sign `theta`, triple `psi`, neutral
  `lambda/zeta` equations with source interaction records. Multi-coefficient
  Pitzer records use the PHREEQC temperature expression
  `A0 + A1(1/T - 1/Tr) + A2 ln(T/Tr) + A3(T - Tr) + A4(T^2 - Tr^2) + A5(1/T^2 - 1/Tr^2)`
  (`Tr = 298.15 K`); single-value records are strictly 298.15 K-only and a
  wider declared range is rejected. Water activity is derived from the Pitzer
  excess Gibbs function; `Etheta` unsymmetric mixing remains a separate
  follow-up and is stated in the model note.
- `sim-core::gas_equilibrium` implements ideal-gas/pure-condensed equilibrium
  at fixed T and P via element potentials, softmax gas mole fractions,
  condensed active set and damped Newton; it includes optional charge
  constraints in the solver API (currently neutral CEA slices are built by the
  automatic builder). Standard Gibbs energies are evaluated from NASA-9
  intervals within their stated temperature ranges. It reports residuals,
  balance checks, iteration/active-set counts and timing Unknown.
- `Log10KModel::NasaPolynomial` provides piecewise NASA-9 reaction logK
  evaluation for data packs that need it.

### Molecule pipeline (`sim-data::molecule`)

`analyze_molecule`/`analyze_molecule_with_quantum` implement:
1. database lookup across supplied catalogs (exact id/name, formula candidates
   with match kind recorded);
2. pure-Rust SMILES parser + Joback-Reid group estimation using the MIT
   `thermo` JOBACK_GROUPS table (embedded in `joback_data.rs` with attribution);
   outputs ideal-gas formation H/G, Cp polynomial and phase/critical estimates
   labelled `estimated`, with explicit applicability/warnings that aqueous
   solvation/pKa/redox/kinetics are not provided;
3. optional native xTB adapter: probes `xtb` on PATH, and on explicit XYZ input
   (`quantum`/`molecule --xyz`) runs GFN2-xTB single-point and reports raw
   total energy only; unavailable in WASM and never run automatically;
4. explicit `Unknown` with structured reasons when no tier applies.

### Coverage (`sim-data::coverage`)

`generate_coverage_report` emits schema-versioned JSON with per-catalog
reconciliation/exclusions, all-118-element availability rows (aqueous/gas/
condensed species counts, thermo-record presence, Joback atom-domain flags),
selection species counts, optional molecule analysis, tier capability summary
and caveats. CLI `coverage` and the Universal Lab panel expose it; reports are
derived, never hand-written.

## GUI (`sim-view`)

- `install_fonts` installs the bundled DejaVu Sans font.
- `DamaLabShell` hosts the menu/tab navigation: **Universal Lab** (default),
  **Lab / Bench**, **Equilibrium Lab**, **Decay Lab**, **Experiments**,
  **Periodic table & isotopes**, **Data Browser**, **Add-ons**, **Settings**,
  and **3D view (later)**. It embeds generated packs/catalogs from `packs.rs`
  (`include_str!` of committed generated JSON files), so native/web/Android
  builds need no runtime filesystem or network access.
- **Universal Lab** (`universal.rs`) selects a per-source catalog and
  elements, builds an automatic model, and renders **interactive 2D models
  inline** using the shared `vessel.rs` renderers: aqueous models embed the
  full Bench vessel controls/phase summary; NASA CEA models show a 2D
  gas/condensed chamber with species-coloured animated particles, condensed
  deposit layers, live T/P sliders and drag-to-heat. The 2D drawings are
  schematic; values come only from the solvers.
- **Bench** (`bench.rs`) is one persistent full virtual lab backed by the
  combined embedded pack `damalab-m6-lab-aqueous-davies-25c` (M3 aqueous +
  M4 AgCl + M4 CO2 gas/heat + M4 Fe/O2 redox + selected Ca/K/F species and
  calcite/fluorite phases from approved `phreeqc.dat`; quick formulas include
  Ca(OH)2, KOH and HF):
  - free-form reagent dosing by amount (mol) or concentration (mol/L × dose
    volume mL), arbitrary recipe combinations, water mass, gas headspace
    volume, initial CO2/O2 gas amounts, heat mode, stirrer and heater/setpoint
    controls; no experiment model switch is required;
  - shared `vessel.rs` 2D drawing with four vessel styles (beaker,
    Erlenmeyer flask, test tube, round-bottom flask), illustrative
    pH-coloured liquid, computed solid layer/particles, computed headspace
    gas/bubbles, stir bar/vortex animation and heater glow (all
    schematic/illustrative, explicitly labelled); interactive stirrer RPM and
    heater setpoint, solid-phase dosing and extra gas components;
  - pH, thermometer, gas-pressure, solid and heat probe buttons; clicking
    opens the shared **Accuracy inspector** (`inspector.rs`) showing label,
    value, method, assumptions, sources and warnings;
  - filterable species table (molality, gamma, activity, amount, residuals),
    history graph (pH/estimated temperature/solid/gas vs observation step with
    timing Unknown), and explicit heat-unavailable reasons where data are
    incomplete.
  - Heating is strictly bounded by the active model's declared temperature
    range; the Bench heater slider/readout follows that range. Automatically
    assembled Davies models declare 273.15–372.7 K with IAPWS-derived `A(T)`,
    capped below the 0.1 MPa boiling point because pressure/vapor-liquid phase
    equilibrium is not modelled; automatic Pitzer models declare 273.15–372.7 K
    only when every active parameter has a multi-coefficient source record and
    otherwise 298.15 K only; curated legacy packs remain 298.15 K-only due to
    their curated source/logK ranges. Out-of-range requests return explicit
    range errors.
    Stirrer RPM is display/record only (equilibrium assumes complete mixing);
    concentration dosing does not add delivered solvent volume to water mass.
  - Coverage is finite: `build_aqueous_input_for_pack` validates additions
    against the pack's supported components and the approved carbon reagent
    set, returning explicit errors for unsupported elements (e.g. S) or
    carbon compounds (e.g. glucose) rather than inventing data or silently
    mis-mapping oxidation pools. Arbitrary-formula input is not universal
    substance availability.
- **Experiments** (`experiments.rs`) loads optional guided recipes into the
  same full lab (AgCl, acetic-acid/NaOH, CO2 gas+heat, Fe/O2 redox) and
  provides a Co-60 Decay Lab shortcut; **Periodic table & isotopes** (`periodic_table.rs`)
  draws a conventional periodic-table grid using symbols/layout and lists
  ground-state isotopes from the embedded IAEA pack; Settings toggles
  illustrative effects; Add-ons is an M7 placeholder and 3D view is marked
  coming later.
- **Equilibrium Lab** (`equilibrium_lab.rs`) keeps the M3 aqueous acid/base
  presets and species/activity/residual display.
- **Decay Lab** (`decay_lab.rs`) keeps the M2 Bateman solver UI and
  adds a cached parent-nuclide atoms-vs-time graph computed once per run.
- **Data Browser** (`browser.rs`) loads/validates any embedded pack and shows
  pack/provenance metadata, counts and searchable records including phases,
  gases, redox couples, heat capacity and kinetics records.
- Headless egui rendering tests exercise the default Bench and every menu
  view; native/web/Android code paths share the same `DamaLabShell`.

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
- Branch fractions from the IAEA adapter preserve source percentages:
  values summing to 100% are used directly; sums below 100% route the unlisted
  remainder to the explicit sink; sums above 100% emit an explicit warning and
  are normalized to sum 1 for the stochastic solver while source percentages
  remain unchanged in the packed data. `DecayNetwork::new` rejects fractions
  summing above 1 (beyond a 1e-12 rounding tolerance) and `solve` performs no
  hidden renormalization. Branches with no tracked single daughter (SF,
  cluster emission, unsupported modes) are explicit sink branches and are
  reported as warnings. Missing half-life or branching data on a reachable
  nuclide is an error, never guessed.
- Half-life values carrying IAEA source operators `LT`, `AP`, `GT` or `GE`
  are labelled `estimated` in warnings, the Decay Lab UI, periodic-table
  browser and decay report; other IAEA records remain `accuracy = unknown`.
  Every decaying chain carries a generic isomer caveat: the IAEA
  `ground_states` endpoint omits metastable isomers/excited levels, which are
  collapsed to direct ground-state steps without isomer residence time or
  delayed gamma heat. Chains containing Cs-137 -> Ba-137 or Th-234 -> Pa-234
  emit chain-specific warnings naming omitted Ba-137m and Pa-234m
  respectively.
- Decay heat is an explicit Q-value estimate: branch activity multiplied by
  source Q values mapped `B- -> qbm`, `B-N -> qbm_n`, `A -> qa`,
  `EC/B+/EC+B+ -> qec`; it assumes local deposition of all Q energy and
  reports activity with no mapped positive Q as unaccounted. Source Q records
  carry `accuracy = unknown`, so the estimate inherits unknown accuracy; the
  CLI report and Decay Lab show per-nuclide and total watts with assumptions.
- `damalab-cli decay-audit` runs every IAEA ground-state nuclide through the
  network builder and solver at four fixed spans (1 µs, 1 s, 1 year,
  1e10 years), collecting every error and per-span solve counts; results are
  recorded in [`m2-decay-audit.md`](m2-decay-audit.md).
- Analytic stiff-chain tests use closed-form Bateman values generated
  independently at 120-digit Decimal precision by
  `scripts/decay_bateman_reference.py` (for example 4.5-billion-year parent
  with 1e-12 s and 1e-22 s daughters, and a stiff branching sink case).
- `sim-cli`'s decay scenario runner and report formatter print source/licence
  metadata, model assumptions, accuracy labels (estimated qualified
  half-lives; unknown inherited source accuracy), warnings, initial inventory,
  per-time atom/activity/decay-heat tables, tracked totals, sink accounting
  and heat method/coverage notes.

## Equilibrium engine (M3, `sim-core::equilibrium`)

- `Log10KModel` evaluates `constant`, constant-enthalpy `van't Hoff`, or the
  PHREEQC six-coefficient `analytical` expression. `AqueousModel` validates
  unique species, one solvent, basis/reaction closure (`basis + reactions =
  species`), element/charge-balanced reactions, and solvable standard-state
  potential equations (basis gauge fixed to zero).
- The `ActivityModel` trait supplies `(ln gamma, d ln gamma/dI)` and a valid
  temperature range/accuracy; `DaviesActivity` implements
  `log10 gamma = -A(T) z^2 (sqrt(I)/(1+sqrt(I)) - 0.3 I)` with IAPWS-derived
  `A(T)`, explicit range checking, zero for neutral species, and a
  data-supplied ionic-strength warning threshold. `solve_equilibrium` uses the
  ideal mole-fraction water activity model explicitly; Pitzer is available in
  the extended activity layer (schema v13, legacy v11/v12 accepted). See
  [`activity-temperature-review.md`](activity-temperature-review.md).
- For an input (`T`, 1 bar, water mass, neutral element additions) the solver
  computes solvent and element totals, removes species whose element total is
  zero (so pure water does not need fictitious chloride traces), selects
  independent element/charge constraints by Gaussian rank with an augmented
  consistency check, and verifies the active model is square
  (`constraint rank + independent reactions = active species`).
- The KKT system is solved in scaled log-molality variables, log solvent
  amount, and linear solid-phase/gas amounts using damped Newton with an
  analytic Jacobian (including Davies derivative through ionic strength) and
  several generic starting points. Convergence requires max relative element
  balance and charge balance <= 1e-10 (with a double-precision absolute floor
  for redundant rows such as charge in pure water) and max mass-action
  residual <= 1e-9 log10. Singular linear solves name the offending variable
  (species/phase) and equation (element/charge balance, reaction, phase/gas
  equilibrium), identifying degenerate species/phases/constraints instead of
  reporting only a column number. If Newton stalls because redox trace species
  have molalities below `1e-12 mol/kg` and near-zero Jacobian constraint
  columns, the solver retries with those numerically negligible species and
  their dependent reactions excluded under closure, emits a visible warning
  listing them, and keeps the original solution whenever it converges
  normally. Failures return `NonConvergence`/`SingularMatrix`/model errors,
  never a plausible-looking success.
- Results report pH = `-log10(a_H+)`, ionic strength, water activity, species
  molality/coefficient/activity/moles, relative `G/(RT)` in the declared
  standard-state gauge, per-element/charge residuals, iterations, warnings,
  and result-level accuracy under the written policy in
  [`accuracy-policy.md`](accuracy-policy.md). Raw source records keep their
  upstream `accuracy` labels (PHREEQC/CHNOSZ raw records remain `unknown`
  because the files omit per-record labels), while result accuracy is
  `Calculated` when converged inside all declared ranges and at or below the
  activity warning threshold using evaluated imported sources with checked
  reference comparisons, `Estimated` when outside validity (for example
  ionic strength above the Davies threshold) or when an input/model is
  estimated, and `Unknown` only when no evaluated/accuracy-bearing source
  basis exists (for example synthetic fixtures). Heat carries its own
  separate `Estimated` label and does not downgrade the equilibrium result
  label. M3 scope is aqueous acid/base only: no phases, gases, redox,
  pressure dependence, or heat. (M4 adds pure solids and ideal gases in
  separate curated packs; see below.)
- M4 precipitation extends the same solver with pure solid phases. Aqueous
  mass-action/balance equations are augmented by phase equilibrium rows
  `solid + lhs = rhs` (unit solid activity; `log10(IAP/K) = SI`) and one
  linear phase-amount variable (moles) per present phase, allowing an unstable
  phase to pass through zero without a singular log-variable boundary and be
  removed by the active-set loop. An active-set loop starts with no solid
  present, adds the most supersaturated available phase when `SI > 1e-8`,
  removes a phase whose equilibrium amount falls below `1e-12 mol` (including
  negative trial amounts), and recomputes; absent phases report `SI <= 0`.
  This resolves competing basic copper sulfate phases (for example supersaturated
  Antlerite replacing metastable Brochantite) and other phase-competition
  singularities. Initial solid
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
  `max_gas_equilibrium_log10_residual` are reported. Curated PHREEQC gas
  records convert source logK from the 1 atm standard state to 1 bar
  (`log10 K_bar = log10 K_atm - log10(1.01325)`); NASA CEA gas data already
  use 1 bar. No Peng-Robinson nonideality, water vapour, pressure dependence,
  or kinetic rate law is included.
- M4 redox is expressed entirely by balanced reactions and conserved elements/
  charge (for example `4Fe+2 + O2(aq) + 4H+ = 4Fe+3 + 2H2O`); no separate
  electron species or fixed pe reservoir is introduced. Redox metadata marks
  enabled/disabled couples; disabled slow couples are omitted from the solver
  and their visible notes appear in reports/Data Browser. Timing remains
  Unknown (equilibrium-only).
- M4 heat derives each aqueous species standard enthalpy relative to the
  basis-species gauge (basis enthalpy = 0) from optional reaction enthalpies
  (`reaction_enthalpy` on logK records; `delta H_rxn = sum nu_i H_i`), then
  phase/gas enthalpies from dissolution reaction enthalpy
  (`H_phase/gas = sum terms_i H_i - delta H_dissolution`). Neutral reagent
  formulas whose composition has an exact neutral basis component or a
  conservative charged-ion decomposition (for example NaOH -> Na+ + OH-,
  HCl -> H+ + Cl-) are mapped to initial aqueous species for heat, using the
  model's sourced reaction enthalpies (M3 now stores the PHREEQC-derived
  water autoprotolysis and HCl analytical enthalpies). The solver computes
  system `delta H = H_final - H_initial` only when all initial reagent/solid/
  gas species and all active final species/phases/gases have complete sourced
  enthalpy data; otherwise heat is unavailable with an explicit reason (for
  example molecular CO2 additions that do not uniquely dissociate into the
  available ions, or acetic acid whose species enthalpy is not sourced). Every
  heat result reports an enthalpy source note and is labelled `estimated`.
  For 0.001 mol NaOH + 0.001 mol HCl in 1 kg water the isothermal delta H is
  -56.353 J (approximately -56 kJ/mol neutralization; weak-acid/base
  association and equilibrium speciation account for the small difference
  from the pure water-autoprotolysis enthalpy -56.3589 kJ/mol), with USGS
  PHREEQC source attribution and `estimated` accuracy. Heat-capacity estimates use
  `solvent_moles * solvent_molar_heat_capacity`; adiabatic estimate is
  `T_ad = T - delta H / C`; lossy mode applies
  `T(t) = T_room + (T_ad - T_room) exp(-k t / C)` with user-supplied room
  temperature, coefficient and duration. Per the owner-approved M4 scope,
  every heat figure (delta H, heat released, modelled heat capacity,
  estimated final temperature and heat accuracy) is labelled `estimated`;
  adiabatic/lossy estimates ignore re-equilibration at the shifted
  temperature, state that solute partial molar heat capacities are not
  modelled, and are reported separately from the constant-temperature
  result. No heat is guessed when data are missing.

## M5 kinetics solver

- `sim-core::kinetics` integrates `dn_i/dt = V sum_r nu_ir r_r` with
  `r_r = k_r(T) product_j (n_j/V)^order_rj` and Arrhenius
  `k_r(T) = A_r exp(-Ea_r/(R T))`. Orders are explicit data (integer 1 or 2,
  total order 1 or 2); concentration uses SI mol/m3; `A` is `1/s` for first
  order and `m3/(mol*s)` for second order. The current M5 scope is isothermal,
  constant-volume, no activity-coefficient correction and no equilibrium or
  heat coupling.
- Integration uses adaptive step-doubling **TR-BDF2** (L-stable second-order)
  with Richardson extrapolation, Newton stage solves and an analytic
  Jacobian; default local tolerances are rtol `1e-8`, atol `1e-12 mol` with
  configurable step/Newton limits. Non-convergence and step-size underflow
  return explicit errors. Post-solve element balance (`<=1e-8` relative) and
  charge balance (`<=1e-9 mol e` absolute) are checked; violations return a
  `Conservation` error. Every solution reports integration statistics,
  conservation residuals and propagated accuracy.
- Kinetics data are provided by the schema v9/v10 `kinetics` block via
  `sim_data::prepare_kinetics_pack`; no production kinetic dataset is
  imported yet. Approved PHREEQC `RATES` programs are executable Basic scripts
  and were not reinterpreted as structured rate laws. M5 verification uses
  clearly marked synthetic fixtures only (analytic first/second order,
  Arrhenius scaling, stiff first-order chain, charged-species conservation).

## Testing in M0–M3

- `sim-core`: typed quantities/conversions, accuracy-label weakest
  propagation, analytic decay tests (one half-life 50%, two-step near-equal
  half-lives, multiscale parent/daughter, stiff 1e-12 s and 1e-22 s chains
  against independent 120-digit Decimal Bateman values, stiff branching/sink,
  stiffness-limit error, conservation-check rejection, stable/zero time, mode
  mapping).
- `sim-data`: formula parser, unit conversion/percent handling, SHA-256 known
  answers/format, schema v13 pack validation (provenance, origin separation,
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
  v8 equilibrium/kinetics validation, redox/heat validation, solver-model preparation.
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
- M5 kinetics tests: `sim-core::kinetics` unit tests cover analytic
  first-order decay, second-order equal/unequal initial conditions, Arrhenius
  temperature scaling, stiff `A -> B -> C` (`k1=1e6`, `k2=1 s^-1`) against
  the Bateman solution, charged-species conservation, invalid inputs and
  conservation failure detection. `sim-cli/tests/m5_reference.rs` repeats
  first-order, second-order, Arrhenius and stiff analytic checks through the
  scenario layer; `sim-data/tests/kinetics.rs` covers schema v13 validation
  and preparation (units, orders, sources, references, imports); `cli.rs`
  checks the `kinetics` command report and missing-model error.
- `sim-view`: all eleven embedded packs load/validate; embedded IAEA Decay Lab
  Co-60 half-life and Equilibrium Lab pure-water/HCl/acetic-acid computation;
  M6 full-lab recipe and mixed-chemistry snapshots (AgCl, titration, CO2
  gas/heat, Fe/O2, Ca(OH)2/KOH/HF, calcite/fluorite, combined
  organic/inorganic carbon + precipitation + gas), organic `C_org`
  conservation, unsupported-formula rejection, concentration dose, heater
  range error,
  periodic-table/isotope extraction, combined-pack reproducibility, and
  headless egui rendering of Bench plus all menu views.
- `sim-cli`: schema command output, v7 validation/v1 rejection, offline file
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
  `docs/reference/m4-phreeqc/`. Gas, Fe/O2 redox (with visible disabled
  N/S/C couples), and CO2 heat/heat-loss stages (schema v7, packs now regenerated at v8) are implemented
  with PHREEQC comparisons under `docs/reference/m4-phreeqc/`. M4 is ready
  for owner/chemist review; dedicated interactive M4 bench controls remain for
  M6, while the Data Browser embeds/displays all M4 metadata.
- Shared model limits: curated M3/M4/M6 packs remain 298.15 K-only because
  their curated logK/phase/gas source records declare 298.15 K ranges; 1 bar
  is the only pressure. Automatic Davies models declare 273.15–372.7 K
  (capped below the 0.1 MPa boiling point) with IAPWS-derived A(T) (accuracy
  calculated) and source analytical/van't Hoff logK where available
  (missing-enthalpy reactions held constant and labelled estimated). Automatic Pitzer models use IAPWS A_phi(T) and multi-coefficient
  source parameter records over the declared range only when every active
  parameter has at least two coefficients; any single-value parameter forces
  298.15 K-only and an explicit range error elsewhere. `Etheta`
  unsymmetric-mixing remains unimplemented and is a separate follow-up.
  PHREEQC- and CHNOSZ-derived raw records carry `accuracy = unknown`
  (source files omit per-record labels); result-level labels follow
  [`accuracy-policy.md`](accuracy-policy.md) (`calculated` inside declared
  ranges and ionic-strength validity, `estimated` outside, `unknown` only for
  unverified/synthetic source bases); the 0.5 mol/kg Davies warning threshold is a project-specification
  assumption labelled `estimated`; water activity is ideal mole-fraction; the
  PHREEQC cross-check uses stock inorganic activity parameters rather than an
  identical Davies model; M4 precipitation/gas packs apply Davies rather than
  source `-gamma` parameters (gas packs use ideal gas at 1 bar with PHREEQC
  gas logK converted from atm to bar, not PHREEQC Peng-Robinson fugacity);
  redox is equilibrium-only (no kinetic rates,
  timing Unknown) and disabled N/S/C couples are not modelled; heat figures
  are labelled `estimated` and use solvent water heat capacity only (NASA CEA
  H2O(L) at 298.15 K; no solute partial molar heat capacities), constant
  reaction enthalpy, and adiabatic/lossy estimates do not re-equilibrate at
  shifted temperature; Fe/O2 pack heat is unavailable because phreeqc.dat and
  the checked approved wateq4f.dat both lack `-delta_h` for FeCl+, FeCl2+ and
  FeCl3; no kinetics production rates or pressure dependence are implemented.
- Deferred to later curation/solver milestones: NASA polynomial/transport
  evaluation and broader PHREEQC species/phase curation, pressure
  applicability and source-native reference-state conversion records;
  Pitzer `Etheta` unsymmetric mixing and source-audited Pitzer parameter
  temperature ranges beyond the approved PHREEQC expression;
  crystallographic records/units; source data anomalies noted above need
  scientific review before use (not silently corrected). See
  [`activity-temperature-review.md`](activity-temperature-review.md) for the
  schema v13 IAPWS/Pitzer temperature implementation and verification.
- PHREEQC non-UTF-8 comment bytes and NASA fixed-width parsing quirks are
  handled in the parsers, but the generated model records are an intermediate
  source-faithful layer, not a validated thermodynamic model.
- M2 decay limitations: IAEA `ground_states` contains ground states only (no
  isomers/excited levels or radiation spectra), so chains pass through omitted
  isomer states as collapsed ground-state transitions; branch percentages
  above 100% are normalized with explicit warnings and below 100% leave an
  explicit sink remainder; unsupported/cluster/SF modes are explicit sink
  branches reported as warnings. Decay heat is a Q-based estimate assuming
  local full Q deposition with unmapped modes/activity reported as
  unaccounted; radiation spectra/transport, neutrino/gamma escape and
  isomer-resolved heat are not implemented. See `docs/m2-decay-audit.md` for
  the complete per-nuclide error audit.
- M4 precipitation, gas, redox and heat stages are implemented for
  298.15 K / 1 bar with the limits above; interactive M4 bench controls are
  part of the M6 UI. M5 schemas/solver/CLI are implemented with synthetic
  analytic verification only; production sourced kinetic rate data remain
  gated and no PHREEQC RATES script was reinterpreted. M6 2D bench, guided
  experiments, periodic table/isotopes, panels and accuracy inspector are
  implemented in the shared shell; add-ons/data packs/scripting (M7),
  benchmarks/release (M8), a Kinetics Lab and 3D view remain future work.
- `sim-core` quantity newtypes still derive `Default`/manual defaults that can
  bypass constructor invariants (e.g. `Temperature::default()` is 0 K);
  revisit when state types are designed.
- Reaction/Formula model has no electron or isotope-aware balance and no
  kinetic-blocking metadata yet; those belong to later milestones.
- `AGENTS.md` and the `.opencode/` agent pack were committed unchanged and
  still contain earlier pre-decision baseline wording; reconcile only with
  owner approval.
