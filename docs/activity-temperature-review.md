# Temperature-dependent activity models (Davies and Pitzer, schema v11)

Owner decisions implemented in this change:

1. Water-property formulation: **IAPWS**.
2. Multi-coefficient Pitzer records: approved for use with the PHREEQC
   temperature expression.
3. Single-value Pitzer records: valid at **298.15 K only**.
4. Davies temperature dependence: **source-derived `A(T)`** from IAPWS water
   properties.
5. `Etheta` unsymmetric mixing: **not implemented**; separate follow-up.
6. Schema/UI migration: one schema bump, **v10 -> v11**.
7. Automatic heating: strictly within the declared model temperature ranges.

## Schema v11 changes

- `SUPPORTED_SCHEMA_VERSION = 11`.
- New `WaterPropertyModelRecord` enum with `iapws`:
  IAPWS SR6-08(2011) liquid-water density at 0.1 MPa plus IAPWS R8-97 static
  dielectric constant.
- `ActivityModelRecord::Davies` now stores:
  - `water_properties: WaterPropertyModelRecord`,
  - `temperature_range: TemperatureRange`,
  - `accuracy: AccuracyLabel`,
  - `ionic_strength_warning_threshold: EquilibriumValue`,
  - optional `note`.
  The fixed numeric `debye_huckel_a` field was removed; `A(T)` is computed
  from the declared water-property formulation and must be used inside the
  declared range.
- `PitzerModelRecord` now stores:
  - `water_properties: WaterPropertyModelRecord` for `A_phi(T)`,
  - `temperature_range: TemperatureRange`,
  - `accuracy: AccuracyLabel`,
  - `b: EquilibriumValue`, optional warning threshold, parameter records and
    optional note.
  The fixed `a_phi` field was removed; `A_phi(T)` is derived from the same
  IAPWS `A(T)` by `A_phi = A * ln(10) / 3`.
- `PitzerParameterRecord::values` keeps the source coefficients `A0..A5`:
  - one coefficient -> valid at 298.15 K only;
  - two to six coefficients -> PHREEQC temperature expression (below).
- Validation requires:
  - activity temperature ranges to be explicit `Valid` ranges inside the
    IAPWS liquid-water bounds 253.15-383.15 K and containing 298.15 K;
  - any Pitzer model with a single-value parameter to declare exactly
    `[298.15, 298.15] K`.
- All 11 generated packs and the data-pack schema JSON were regenerated at
  schema v11. Curated legacy packs keep their declared 298.15 K ranges
  because their curated logK/source records are 298.15 K-only; their Davies
  `A(T)` is still evaluated from IAPWS at the declared temperature.

## IAPWS water properties and Debye-Huckel A(T)

References:

- IAPWS SR6-08(2011), *Revised Supplementary Release on Properties of Liquid
  Water at 0.1 MPa* (valid 253.15-383.15 K). Density equation evaluated at
  0.1 MPa.
- IAPWS R8-97, *Release on the Static Dielectric Constant of Ordinary Water
  Substance for Temperatures from 238 K to 873 K and Pressures up to
  1000 MPa*.

The static dielectric constant is evaluated from the R8-97 expression using
the SR6-08 density at 0.1 MPa. The Debye-Huckel `A` (log10, molality scale)
is derived from the density `rho` and relative permittivity `epsilon_r`:

`L = e^2 / (4 pi epsilon_0 epsilon_r k_B T)`  
`A = L^(3/2) * sqrt(2 pi N_A rho) / ln(10)`  
`A_phi = A * ln(10) / 3`

using SI defining constants `e = 1.602176634e-19 C`,
`k_B = 1.380649e-23 J/K`, `N_A = 6.02214076e23 /mol`, and
`epsilon_0 = 8.8541878128e-12 F/m`. Code: `sim-core::water`.

Reference values from the implemented correlations:

| T (K) | rho (kg/m^3) | epsilon_r | A (mol/kg)^-1/2 | A_phi |
| ---: | ---: | ---: | ---: | ---: |
| 273.15 | 999.842383 | 87.903397 | 0.490426061 | 0.376415912 |
| 298.15 | 997.047013 | 78.408431 | 0.509776156 | 0.391267659 |
| 323.15 | 988.034501 | 69.916010 | 0.534112724 | 0.409946666 |
| 373.15 | 958.348384 | 55.526628 | 0.598966663 | 0.459723903 |

## Pitzer temperature expression

For multi-coefficient source records:

`P(T) = A0 + A1 (1/T - 1/Tr) + A2 ln(T/Tr) + A3 (T - Tr) + A4 (T^2 - Tr^2) + A5 (1/T^2 - 1/Tr^2)`

with `Tr = 298.15 K` and missing coefficients taken as zero, matching the
PHREEQC PITZER documentation. At `T = 298.15 K` the value is `A0`.

Implementation rules:

- `PitzerActivity::new` rejects a temperature range wider than
  `[298.15, 298.15] K` if any interaction has only one coefficient.
- If every active interaction has two or more coefficients, the model range
  may be declared up to the IAPWS bounds; the automatic model builder declares
  273.15-372.7 K for such a model (capped below the 0.1 MPa boiling point
  because pressure and vapor-liquid phase equilibrium are not modelled).
- `Etheta` remains unimplemented and is reported in the model note/UI.
- The automatic Pitzer model accuracy is the weakest of the IAPWS-derived
  `A_phi` (`calculated`), universal `b` assumption (`estimated`) and source
  parameter records (currently `unknown`), hence `unknown` for current
  `pitzer.dat` records.

## Automatic heating ranges / UI

- Automatic Davies models declare **273.15-372.7 K** and use IAPWS-derived
  `A(T)`. LogK models use source analytical/van't Hoff expressions where
  available; reactions lacking source enthalpy are held constant in T and
  explicitly labelled estimated.
- Automatic Pitzer models declare **273.15-372.7 K** only when every active
  Pitzer interaction has a multi-coefficient record; otherwise they declare
  **298.15 K only**. No single-value parameter is silently held constant
  outside 298.15 K.
- Automatic aqueous temperature ranges are capped at **372.7 K**, below the
  ~0.1 MPa boiling point of water (~372.7 K), because DamaLab fixes pressure at
  0.1 MPa and does not model pressure dependence or vapor-liquid phase
  equilibrium. The IAPWS SR6-08 correlation itself remains valid over
  253.15-383.15 K (including metastable liquid); explicit schema-declared
  model ranges remain bounded by that IAPWS range, while the automatic builder
  stays below boiling.
- Curated M3/M4/M6 packs remain 298.15 K-only because their curated logK and
  source records declare 298.15 K ranges.
- `BenchState` heater slider is bounded to the active model's declared range
  and the UI reports the range; requests outside the range return an explicit
  range error. Solver temperature validation still intersects activity,
  reaction, phase and gas ranges.

## Verification

- `sim-core::water` tests cover SR6-08 density, R8-97 dielectric constant and
  derived `A`/`A_phi` reference values and range errors.
- `sim-core::pitzer` tests cover single-value 298.15 K-only enforcement,
  multi-coefficient PHREEQC temperature evaluation and IAPWS `A_phi(T)`.
- `sim-data` tests cover schema v11 validation, IAPWS Davies automatic model
  heating/range rejection and single-value Pitzer range rejection.
- Workspace results: `cargo fmt --all -- --check` passed; clippy with `-D warnings` passed; `cargo test --workspace` passed **208 tests, 0 failed, 0 ignored** (29 suites); `sim-core`, `sim-data`, `sim-view` wasm32 checks and native `damalab` build passed; all 11 generated packs validate and all 5 schema dumps match.
