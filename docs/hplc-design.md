# DamaLab HPLC Design — Milestone H0

Status: **design only — no HPLC implementation code yet**.

Date: 2026-12-31

This document is the H0 design gate for a realistic virtual HPLC module. H1
must not start until the owner reviews and approves this design.

Related documents:
[`docs/analytical-design.md`](analytical-design.md),
[`docs/analytical-data-audit.md`](analytical-data-audit.md),
[`docs/hplc-source-audit.md`](hplc-source-audit.md) (parameter records and
source proposals), and [`DATA_LICENSES.md`](../DATA_LICENSES.md).

## 1. Invariants and pipeline

1. **Computed, never stored.** No compound retention time, peak table,
   chromatogram, calibration result, or identification is stored as an
   outcome. The pipeline is:

   ```
   true sample state (existing equilibrium/kinetics engine)
     -> column/retention model (LSS + mobile-phase program)
     -> peak/band-broadening model (plate/van Deemter/EMG)
     -> detector model (UV Beer-Lambert + signal conditioning)
     -> seeded imperfections (faults, drift, noise, injection/column errors)
     -> raw detector samples
     -> user processing (peak integration, baseline, calibration, validation)
     -> inferred result
   ```

2. **No invented compound data.** Every analyte/column/method parameter is
   either (a) an owner-approved cited record, (b) a user-defined record, or
   (c) a clearly labelled synthetic fixture (`not scientific data`). Missing
   parameters are `Unknown`.
3. **Accuracy labels.** Simulated HPLC values are `Calculated` or `Estimated`;
   never `Measured`. `Scripted` remains reserved for add-ons. Weakest-link
   propagation follows [`docs/accuracy-policy.md`](accuracy-policy.md).
4. **Simulation disclaimer.** Every chromatogram/report/UI view states:
   **"simulated model of a typical method; not a prediction of a specific
   real column"**.
5. **No silent extrapolation.** Organic fraction, pH, temperature, flow,
   column dimensions, pressure, detector linear range and parameter validity
   ranges are checked. Outside a declared range the result is `Estimated`
   with a warning, or an explicit error/`Unknown` when the model cannot be
   applied.
6. **Reuse.** The existing equilibrium solver, accuracy labels, provenance
   records, seeded RNG and worker infrastructure are reused. No second
   thermodynamic/equilibrium or RNG implementation is introduced.

## 2. Module boundaries

### 2.1 `sim-core::analytical::hplc`

Pure deterministic models, no I/O/UI/network dependencies.

Suggested submodules (names are design guidance):

- `hplc::column`: column geometry, hold-up volume/time, porosity, flow,
  interstitial velocity, pressure drop.
- `hplc::retention`: isocratic LSS, gradient integral solver, dwell volume,
  selectivity, resolution, ionisable-analyte retention via supplied fractions.
- `hplc::peak`: Gaussian and exponentially modified Gaussian (EMG), plate
  number/width, van Deemter, extra-column variance, overload model hooks.
- `hplc::detector`: Beer–Lambert UV response, stray light, saturation,
  detector time constant and discrete sampling.
- `hplc::imperfections`: seeded drift/noise, pump pulsation, carryover,
  ghost peaks, injection error, temperature/aging effects, air bubble and
  partial blockage.
- `hplc::processing`: peak detection/integration, baseline/drop-line
  processing, calibration/inference (reusing `analytical::calibration` and
  `analytical::rng`).
- `hplc::scenario`: pure simulation driver producing a sampled chromatogram,
  diagnostics and provenance.

The existing `sim-core::analytical::{calibration, rng, optical}` modules are
reused rather than duplicated. The equilibrium solver is called only through
an input/fraction adapter supplied by `sim-data`/`sim-cli`, keeping `sim-core`
independent of data-pack parsing.

### 2.2 `sim-data`

New HPLC method/parameter pack schema (version 1), separate from equilibrium
`DataPack` v13 and from the small indicator pack:

- `sources[]`: source id, title, version, licence, accessed date, reference,
  attribution/URL.
- `columns[]`: id, length, internal diameter, particle diameter, total and
  external porosity, optional pressure limit, temperature range, notes.
- `mobile_phases[]`: id, components, organic fraction definition, viscosity
  records, pH records, temperature range, note about mixed-solvent pH.
- `analytes[]`: id, neutral/ionisable state, `log10 k_w`, `S`, `k_ion` (or
  limiting ion retention record), pKa record reference/conditions, UV
  spectrum/ε records, provenance/status/validity.
- `methods[]`: column, mobile phase/program, flow, temperature, injection
  volume, detector settings, gradient segments/dwell volume, declared
  validity ranges.
- `parameter_records[]`: individual cited/user-defined values with units,
  conditions, uncertainty, validity range, source, status (`sourced`,
  `user_defined`, `estimated`, `unknown`) and accuracy.
- `instrument_models[]` (optional): user-selected detector/pump/autosampler
  parameter sets; defaults are never invented.

Validation rules follow the existing `sim-data` provenance conventions:
known units/dimensions, finite non-negative physical values, source
references for `sourced`, no `Measured` simulation labels, explicit
user-defined marker, declared validity ranges, and no unknown fields.

### 2.3 `sim-cli`

- `damalab-cli hplc isocratic <scenario.toml>` and future
  `hplc gradient <scenario.toml>` commands.
- Scenario TOML/JSON describes column, mobile phase/program, sample/analyte
  parameter references, injection, detector, seed, and processing options.
- Default output is JSON containing time-series points, peaks, retention
  times, N, tailing, Rs, pressure, accuracy labels, warnings, assumptions,
  source/provenance IDs and validity flags. Human-readable report is optional
  (`--text`).
- Hidden true concentration/identity is kept in a simulation-only structure;
  inference functions receive observations/standards only.

### 2.4 `sim-view` / Virtual Lab bench

- A new HPLC bench mode uses the same worker and protocol pattern as the
  existing bench.
- Controls are gesture-only: drag/tilt bottles to select/load mobile phases,
  drag a column cartridge into the holder, tap/hold inject, tap/run and
  tap/stop; no numeric input fields or sliders. Injection volume and
  composition come from prepared/pipetted tools and user-defined method
  records loaded by the scenario/challenge.
- A live chromatogram draws as worker chunks arrive. Every displayed number
  carries an accuracy badge; the science view exposes parameters, sources,
  assumptions, validity checks and warnings.
- Challenges: e.g. separate three compounds with `Rs >= 1.5` within 10 min;
  diagnose tailing (extra-column volume vs overload vs bad column); pressure
  fault troubleshooting.
- Cosmetic-only items are listed in §10. No cosmetic effect is used as
  scientific evidence.

### 2.5 Worker and state flow

HPLC simulation is a heavy job (many time steps and retention iterations). It
runs in the existing native solver thread / WASM Web Worker:

- `HplcJob` carries scenario snapshot, pack references, job id, seed and
  desired output chunks. `HplcProgress`/`HplcReply` carry time-series chunks
  with sequence numbers.
- The UI submits intent and polls FIFO replies; stale sequence numbers are
  discarded as in the existing bench.
- The worker may stream chunks (for example 1000 samples per chunk) but the
  complete deterministic result is identical whether computed in one or many
  chunks. Cancellation is cooperative between chunks.
- No UI-thread equilibrium solves or chromatogram integration loops.

## 3. Seeded randomness on native and WASM

Reuse `sim_core::analytical::rng::{SeededRng, derive_stream_seed}` (documented
SplitMix64). Every stochastic effect receives a derived stream:

```
stream_seed = derive_stream_seed(base_seed, "hplc", job_id, sample_step,
                                 channel_id)
```

Channels are distinct (`detector.noise`, `pump.pulsation`, `injector.volume`,
`carryover`, `ghost_peaks`, `baseline.drift`, etc.). Seeds and stream labels
are recorded in the JSON report. Integer PRNG output is deterministic across
native/WASM; Gaussian/transcendental operations may differ by small floating
point tolerances between math libraries, so cross-target reproducibility is
tested within stated tolerances, not claimed bit-identical. No wall-clock
time or hash-map iteration order enters the computation.

## 4. Models, equations, assumptions, units and validity

### 4.1 Hold-up time and retention (isocratic)

Equations:

- Hold-up volume: `V0 = π (d_c / 2)^2 L ε_t` (or `V0 = A_c L ε_e` when
  external porosity/flow-through area is the declared basis).
- Hold-up time: `t0 = V0 / F`.
- Retention time: `tR = t0 (1 + k)`.
- Selectivity: `α = k2 / k1` (k2 is the later-eluting peak; α ≥ 1 by
  elution-order convention).
- Resolution (Purnell-like plate/selectivity form):
  `Rs = (√N / 4) * ((α - 1) / α) * (k2 / (1 + k2))`.
- Resolution (half-height widths):
  `Rs = 1.18 * (tR2 - tR1) / (w_h1 + w_h2)`.

Units: `V0` L (or m³ internally), `F` L/min (or m³/s internally),
`t0`,`tR`,`w_h` min or s consistently; `k`, `α`, `N`, `Rs` dimensionless.

Assumptions/validity:

- `V0` is the mobile-phase volume accessible to a non-retained marker;
  porosity/geometry must be supplied for the actual column or user model.
- Isocratic model assumes constant mobile-phase composition, temperature and
  flow during the run and linear partitioning (`k` independent of mass).
- `Rs` plate/selectivity form assumes Gaussian peaks with equal plate counts
  (and approximately equal `k`/widths); the half-height definition is the
  operational definition for generated/observed peaks. Report which definition
  was used.
- `F` positive; `L`, `d_c`, `ε` within declared valid range. Missing column
  parameters → `Unknown`; invalid values → error.
- A value outside a column's declared temperature/flow/backpressure range is
  `Estimated` with warning or refused if physically invalid.

Status: **needs cited parameters** for `log k`, `k_w`, `S`, column geometry,
porosity; **needs user-defined parameters** for column/instrument.

### 4.2 Linear solvent strength (LSS) retention

Equation:

```
log10 k = log10 k_w - S * φ
```

where `φ` is the volume fraction of the stronger organic modifier (0..1),
`k_w` is the extrapolated retention factor at φ=0, and `S` is the analyte/
modifier-specific solvent-strength slope.

Units: `k`, `k_w`, `S` dimensionless (φ fraction, not percent); if a source
reports S in percent units, convert explicitly and record the original.

Assumptions/validity:

- Reversed-phase LSS linear log k vs φ over the declared φ interval;
  `S` and `log10 k_w` are analyte/column/mobile-phase/temperature-specific.
- Valid only inside the source's declared φ range (typically not extrapolated
  to φ=0 or φ>~0.8 without marking `Estimated`); if φ outside range, warn and
  label `Estimated`/refuse.
- Ionisable analytes use §4.8; mixed-solvent pH is not aqueous pH.
- `S` cannot be assumed constant across all analytes/columns; no universal
  default.

Status: **needs cited parameters** (`log10 k_w`, `S` per analyte/method) or
synthetic fixture; **needs user-defined parameters** otherwise.

### 4.3 Gradient elution with dwell volume

Let `t` be time from injection, `t0` the column hold-up time, `t_D = V_D / F`
the dwell (delay) time, and `φ(τ)` the programmed mobile-phase organic
fraction at program time `τ` (`τ>=0`). The composition reaching the column
inlet is delayed: `φ_col(t) = φ(0)` for `t < t_D`,
`φ_col(t) = φ(t - t_D)` for `t >= t_D`.

The fundamental gradient migration condition for a retained band (constant
flow, linear partition, zero initial band width) is:

```
∫_0^{tR - t0} dt / [t0 * k(φ_col(t))] = 1
```

(The upper limit is `tR - t0`, the band's adjusted migration time; for
constant `k` this reduces to `tR = t0(1+k)`. An earlier H0 draft incorrectly
wrote `tR` as the upper limit; H2 corrects it against standard gradient
theory.)

With `u = tR - t0 > t_D`, splitting at the dwell time gives:

```
tD / [t0 * k0] + ∫_0^(u - tD) dτ / [t0 * k(φ(τ))] = 1
```

where `φ0 = φ(0)` and `k0 = k(φ0)`. If `u <= t_D`, the elution is isocratic
at `φ0`: `tR = t0 (1 + k0)` (subject to the LSS range).

For a single linear gradient `φ(τ) = φ0 + B τ` over gradient time `t_G`
(`B = (φ1 - φ0) / t_G`, `φ1 > φ0`), with LSS
`k(φ) = k0 * 10^(-S B τ)` and `a = S B ln 10`, the closed-form solution for
elution during the ramp (`t0*k0 > t_D` and `u - t_D <= t_G`) is:

```
tR = t0 + tD + (1/a) * ln(1 + a * (t0*k0 - tD))
```

provided `a > 0`, `k0 > 0`, and the argument is positive; if
`t0*k0 <= t_D`, the isocratic branch applies. Non-linear/multi-segment
gradients are integrated numerically: split at dwell and program segment
boundaries, use composite Simpson panel refinement until
`|I_2n - I_n|/15 <= tol` (`tol = 1e-10` allocated per smooth piece; panels
start at 8 and double to a cap of 65,536), bracket the root of
`I(u) - 1 = 0` by doubling, and bisect to `1e-9 s` or integral residual
`1e-10`, reporting iterations/residual. If no root is bracketed within the
declared search window, return an explicit error, never a guessed peak.

Units: `t0`, `tR`, `t_D`, `t_G` seconds or minutes consistently; `V_D` volume;
`F` volume/time; `φ` fraction; `B` fraction/time; `a` inverse time.

Assumptions/validity: same as LSS plus constant flow/temperature, dwell
volume supplied/measured, no viscosity-induced flow gradients, no pressure
dependence, gradient composition linear in time at the pump (nonlinear pump
mixing is a declared imperfection), and no column equilibration lag beyond
dwell. `V_D`/`F`/gradient segment times must be finite/non-negative; dwell
volume missing → `Unknown` for gradient runs (cannot silently assume zero).

Status: **needs cited parameters** for `log10 k_w`, `S`, column `t0`, dwell
volume; **needs user-defined parameters** for gradient program/dwell;
algorithm implementation is deterministic and tested in H2.

### 4.4 Efficiency and band broadening

Equations:

- `N = 5.54 * (tR / w_half)^2` (half-height width; also report alternative
  `N = 16*(tR/w_base)^2` if used, never mix conventions silently).
- `H = L / N` (plate height).
- van Deemter: `H = A + B/u + C*u`, where `u` is the declared mobile-phase
  linear velocity (interstitial or superficial—must be stated; convert with
  porosity if needed).
- `u_opt = sqrt(B/C)`, `H_min = A + 2 sqrt(B*C)` when `B,C>0`.
- For Gaussian peaks, `σ_t = tR / sqrt(N)`; `w_half = 2 sqrt(2 ln 2) σ_t`;
  `w_base = 4 σ_t`.
- Extra-column variance (time domain): `σ_total² = σ_col² + σ_inj² +
  σ_tubing² + σ_detector²` (independent Gaussian contributions), with each
  term documented in volume/time and converted with `F`.

Units: `tR` s; `w` s; `N` dimensionless; `L` m; `H` m; `u` m/s; `A` m;
`B` m²/s; `C` s; σ variance s².

Assumptions/validity: Gaussian peak and linear isotherm for `N` from
half-height; EMG/tailing peaks require careful interpretation of apparent `N`;
van Deemter A/B/C are empirical method/column/analyte/flow records valid over
their measured flow range; no universal constants. Extra-column terms add as
variances only for independent Gaussian dispersions. If constants absent →
`Unknown`/user-defined columns/challenge.

Status: **needs cited parameters** (A/B/C or N per column/analyte/method);
**needs user-defined parameters** (instrument extra-column data).

### 4.5 Peak shape: Gaussian, EMG, overload

Gaussian:

```
h(t) = A_peak / (σ sqrt(2π)) * exp(-(t - tR)^2 / (2 σ^2))
```

Peak area `∫ h dt = A_peak` (signal×time; with flow conversion gives mass
if detector response factor is known).

Exponentially modified Gaussian (EMG):

```
h(t) = (A_peak / (2 τ)) * exp((σ²/(2τ²)) - (t - tG)/τ)
       * erfc((1/√2) * (σ/τ - (t - tG)/σ))
```

with Gaussian centroid `tG`, Gaussian width `σ>0`, exponential decay
`τ>0` (tailing; `τ=0` reduces to Gaussian), and `A_peak` the area. The
implementation must use a numerically stable `erfc`/log-space evaluation for
large arguments and document which `tR` convention (apex vs centroid vs tG)
is reported. `tR` for reporting is defined as peak apex for retention/
resolution; centroid/Gaussian component parameters are also exposed.

USP tailing factor: `T = W_0.05 / (2 f)`, where `W_0.05` is peak width at 5%
of peak height and `f` is the distance from the peak start/front edge to the
peak apex at that height (USP `<621>` convention). For a Gaussian peak
`T = 1`; `T > 1` indicates tailing. Report the exact measurement convention
and height baseline.

Column overload: a nonlinear isotherm/overload hook is designed as an
optional user/sourced model (`k(c)` or Langmuir-like saturation). Without an
overload parameter set, injection above a declared linear range is flagged
`Estimated`/rejected; no peak shape is fabricated solely from mass. A
documented linear-range check and overload warning are mandatory.

Status: Gaussian/EMG **needs cited/user-defined shape parameters**; overload
**research-level** until a sourced isotherm model/parameters exist.

### 4.6 Backpressure

Use a packed-bed Darcy/Kozeny–Carman correlation with explicit parameters:

```
u_s = F / A_c                         (superficial velocity)
ΔP = 180 * η * L * (1 - ε_e)^2 * u_s / (d_p^2 * ε_e^3)
```

(equivalently `ΔP = φ η L u_s / d_p²` with flow-resistance `φ` supplied from
the selected correlation), where `η` is mobile-phase dynamic viscosity, `L`
column length, `d_p` particle diameter, `ε_e` external/interstitial porosity,
`A_c = π d_c²/4` empty-column cross-section, and `F` volumetric flow.

Units: ΔP Pa; η Pa·s; L, d_p, d_c m; A_c m²; F m³/s; u_s m/s; φ dimensionless.

Assumptions/validity: incompressible Newtonian mobile phase, uniform packed
bed, spherical particles, no wall-channeling, isothermal, flow independent of
pressure (valid in the usual HPLC pressure range), Kozeny–Carman valid only
in its stated porosity/particle/Reynolds range. Viscosity is mobile-phase
composition/temperature-specific and must be sourced or user-defined;
approximate viscosity outside declared range is `Estimated`. Pressure above
the column/instrument limit → explicit warning/refusal; partial blockage
increments flow resistance (see §5).

Status: **needs cited/user-defined parameters** (η, ε_e, d_p, geometry,
flow-resistance correlation); viscosity may need cited mixture data.

### 4.7 UV detector

Beer–Lambert:

```
A(λ) = Σ_i ε_i(λ) * b * c_i(t)
T = 10^-A
```

with stray light fraction `f` and blank `A_blank`:
`T_obs = (1-f) * 10^-(A+A_blank) + f`, `A_obs = -log10(T_obs)`.
Signal is `S(λ,t) = k_det * A_obs(λ,t) + drift(t) + noise(t)` with detector
saturation/linearity limit `A_max` and time constant `τ_det` (first-order
low-pass or convolution on the sampled signal). Flow-cell path length `b`
is a declared record. Multi-wavelength/spectrum mode requires ε(λ) records;
single-wavelength mode requires only the declared λ. Absorbance outside the
linear/saturation range is flagged `Estimated` or refused.

Assumptions/validity: dilute absorbing species, linear Beer–Lambert within
declared range, no fluorescence/scattering unless separately modelled,
absorbance proportional to concentration in the detector cell, no refractive
index artifact, temperature/pH/solvent effects only where ε records declare
them. Missing ε or detector records → `Unknown`/user-defined.

Status: **needs cited parameters** (ε/spectra) and **user-defined instrument
parameters** (b, stray light, noise, drift, saturation, time constant).

### 4.8 Ionisable analytes and pH

For an acid/base with neutral and ionic forms:

```
k_obs = f_neutral * k_neutral + f_ion * k_ion
```

where fractions are computed from the existing DamaLab equilibrium/acid-base
model (activities and activity coefficients included) at the declared
mobile-phase pH/temperature/composition. For a monoprotic acid,
`f_ion = 1 / (1 + 10^(pKa - pH))` in the ideal/activity-corrected form using
`a_H+`; for a base the complementary expression applies. The exact fraction
must come from the equilibrium solver/speciation routine, not a hardcoded
Henderson–Hasselbalch shortcut.

**Mixed water–organic pH caveat:** the existing aqueous equilibrium model is
calibrated for water; pH in methanol/acetonitrile-water differs on the
operational pH scale and pKa shifts. If the method declares an organic
fraction above the approved aqueous model's applicability, the engine must:
use a supplied mixed-solvent pH/pKa record if available, otherwise flag the
prediction `Estimated` and display the solvent/pH caveat; never present it as
aqueous pH. If pKa/k_neutral/k_ion are missing → `Unknown`.

Status: **computable with approved data** for aqueous-only approved species
and pH; **needs cited parameters** for mixed-solvent pKa/retention;
otherwise **needs user-defined parameters**.

### 4.9 Instrument and method imperfections

All imperfections are explicit parameter sets, seeded where stochastic, and
physically applied to the forward signal/state before user processing:

| Imperfection | Model placement | Physical effect | Required parameters |
| --- | --- | --- | --- |
| Baseline drift | detector signal | additive smooth drift `b0 + b1 t + ...` (declared polynomial/linear) | drift coefficients/units, validity window |
| Noise | detector signal | seeded Gaussian/Poisson-like noise with declared magnitude | noise sigma/type/seed |
| Injection volume error | injector/sample amount | multiplicative/absolute injection amount error; changes peak area | error distribution/seed/calibration |
| Carryover | injector/column | fraction of previous injection remaining in next run, applied to sample mass | carryover fraction (and seed if variable) |
| Ghost peaks | detector/chromatogram | added artifact peaks with declared retention/area/shape, not assigned to analyte | ghost list source/user record |
| Column ageing | column | gradual decrease of `N`/increase `A`/change retention per injection/run; never changes analyte identity silently | ageing rate/run count/valid range |
| Temperature effect | retention/LSS | temperature-dependent `k_w`,`S` or van't Hoff/declared coefficient | activation enthalpy/coefficients, valid T range |
| Pump pulsation | flow/pressure | periodic flow ripple (declared frequency/amplitude) affecting `u`, `tR`, pressure and peak timing | amplitude/frequency/waveform |
| Air bubble | flow/pressure/baseline | local flow drop/pressure spike/detector baseline disturbance with duration and magnitude | bubble time window/size/response model |
| Partial blockage | pressure/flow | increased flow resistance `φ`/backpressure and optionally reduced flow; propagates to retention/peak timing | blockage factor/onset time |
| Extra-column band broadening | peak variance | add declared variance to peak width | injection/tubing/detector variance records |
| Detector time constant | detector | first-order low-pass/convolution broadening and delay | τ_det |

Every imperfection report records active flags, parameter values, seed and
stream labels; unmodelled effects are explicitly listed as not active.
`air bubble`/`partial blockage` are deterministic physical scenario
parameters, not scripted pictures.

## 5. Parameter inventory, candidate sources and single-record format

The companion
[`docs/hplc-source-audit.md`](hplc-source-audit.md) lists each parameter set,
candidate sources, licence status and proposed single-record JSON template.
At design level the complete required inventory is:

- Column geometry: `L`, `d_c`, `d_p`, `ε_t`/`ε_e`, optional `V_D` (dwell),
  pressure rating, temperature range, particle/column notes.
- Mobile phase: organic modifier identity, fraction `φ`, flow `F`, viscosity
  `η(T,φ)`, density, pH record, gradient program, mixing accuracy.
- Analyte: `log10 k_w`, `S`, `k_neutral`, `k_ion`, pKa/ionisation records,
  UV `ε(λ)`/λmax, detector response factor, molecular mass/charge where
  needed, validity ranges.
- Peak/efficiency: `A`,`B`,`C` or column `N`/plate count vs flow, peak
  shape `σ`,`τ`, extra-column variances, overload parameters (if any).
- Instrument/detector: path length, wavelength/bandpass, stray light,
  baseline/drift, noise magnitude, linear/saturation limit, time constant,
  injection volume/error, carryover, pump pulsation, dwell volume, pressure
  limit, aging rates.
- Processing/validation: calibration standards/QC/unknowns, baseline/drop-line
  rules, acceptance criteria, LOD/LOQ/linearity/recovery/precision data.

Sources found/approved so far:

- Approved equilibrium data (PHREEQC/CHNOSZ) may provide aqueous pKa/activity
  species for aqueous-only ionisation; no HPLC `log10 k_w`, `S`, viscosity,
  column or detector records are present in approved packs.
- XrayDB (CC0-1.0) was imported separately for XRD scattering, not HPLC.
- Indicator/UV-Vis/pKa data require per-record citations or user-defined
  records; no HPLC dataset is approved/imported by this design.
- Candidate sources and licences are deliberately listed as proposals in the
  companion audit; no dataset will be imported without explicit owner
  approval.

## 6. Schema changes and migration

- Keep equilibrium `DataPack` schema v13 unchanged.
- Add an HPLC method/parameter pack schema version 1 (JSON/TOML) with
  explicit `sources`, `parameter_records`, `columns`, `mobile_phases`,
  `analytes`, `methods`, `instrument_models`. Use the existing source/
  provenance/accuracy/status convention and add explicit `validity` and
  `conditions` objects.
- Keep the existing small indicator pack schema separate initially; a future
  unified analytical pack can reference it. Do not silently rewrite existing
  generated packs.
- Migration: existing packs remain valid; HPLC packs are additive and loaded
  by id. Validation rejects missing provenance, unknown units, out-of-range
  parameters, and `sourced` records without source references. All generated
  files record transformations/original retention if derived.
- Schema files will be generated under `schema/` in H1; this H0 only defines
  the fields and rules.

## 7. Verification plan and acceptance gates

Each milestone has independent expected values (never DamaLab's own output):

- **H1:** tR = t0(1+k) at several k, 1e-9 relative; Rs/N/tailing from generated
  chromatograms match closed forms; peak area proportional to mass and mass
  balance; seeded noise reproducible native/WASM; overload/out-of-range
  warnings/errors.
- **H2:** linear gradient against an independent high-precision Python script
  (`scripts/`, mpmath/Decimal) and closed-form LSS solution; convergence/error
  bounds with dwell volume.
- **H3:** acid/base opposite pH trends, maximal change near pKa, limiting
  neutral retention; independent Henderson–Hasselbalch/activity check.
- **H4:** UV detector and each fault has a physical signature test (blockage
  pressure rises proportionally, bubble disturbs pressure/baseline, aging
  lowers N).
- **H5:** sequence table, peak detection/manual integration, calibration/
  unknown inference with uncertainty, LOD/LOQ/linearity/recovery/precision;
  hidden truth separate; no compliance claim.
- **H6:** gesture-only bench, live worker chromatogram, challenges and
  science view; real screenshots/recording required; cosmetic list explicit.

## 8. Bench screen: what is computed vs cosmetic

Computed/from engine: retention times, peak shape/width, N/tailing/Rs,
pressure from correlation and blockage, detector signal/absorbance, faults and
warnings, accuracy badges, calibration/integration results, source/parameter
display.

Cosmetic only: glassware/column cartridge artwork, solvent colour rendering,
droplet/stream animation, pump LED/pulsation indicator artwork, live plot
antialiasing/grid, sound, progress spinner, UI ease timing. Cosmetic items
must not be used as scientific evidence and are listed in the UI/help text.

## 9. Citations used for the design equations

- van Deemter, J. J.; Zuiderweg, F. J.; Klinkenberg, A. “Longitudinal
  diffusion and resistance to mass transfer as causes of nonideality in
  chromatography.” *Chemical Engineering Science* 1956, 5(6), 271–289.
- Snyder, L. R.; Dolan, J. W. *High-Performance Gradient Elution: The
  Practical Application of the Linear-Solvent-Strength Model*; Wiley, 2007.
  DOI `10.1002/0470055529` (LSS `log k = log k_w - S φ`, gradient integral
  and dwell/gradient delay treatment).
- Foley, J. P.; Dorsey, J. G. “Equations for Calculation of Chromatographic
  Figures of Merit for Ideal and Skewed Peaks.” *Analytical Chemistry* 1983,
  55(4), 730–737 (EMG/tailing/figures of merit).
- Foley, J. P.; Dorsey, J. G. “A Review of the Exponentially Modified
  Gaussian (EMG) Function: Evaluation and Subsequent Calculation of Universal
  Data.” *Journal of Chromatographic Science* 1984, 22, 40–46.
- USP General Chapter `<621>` *Chromatography* (plate number half-height
  convention and USP tailing factor; cited as convention, not compliance
  claim).
- Carman, P. C. “Fluid flow through granular beds.” *Transactions of the
  Institution of Chemical Engineers* 1937, 15, 150–166 (Kozeny–Carman
  packed-bed flow-resistance correlation; empirical limits).
- Snyder, L. R.; Kirkland, J. J.; Dolan, J. W. *Introduction to Modern
  Liquid Chromatography*, 3rd ed.; Wiley, 2010 (general HPLC theory,
  extra-column/peak/UV detector practice; textbook reference).
- DamaLab existing internal docs: `docs/analytical-design.md` (pipeline,
  provenance, seeded RNG, worker, accuracy policy) and
  `docs/accuracy-policy.md`.

These citations are references for standard mathematical forms. The exact
column/analyte/method constants are not supplied by citing a textbook; they
must be cited/user-defined records with conditions and validity ranges.

## 10. Known limits at H0

- No HPLC code, CLI command, schema parser, virtual-lab mode, or data import
  is added by H0.
- No HPLC parameter dataset is approved or imported. H1/H2 will require
  user-defined/synthetic fixtures until specific records are approved.
- Mixed water–organic pH/pKa and viscosity models are empirical; they will be
  flagged `Estimated` outside declared ranges.
- Column overload and quantitative structure-based predictions are
  research-level; the initial model must explicitly warn/return `Unknown`
  rather than inventing them.
- The simulation is a typical-method model, not a prediction of a specific
  real column or a validated regulatory method.
