# DamaLab Virtual Analytical-Chemistry Layer — Design

Status: **design only — not implemented**. No code, solver behaviour, schema,
or scientific data is changed by this document.

Date: 2026-12-31

Companion document:
[`docs/analytical-data-audit.md`](analytical-data-audit.md) — parameter-set
inventory, candidate sources, licence status, and single-record proposal
template. That audit is a proposal only; it approves and imports nothing.

## 0. Purpose and invariants

DamaLab's core rule is that outcomes are calculated from validated species
properties and explicit scientific models, never retrieved as stored answers.
The analytical layer extends that rule to expensive laboratory procedures:

```
true sample state (equilibrium/kinetics engine)
  -> forward instrument/observation model
  -> documented, seeded imperfections
  -> raw reading
  -> user processing: calibration, inference, validation
  -> reported result
```

The following invariants apply everywhere in this design:

1. **No outcome is stored in advance.** A method computes its signal from the
   solved sample composition, instrument settings, and parameter records.
2. **Truth and inference are separate types and separate data paths.** The
   hidden true concentration, identity, or amount is never passed into the
   calibration/inference function. It may only be compared with the inferred
   result after inference, for validation or a deliberate reveal.
3. **Simulated results are never labelled `Measured`.** Analytical results
   are `Calculated` or `Estimated`; missing/insufficient data is `Unknown`.
   `Scripted` remains reserved for future sandboxed add-ons. Weakest-link
   propagation follows [`docs/accuracy-policy.md`](accuracy-policy.md).
4. **Every parameter is a record with provenance.** Compound or
   instrument-specific constants carry value, units, conditions, uncertainty
   (or explicit `not_stated`), validity range, source/reference, and status.
   A missing required record makes the result `Unknown`; it is never filled
   with a convenient default.
5. **Users may supply their own parameters.** A user-defined record is
   labelled `user_defined` and is never presented as sourced. This allows a
   method to run when the built-in database has a gap without inventing data.
6. **Models expose their limits.** Every result reports method, assumptions,
   range checks, warnings, sources/licences, and whether it is inside the
   model's declared validity.
7. **No regulatory-compliance claim.** Calibration and validation formulas
   are documented calculations. A passing simulated validation does not make
   a method "FDA approved" or "ICH compliant".

## 1. Generic method interface

All methods use one pipeline and one set of shared types. A method is a
composition of models and protocol steps, not a separate scientific engine.

### 1.1 Pipeline roles

| Role | Responsibility | Must not do |
| --- | --- | --- |
| `AnalyticalSample` | Immutable snapshot plus lineage: equilibrium/kinetics state, solvent mass/volume, phase amounts, dilution history, protocol operations, true values for simulation | Leak hidden truth to inference |
| `ForwardModel` | Deterministic noiseless physics/chemistry mapping from sample state and settings to a response | Add random noise or apply calibration |
| `ImperfectionModel` | Add documented real-world disturbances to the noiseless response using a reproducible stream | Invent a new scientific response |
| `CalibrationModel` | Fit standards to a response model and quantify fit quality/uncertainty | Fit on hidden truth |
| `InferenceModel` | Invert the calibrated response from unknown observations | Read hidden truth or stored outcomes |
| `ValidationModel` | Compute linearity, LOD, LOQ, recovery, precision, matrix effect from supplied measurements and truth only when validation explicitly allows truth comparisons | Claim regulatory compliance |
| `MethodProtocol` | Ordered protocol steps, sample creation/dilution, instrument settings, calibration/inference wiring | Contain method-specific physics |

### 1.2 Pseudotypes and required fields

The exact Rust names will follow existing `sim-core` style, but the design
requires these semantic fields:

```text
AnalyticalSample
  sample_id, parent_ids[]
  equilibrium_or_kinetics_state   // solved state or explicit kinetics snapshot
  solvent_mass_kg, solution_volume_m3 (optional/estimated)
  operations[]                    // additions, dilutions, transfers, separation
  truth: Option<SampleTruth>      // simulation-side only; never passed to inference

ParameterRecord
  id, kind
  value, unit
  conditions { temperature_k, pressure_pa, ionic_strength, medium, ... }
  uncertainty { value, unit, distribution/coverage, note | not_stated }
  validity { min, max, unit, range_basis }
  source_id, reference, attribution/licence
  status: Sourced | UserDefined | Estimated | Unknown
  accuracy: Calculated | Estimated | Unknown
  notes

ForwardRequest
  sample: AnalyticalSample
  settings: InstrumentSettings
  parameters: ParameterSet
  truth excluded

ForwardResponse
  clean_signal: Signal
  units, channel/label
  diagnostics: residuals/warnings/validity_flags

ImperfectionSpec
  blank, noise_type, noise_magnitude, seed
  drift, carryover, contamination
  saturation, stray_light, resolution
  matrix_effect, calibration_error, operator_error
  each with provenance and applicability limits

RawReading
  values[] with units and uncertainty (optional)
  channel metadata, settings snapshot, seeded stream identifiers

InferenceResult
  value, unit
  uncertainty
  accuracy label (Calculated or Estimated)
  method, assumptions, sources, warnings
  validity status
  calibration/inference diagnostics

MethodResult
  raw_reading, processed/inferred result, protocol trace, sample lineage
  hidden truth is absent from this public result unless explicitly revealed
```

`ForwardModel::evaluate` returns an error for out-of-range settings or
missing parameters; it does not silently clamp. A missing parameter is
represented as `Unknown`/`MissingParameter` with the parameter id, not as
zero. `ImperfectionModel` is applied only after the noiseless response is
available and records which effects were active. `CalibrationModel` and
`InferenceModel` receive only calibration/observation data and parameter
records.

### 1.3 Uncertainty and calibration

- **Closed-form measurements** propagate uncertainty by first-order
  sensitivity analysis (or an explicitly documented interval method).
- **Nonlinear calibration/inversion** uses a documented covariance matrix or
  seeded Monte Carlo; the number of draws, seed, and sampling model are part
  of the result.
- **Seed handling**: a scenario declares a base seed. Each operation derives
  a deterministic substream from `(base_seed, method_id, protocol_step,
  replicate_index, channel_id)`. Results record the exact derived seeds.
- **Calibration**: ordinary least squares for homoscedastic calibration;
  weighted least squares when standard uncertainties/replicate variances are
  supplied. Replicate blanks provide the blank standard deviation `σ_blank`;
  if no blanks/replicates exist, LOD/LOQ are `Unknown` rather than assumed.
- **LOD/LOQ**: documented ICH-style formulas `LOD = 3.3 σ/S` and
  `LOQ = 10 σ/S`, where `σ` is the blank/response standard deviation and `S`
  is the calibration slope. The document must also state the calibration
  model, number of replicates, and whether `σ` is measured from simulated
  blank responses or supplied. These are formula implementations, not a
  compliance claim.
- **Linearity**: report calibration model, residuals, slope/intercept
  uncertainties, coefficient of determination, and residual pattern. Do not
  report "linear" without stating the tested range and acceptance criterion
  supplied by the user/protocol.
- **Recovery** = `(measured/observed - blank) / (true/spiked - blank) × 100%`
  with explicit blank correction; **matrix effect** compares calibration
  slopes in matrix versus neat solvent (or equivalent documented ratio);
  **precision** reports repeatability/intermediate precision at stated
  conditions. No default acceptance limits are invented; the user/protocol
  supplies criteria or the result is descriptive.

## 2. Method specifications

The status vocabulary is:

- **A — computable now with approved data:** the required scientific data are
  already in approved packs or shared constants, though code must still be
  implemented and method-specific instrument/operator settings are supplied
  by the user.
- **B — needs sourced parameters:** implementation can run with user-defined
  records, but a built-in result needs an owner-approved sourced record.
- **C — needs user-defined parameters:** the method is principally a
  user-supplied parameter/method model (or declared recovery); no universal
  default exists.
- **D — research-level:** not supportable as a general predictive method with
  the current engine and data; only a limited, clearly labelled model could
  be offered later.

All methods require user-supplied instrument/operator settings or approved
records for them; "A" does not mean instrument calibration data are bundled.

### 2.1 Acid–base and potentiometric titration

**Status:** A (pH-probe titration for species in approved M3/M6 packs);
indicator endpoint is B until an indicator record is approved.

**Physical model and equations.**

- A protocol maintains total solvent mass, total added moles of each neutral
  reagent/titrant, and total solution volume. At each addition increment the
  equilibrium solver is called on the updated totals.
- For each step, pH is computed from activity:
  `pH = -log10(a_H+)` (the existing solver convention). Activity coefficients
  come from the selected `ActivityModel` (Davies/Pitzer) with its declared
  range.
- Equivalence is computed independently from the stoichiometric amount of
  titrant needed to satisfy the charge/proton balance of the initial analyte,
  or from a numerical equivalence analysis of the calculated curve when the
  reaction stoichiometry is not simple. It is never inferred from the
  indicator.
- Indicator speciation uses approved acid–base equilibria for the indicator
  forms (for example `HIn ⇌ H+ + In-`) and equilibrium activities:
  `alpha_i = [species_i] / sum_j [species_j]`. Visual endpoint is a declared
  observation criterion based on approved colour/transition data; it is
  reported separately from equivalence.
- Potentiometric endpoint detection operates only on the observed pH/volume
  data, for example a user-selected derivative/inflection or Gran-style
  analysis. The method, window, and fit are reported.
- Unknown concentration inference uses only dispensed titrant volume (or
  mass), standardized titrant concentration, sample aliquot volume/mass, and
  the declared endpoint/stoichiometry. The hidden true concentration is
  compared only after inference.

**Parameters and sources.**

- Acid/base equilibria, activity parameters, water properties: existing
  approved PHREEQC and CHNOSZ packs (M3/M6) for the covered species;
  additional analytes require sourced records.
- Indicator constants and colour/transition range: none approved in the
  current packs; each indicator must be proposed as a small cited record.
- Burette/pipette tolerances, drop volume, reading resolution, pH-electrode
  slope/offset/drift: user-defined or manufacturer/calibration sourced; no
  default accuracy is assumed.
- Titrant density/water content (needed for rigorous dilution accounting):
  user-defined/sourced; otherwise the model must report the dilution
  assumption and mark the result `Estimated`.
- CO2 absorption into NaOH: requires approved CO2 equilibria and, for
  time-dependent uptake, sourced mass-transfer/kinetics parameters. With the
  existing CO2 pack, closed-system equilibrium is possible; open-air uptake
  is `Unknown` until a rate/mass-transfer model is approved.

**Imperfections.** Burette/pipette tolerance and reading/parallax error,
drop-size discretization, titrant concentration/calibration error, pH
electrode offset/slope/drift and resolution, indicator transition and visual
threshold uncertainty, CO2 absorption/contamination, temperature drift, and
solver convergence failure (reported, never hidden).

**Valid range.** Same temperature/pressure/composition limits as the chosen
equilibrium pack (currently curated packs are restricted to 298.15 K and
1 bar; ionic strength outside the activity-model warning threshold becomes
`Estimated`). Acid/base constants outside their declared range are refused
or marked `Estimated`.

**Verification tests.**

1. Strong acid + strong base against an independent charge-balance/analytic
   calculation and matching PHREEQC additions across the curve.
2. Weak acid + strong base (approved acetic-acid data) against PHREEQC with
   identical model/constants; check pH away from equivalence and buffer
   region.
3. Endpoint versus equivalence: an indicator with a transition near but not
   at equivalence yields a different endpoint; the test must fail if code
   substitutes equivalence for endpoint.
4. Known-concentration recovery within a stated uncertainty budget from a
   seeded noisy burette/electrode simulation.
5. Mass and charge conservation at every solved step (use existing solver
   residuals/tolerances).
6. Missing indicator record returns `Unknown`; missing pH-probe calibration
   parameters returns `Unknown`/user-defined requirement.

### 2.2 Precipitation / qualitative ion tests

**Status:** A for AgCl precipitation with the approved M4/M6 pack; B for the
wider halide/qualitative observation series (e.g. AgBr, AgI and colour/
solubility rules require curated approved data or user-defined records).

**Physical model.** Mixing updates element totals and calls equilibrium with
active pure-solid phases. A solid is observed when its equilibrium amount is
above the declared reporting threshold (with the solver's phase appearance
rules). Saturation is `SI = log10(IAP/K)`; precipitation amount follows the
solved mass balance and charge balance. Qualitative descriptions (precipitate
present/colour/dissolves in reagent) are computed from solved phase amounts
and approved observation records; colours/visual descriptions are annotated
as qualitative/illustrative.

**Parameters and sources.** Approved phase dissolution logK,
activity model, and aqueous complexation records from PHREEQC-derived packs
(M4 AgCl; raw approved PHREEQC includes additional species that require
curation); observation/colour records need approved single records or
user-defined input.

**Imperfections.** Mixing incompleteness (if a mixing model is supplied),
detection threshold/visual limit, false-negative observation below the
threshold, contamination, and matrix effects from competing ligands or
precipitates. No hidden "if Ag+ then yellow" rule is allowed.

**Valid range.** Model's T/P/ionic-strength/species range; phase presence is
only reported within those ranges.

**Verification tests.** Reproduce the existing PHREEQC AgCl comparison
(amount and saturation index), check element/charge balances, and test that
an absent/insufficient phase remains absent; synthetic halide tests must be
marked synthetic unless approved records exist.

### 2.3 Gravimetric analysis

**Status:** B (needs sourced parameters for co-precipitation, drying stability
and real solubility/occlusion data; ideal stoichiometric mass can use
approved equilibrium data where available).

**Physical model.** After precipitation, filtration separates solid from
mother liquor. Let `n_precip` be the solved amount of the weighed phase and
`M` its molar mass; ideal dry mass is `m = n_precip M`. Soluble loss is
computed by solving or evaluating the solubility of the solid in the stated
wash/filtrate volume at the stated temperature; retained impurity/occluded
mother liquor and co-precipitation require a documented distribution model
(single-parameter or empirical recovery model with user/sourced parameters).
Drying removes volatile solvent until a declared dryness criterion; drying
loss/decomposition is computed from approved thermal data if available,
otherwise the user supplies a declared residual mass fraction. The reported
weighed mass is the sum of phase mass minus losses plus impurities, compared
with balance resolution/calibration and buoyancy drift.

**Parameters and sources.** Phase formula/molar mass, solubility equilibrium,
activity model (approved packs); co-precipitation distribution coefficient,
occlusion/wash efficiency, drying temperature/time and residual composition
(user-defined or sourced); balance resolution/repeatability/calibration
(user-defined or manufacturer record).

**Imperfections.** Soluble loss, incomplete precipitation, co-precipitation/
occlusion, incomplete washing, drying loss or thermal decomposition, moisture
re-uptake, weighing drift, balance resolution, filter retention, operator
transfer loss.

**Valid range.** Solid phase and temperature range of the solubility/thermal
data; declared wash/dry conditions. If no drying/co-precipitation data exist,
the result is an ideal estimate (`Estimated`) or `Unknown` for the missing
contribution.

**Verification tests.** Independent stoichiometric mass from element balance;
solubility-loss comparison against equilibrium/PHREEQC for an approved solid;
mass conservation through filtration/wash/dry; synthetic distribution-model
test with an exact known recovery; balance-resolution test verifying no
more significant digits than the declared instrument resolution.

### 2.4 EDTA complexometric titration

**Status:** B (current approved curated packs contain no EDTA/Eriochrome
Black T records; a user may supply parameter records).

**Physical model.** Add EDTA (as the appropriate protonation-state/titrant
form) incrementally and solve aqueous complexation/acid–base equilibria.
Conditional formation constants follow from the metal–EDTA formation
constant and EDTA protonation side-reaction coefficients:
`K' = K * alpha_Y4- / alpha_M` (with additional side reactions if present).
Hardness is the sum of dissolved Ca and Mg amounts (and any other declared
contributors), converted to the reporting unit with explicit formula/
molar-mass sources. Indicator competition is included as extra equilibria,
not as an endpoint table. Endpoint is computed from the approved indicator
distribution/observation criterion; equivalence is computed separately from
metal/ligand mass balance.

**Parameters and sources.** Metal–EDTA formation constants, EDTA acid
constants, metal hydrolysis/competing-ligand constants, indicator
acid–base/metal-binding and colour data, buffer composition/constants, and
activity model. Candidate sources must be audited per the companion document;
currently none are in approved analytical records.

**Imperfections.** Titrant standardization error, burette/pipette tolerance,
pH/buffer drift, indicator blocking/competition, impurity metals, kinetics
of ligand exchange (if a sourced rate model exists; otherwise timing is
`Unknown`), dilution, and activity-model range.

**Valid range.** Declared pH, ionic strength, temperature, and concentration
range of the sourced constants; outside range result is `Estimated`/`Unknown`.

**Verification tests.** Independent conditional-constant/charge-balance
calculation with a synthetic parameter set; equivalence mass balance; an
endpoint-versus-equivalence test; known-hardness recovery with seeded
uncertainty; missing-parameter `Unknown` test.

### 2.5 Redox and iodometric/permanganate titrations

**Status:** B (approved packs cover limited Fe/O2 and generic redox species;
no approved starch/iodometric indicator or full kinetic data for the listed
methods).

**Physical model.** Add titrant and solve the coupled equilibrium/redox
mass-action system with element and charge balance. Redox potential is
computed from `E = E° + (RT/(nF)) ln(Q)` for an approved half-reaction or
from solved species activities; no electron species is invented. A titration
curve is calculated only when the redox couples are enabled and all required
species/constants are available. If a reaction is kinetically blocked or no
rate law is sourced, equilibrium may still be displayed but the observed
endpoint/time is `Unknown` and no automatic endpoint is inferred. Starch
indicator/colour and permanganate self-indication require approved optical/
colour records. Stoichiometric equivalence is computed independently from
balanced half-reactions/electron balance; endpoint is observation-based.

**Parameters and sources.** Redox potentials/equilibrium constants, acid/
complexation constants, activity model (approved PHREEQC redox data where
curated); kinetic rate laws for time-dependent reactions (approved kinetics
packs or user-defined sourced records); indicator optical/colour records;
electrode standard potential/calibration.

**Imperfections.** Electrode drift/calibration error, indicator transition,
oxygen/air oxidation contamination, kinetics/induction period, burette
tolerance, color perception, temperature, and matrix/competing redox species.

**Valid range.** Redox model conditions, enabled/disabled couple status, and
kinetic data validity. Disabled couples must produce a visible warning.

**Verification tests.** Independent Nernst/stoichiometric calculation for an
aligned synthetic or approved redox couple; equivalence electron balance;
check that a disabled/unsourced couple prevents endpoint inference; compare
with PHREEQC only when same species, logK, activity model and enabled redox
assumptions are aligned.

### 2.6 UV–Vis spectrophotometry

**Status:** B (Beer–Lambert code is straightforward, but approved molar-
absorptivity spectra are not in the current packs).

**Physical model.** For wavelength `λ` and path length `l`:
`A(λ) = Σ_i ε_i(λ) c_i l`, with `c_i` from solved speciation (converted
from molality using solvent mass/volume/density) and `T = 10^-A`.
A full spectrum requires `ε_i(λ)` records on a declared wavelength grid;
single-wavelength records may be used only at that wavelength. Absorbance
outside the calibration/valid range is flagged; nonlinearity may be modelled
with a documented stray-light fraction `A_obs = -log10(10^-A + f_stray)` and
detector saturation. Dilution series use the same sample/species model.

**Parameters and sources.** Molar absorptivity spectra with wavelength,
solvent, temperature, pH and units; cuvette path length/tolerance;
spectrometer wavelength accuracy/bandpass, photometric noise, stray light,
saturation; blank absorbance; dilution glassware tolerances. ε data require
an approved source/user-defined records; instrument data are user-defined or
manufacturer/calibration sourced.

**Imperfections.** Blank/cuvette mismatch, stray light, detector noise and
saturation, wavelength error/bandpass convolution, path-length tolerance,
dilution/volume error, temperature/pH speciation shift, sample turbidity/
scattering, contamination.

**Valid range.** Wavelength/absorbance range for which ε and instrument
models are valid; linear Beer–Lambert range is a property of the calibration
and must be shown, not assumed universal.

**Verification tests.** Analytic `A = ε c l` for one or more species;
dilution/linearity check; stray-light formula limiting behaviour at high A;
seeded calibration and unknown recovery; missing-ε `Unknown`; compare to an
independent reference only when matching spectra/bandpass are available.

### 2.7 Ion-selective electrodes (potentiometry)

**Status:** B (Nernst model is generic; ion-selective membrane/selectivity
records are not approved).

**Physical model.** For ion `i` of charge `z_i`:
`E = E0 + (RT/(z_i F)) ln a_i = E0 + (2.303 RT/(z_i F)) log10 a_i`, with
`a_i` from the equilibrium state. Selectivity uses
Nikolsky–Eisenman–style extension `E = E0 + (RT/(z_i F)) ln(a_i + Σ_j K_ij a_j^(z_i/z_j))`
when selectivity coefficients are supplied. Calibration determines `E0` and
slope; slope is compared with the theoretical Nernst slope. Drift is a
documented time-dependent offset (requires a drift model/time axis); response
time is `Unknown` unless kinetics is supplied.

**Parameters and sources.** `E0`/calibration, Nernst slope/offset, selectivity
coefficients, detection limit, drift, response time, reference electrode
potential, temperature. Instrument values are user-defined/calibrated;
selectivity requires sourced records.

**Imperfections.** Offset/calibration error, slope error, drift, noise,
selectivity interference, sample matrix/ionic strength, temperature,
response lag, junction potential.

**Valid range.** Activity/concentration, pH, temperature and interference
limits declared by the parameter records; outside range `Estimated`/`Unknown`.

**Verification tests.** Exact Nernst slope from constants at 298.15 K; two-
point calibration and unknown recovery; Nikolsky interference formula test;
missing selectivity/interference data `Unknown`; seeded drift reproducibility.

### 2.8 Cyclic voltammetry (CV)

**Status:** B for reversible/quasi-reversible planar-diffusion models with
sourced/user parameters; D for predictive coupled mechanisms/adsorption.

**Physical model.** Initial support: planar semi-infinite diffusion with a
reversible Nernstian boundary condition and optionally Butler–Volmer
kinetics. Current response is the convolution of surface flux with the
diffusion operator (documented discretization and convergence tolerances).
For the reversible diagnostic limit, the Randles–Sevcik relation
`i_p = 0.4463 n F A C* (n F v D / (R T))^(1/2)` and peak separation
`ΔE_p ≈ 2.303 R T/(n F)` (≈ 59.16/n mV at 298.15 K) are the independent
checks. Capacitive background `i_c = C_dl A v` (plus documented potential
dependence) and uncompensated resistance `iR` may be included when supplied.
Peak potentials/currents are computed by the forward model; a mechanism is
not claimed as identified from a single simulated CV.

**Parameters and sources.** `n`, formal potential `E°`, diffusion coefficients
`D`, concentration, electrode area, scan rate/window, temperature, transfer
coefficient `α`, standard rate constant `k0`, double-layer capacitance,
uncompensated resistance, reference electrode. All require sourced or
user-defined records.

**Imperfections.** Capacitive current, iR drop, electrode area/roughness,
baseline drift/noise, scan-rate/window error, uncompensated resistance,
electrode fouling (requires model/data), temperature.

**Valid range.** Planar diffusion/electrode geometry, scan rates and
concentration where model assumptions hold; validity flags are mandatory.

**Verification tests.** Randles–Sevcik peak current and reversible peak
separation against the analytic formulas; convergence under grid/time-step
refinement; scan-rate scaling; known concentration recovery; missing `D`/`E°`
or unsupported mechanism returns `Unknown`.

### 2.9 Flame tests, AAS, and ICP-OES

**Status:** B (emission-line wavelengths/intensities, atomic absorption
coefficients and plasma response require sourced records).

**Physical model.** Flame emission uses sourced atomic/ionic emission line
wavelengths and relative intensities plus a declared excitation/atomization
model; AAS uses `A = -log10(I/I0)` and a calibration curve from sourced
absorbance/concentration data; ICP-OES uses sourced line wavelengths and
calibration response with background/matrix correction. Flame-test colours
are rendered from a documented colorimetric mapping of the wavelength/intensity
spectrum and are explicitly **illustrative**; they are not identification
proof and cannot replace a spectrometer or matrix-validated method.
Line identification is only reported when a sourced line record matches the
observed wavelength within the declared instrument resolution; otherwise it
is `Unknown`.

**Parameters and sources.** Emission/absorption wavelengths and intensities,
transition probabilities/oscillator strengths if used, atomization/excitation
parameters, instrument resolution/bandpass, calibration standards, internal
standard, matrix interference, background; color matching functions (if
colours are rendered). All need sourced/user-defined records.

**Imperfections.** Spectral overlap/interference, matrix/ionization
suppression/enhancement, flame/plasma temperature/drift, background,
detector noise/saturation, wavelength calibration error, dilution error,
contamination, spectral bandwidth.

**Valid range.** Wavelength/line data and calibration range; flames/plasmas
are outside the existing equilibrium 298 K model and require separate
documented instrument models and temperature data.

**Verification tests.** Calibration linearity and unknown recovery from
synthetic standards; line wavelength/resolution matching; matrix-interference
formula test; flame colour is tested only for documented illustrative
rendering, never as an identification test; AAS absorbance analytic test.

### 2.10 Paper chromatography and thin-layer chromatography (TLC)

**Status:** B (Rf/retention data are method-specific and not approved).

**Physical model.** For a developed plate, `Rf = d_solute / d_solvent_front`
(0 ≤ Rf ≤ 1). A one-dimensional plate/partition model computes band
positions from a declared retention/partition parameter and solvent-front
distance; plate efficiency/band broadening determines spot width and
resolution. Mixture separation reports predicted spot positions only from
supplied parameters; no structure-based Rf prediction. Visualisation requires
an approved detection/colour record; otherwise spots are reported as
detected/undetected with `Unknown` appearance.

**Parameters and sources.** Rf or partition coefficient with stationary phase,
mobile phase, temperature, saturation/development conditions, plate length,
sample spot size, detection limit/color reagent. Method-specific sourced
records or user-defined.

**Imperfections.** Solvent-front/evaporation variation, stationary-phase
nonuniformity, spotting/application error, overloading, tailing, detection
threshold, visual colour uncertainty, temperature/chamber saturation.

**Valid range.** Only the declared plate/solvent/temperature system; Rf
outside [0,1] or missing data is refused/`Unknown`.

**Verification tests.** Analytic Rf from a synthetic known band; mixture
resolution/position formula; mass balance of applied amount; missing Rf
`Unknown`; no hidden compound-to-Rf lookup.

### 2.11 HPLC and GC

**Status:** B (retention/partition and detector response data are method-
specific and not approved).

**Physical model.** In the simplest linear isocratic/isothermal model:
dead time `t0 = V_m/Q`; retention factor `k = (t_R - t0)/t0`; retention
time `t_R = t0(1+k)`. Plate number `N = 16(t_R/w)^2` (baseline width) or
`5.54(t_R/w_1/2)^2` (half-height width); resolution
`Rs = 2(t_R2 - t_R1)/(w1 + w2)` (or the equivalent half-height form);
peak width from `N`. Van Deemter `H = A + B/u + C u` gives plate height
when coefficients are supplied. Detector signal is `response_factor ×
mass_or_concentration` plus baseline/noise. Gradient/temperature-programmed
GC/HPLC requires a declared elution model and parameters, not interpolation
from stored chromatograms. GC retention indices (Kovacs/Kovats) and FID
response require sourced records; HPLC detector response depends on the
detector/chromophore and requires records or calibration.

**Parameters and sources.** Column dimensions/porosity, flow rate, dead
volume, retention factor/partition coefficient or retention time,
plate/van Deemter coefficients, peak-shape parameters, detector response/
linearity, temperature/pressure program, injection volume, internal standard.
All method-specific parameters need sourced or user-defined records.

**Imperfections.** Flow/pressure/temperature drift, injection time/volume
error, column aging, extra-column volume, peak tailing/fronting, detector
noise/drift/saturation, carryover, co-elution, matrix effects, retention-time
drift, integration baseline error.

**Valid range.** Declared column/mobile-phase/temperature/flow range and
linear detector range; outside range `Estimated`/`Unknown`.

**Verification tests.** Analytic retention time/plate number/resolution from
synthetic parameters; Van Deemter minimum; seeded retention drift and
carryover checks; calibration/unknown recovery; missing retention data
`Unknown`; no stored chromatogram lookup.

### 2.12 Mass spectrometry (exact mass, isotope pattern, targeted quantification)

**Status:** A for exact mass and isotope-pattern calculation from the
approved IAEA ground-state masses/abundances (after curating those fields);
B for resolution/ion suppression/calibration; D for untargeted identification
and de novo fragmentation.

**Physical model.** For an ion formula, monoisotopic/exact `m/z` is computed
from the sum of isotope masses plus electron-mass correction for the ion
charge (and adduct/proton mass if declared): `m/z = (Σ n_j m_j - z m_e)/|z|`.
The isotope envelope is the multinomial distribution over natural isotope
abundances (with sourced abundances), convolved across elements and charge
states. Instrument resolution `R = m/Δm` defines peak width/overlap and
whether nominally isobaric species are resolved. Ion suppression/enhancement
is a declared matrix/co-elution factor applied to response (sourced or
user-defined). Targeted quantification uses calibration standards and
response factors; tandem MS transitions and fragmentation are accepted only
as sourced/user-defined method records or explicit fragment-ion models, not
predicted from formula alone.

**Parameters and sources.** Nuclide exact masses, natural isotopic abundances
(approved IAEA data, subject to curation of available fields); ion formula/
charge/adduct; resolution/calibration; detector response, ion suppression
factors, internal standards, collision/transition records (method-specific,
sourced or user-defined); fragmentation data (sourced library/user-defined).

**Imperfections.** Mass calibration error/drift, finite resolution/isobaric
overlap, isotope-ratio measurement bias, detector saturation/noise,
ion suppression/enhancement, contamination/carryover, matrix effects,
fragmentation variability. Untargeted spectra absent a library are `Unknown`.

**Valid range.** Mass/resolution/abundance validity, detector linear range,
matrix-specific suppression record; no claim for elements/isotopes missing
from the approved data.

**Verification tests.** Exact mass and isotope pattern for formulas whose
nuclide data are in the approved pack, checked against independent
combinatorial calculation; resolution-overlap analytic test; targeted
calibration/recovery; missing isotope data/unknown formula `Unknown`; no
stored mass spectrum.

### 2.13 Thermogravimetric analysis (TGA) and differential scanning calorimetry (DSC)

**Status:** B (approved NASA/PHREEQC data provide some heat-capacity/
reaction enthalpies, but decomposition reactions, kinetics and phase-change
data are not approved for general samples; user-defined records can drive a
limited model).

**Physical model.** For TGA, total sample mass is
`m(T,t) = m0 - Σ_j Δm_j α_j(T,t)`, where `Δm_j` is the stoichiometric mass
loss for decomposition/desorption step `j` from balanced reactions and
`α_j` is conversion. If kinetics are supplied, `dα_j/dt = A_j exp(-E_a,j/(RT))
f(α_j)` with a declared reaction-order/nucleation model, temperature program
`T(t)`, and mass/heat-transfer limits stated. Without kinetics, only
stoichiometric equilibrium/complete-step mass loss can be shown with time/
path `Unknown`.

For DSC, heat flow includes `m Cp dT/dt` plus reaction/transition enthalpy
terms `Σ ΔH_j dα_j/dt`, with a declared baseline and calibration factor;
the total transition enthalpy is the time integral of heat flow after
baseline subtraction. Sample and reference heat capacities need sourced/user
records. Coupled heat/mass transport is outside the initial model.

**Parameters and sources.** Decomposition reaction stoichiometry, molar
masses, reaction enthalpies, heat capacities as functions of T (NASA CEA/
approved data where species match), kinetics (A, Ea, model) from approved
kinetics records or user-defined sourced records, temperature program, sample
mass, pan/buoyancy, calibration factor, baseline. Thermal data must come from
approved packs/user records; no generic decomposition table.

**Imperfections.** Baseline/buoyancy drift, temperature lag/calibration,
sample heterogeneity, heat-transfer limitation, pan effects, gas-flow/purge
effects, moisture/contamination, kinetic parameter uncertainty, discretization
error.

**Valid range.** Temperature range of Cp/enthalpy/kinetic records and
declared heating rate/sample-size validity; outside range `Estimated` or
refused.

**Verification tests.** Stoichiometric mass loss for a synthetic/approved
reaction; analytic first-order conversion for a fixed temperature program;
DSC enthalpy integral/Cp analytic test; seeded baseline/noise reproducibility;
missing kinetic/enthalpy data `Unknown`.

### 2.14 X-ray diffraction (XRD)

**Status:** B (approved COD files provide three crystal structures; the
current generated catalog has cell/space-group metadata but not parsed atomic
coordinates; atomic scattering factors are not approved).

**Physical model.** Bragg's law `n λ = 2 d_hkl sin θ` gives reflection
positions from the sourced unit cell and Miller indices. Structure factors
`F_hkl = Σ_j f_j(s) occ_j exp(-B_j s^2) exp(2πi(h x_j + k y_j + l z_j))`
with atomic scattering factors `f_j`, occupancies, Debye–Waller factors and
symmetry-generated positions give relative intensities (with multiplicity,
Lorentz–polarization and instrument factors where declared). Powder
reflection positions are computed from the cell; intensities require full
coordinates/symmetry and scattering-factor data. Peak broadening uses a
declared instrument/particle-size profile. Preferred orientation and
quantitative phase analysis require additional user/sourced models and are
not claimed from peak positions alone.

**Parameters and sources.** Unit-cell parameters, space group/symmetry
operations, atomic coordinates/occupancies/thermal parameters (raw approved
CIFs can supply coordinates once parsed; additional structures require
owner-approved imports), X-ray wavelength, atomic scattering factors
(separate source required), instrument geometry/broadening, background,
preferred-orientation parameters. Only cell-based peak positions can be
computed from current approved metadata; intensity calculations are `Unknown`
until scattering/coordinate data are available for the selected structure.

**Imperfections.** Wavelength/zero-point/calibration error, peak broadening/
instrument profile, preferred orientation, sample displacement, background,
peak overlap, amorphous content, texture, absorption, counting noise.

**Valid range.** Cell/space-group validity and wavelength/geometry range;
intensity only where complete structure/scattering data are valid.

**Verification tests.** Analytic d-spacing from known cell parameters and
Bragg's law; cubic/known reflection indexing; intensity check against an
independent structure-factor implementation/source when data are approved;
missing coordinates/scattering factors `Unknown`; no stored diffractogram.

### 2.15 Sample preparation: SPE and digestion

**Status:** C (declared recovery is inherently user-defined; kinetic/phase
data can upgrade to sourced where available).

**Physical model.** SPE is a sequence of loading, wash, elution and
collection steps. Mass balance:
`m_eluted = m_loaded × f_recovery`, with optional capacity/breakthrough and
wash-loss terms from a declared isotherm or empirical recovery record.
Digestion is a sample-destruction/transfer step with a declared recovery
`f_digest` and, if sourced, a first-order or declared kinetic conversion
model; incomplete digestion leaves an explicit undigested fraction. Matrix
conversion/volume changes are tracked in sample lineage. Declared recovery
must be labelled user-defined/estimated and cannot be presented as a
universal recovery.

**Parameters and sources.** Sorbent/analyte capacity and partition/breakthrough
parameters or declared recovery; wash/elution volumes; sample load; digestion
reagent/temperature/time and recovery/kinetics. User-defined by default;
sourced records only when approved. No default recovery is hardcoded.

**Imperfections.** Recovery variation, breakthrough, wash loss, incomplete
elution, contamination/carryover, evaporation, digestion incompleteness,
volume/transfer error; user-declared uncertainty.

**Valid range.** Only declared matrix/analyte/conditions; otherwise
`Estimated`/`Unknown`.

**Verification tests.** Exact mass balance with declared recovery; recovery
range validation (0–100%); synthetic breakthrough curve; contaminant/carryover
mass accounting; missing recovery returns `Unknown`.

### 2.16 Method validation

**Status:** A (generic statistics/formulas; synthetic data can verify
implementation without new scientific data).

**Physical model/equations.** Compute from supplied calibration and
validation observations, with declared replicate structure:

- calibration fit and residuals (ordinary or weighted least squares);
- LOD/LOQ from replicate blank standard deviation and calibration slope
  (`3.3σ/S`, `10σ/S`), or documented alternative supplied by the user;
- linearity metrics over a declared range;
- recovery against a known spike/true value, with blank correction;
- matrix effect from matrix/neat calibration slopes or a documented
  signal ratio;
- precision as repeatability/intermediate standard deviation/relative
  standard deviation at stated levels;
- uncertainty propagation including calibration, dilution, and operator
  components where records exist.

Each calculation is a function in `sim-core`; the protocol supplies the
acceptance criteria, confidence/replicate structure, and whether truth may be
used for validation. Acceptance criteria are never invented.

**Parameters and sources.** Calibration/validation measurements, blank/
spike truths (truth only in validation role), uncertainties, replicate
metadata, optional acceptance criteria. No source data needed for the
statistical engine; the measurements themselves can come from any method or
synthetic fixtures.

**Imperfections.** Real measurement noise/drift etc. enter through the
method's imperfection model; validation does not add its own noise. In
validation reports, if synthetic data are used they are marked synthetic;
statistical results are `Calculated` only when formulas and inputs are
validated, otherwise `Estimated`/`Unknown`.

**Valid range.** Model assumptions (linear calibration, normal errors for
some uncertainty formulas, sufficient replicates, range/level). If
assumptions are violated or replicates missing, report limited/`Unknown`.

**Verification tests.** Exact synthetic calibration (zero residuals, exact
slope/intercept); analytic LOD/LOQ from known σ/S; recovery with exact spike;
matrix slope ratio; precision from known repeats; missing blanks/unknowns
`Unknown`; tests assert absence of compliance wording and no truth leakage.

## 3. Workspace architecture and reuse

### 3.1 Crate placement

| Crate | Contents | Reused existing items |
| --- | --- | --- |
| `sim-core` | `analytical` module: generic traits/types, parameter records, seeded RNG, uncertainty, calibration, validation, method forward models (`titration`, `spectroscopy`, `electrochemistry`, `chromatography`, `mass_spec`, `thermal`, `diffraction`, `sample_prep`) | `equilibrium`, `kinetics`, `activity`, `water`, `species`, `units`, `accuracy`, `status`, `stoichiometry` |
| `sim-data` | Analytical parameter-pack schema, parser/validator, unit extensions, provenance validation, generated/curated pack conversion, JSON schema, optional pack references from game/bench config | `Source`, `Uncertainty`, `AccuracyLabel`, `Quantity`, `ImportRecord`, validation patterns, units |
| `sim-cli` | Headless analytical scenario parser/runner, audit/validation reports, JSON output, reference comparison harness | existing scenario/report patterns, equilibrium CLI, pack loading |
| `sim-view` | Virtual instrument panels, calibration/unknown workflows, graphs, protocol/bench tools, worker DTOs and UI status | bench page/vessel/session, tool UI, worker client, accuracy inspector/notebook |
| `sim-app` | Bundled analytical pack/manifest wiring for native/web/Android | existing embedded-pack/build pipeline |

No graphics, filesystem, or network code enters `sim-core`; all scientific
models stay independent of UI.

### 3.2 Schema changes and migration

- **Separate analytical parameter-pack schema, version 1**, rather than
  expanding the equilibrium `DataPack` immediately. Rationale: parameter
  records serve instruments/methods, have their own conditions/status, and
  must support many small user-approved records without regenerating all
  equilibrium packs. The pack file has:
  - `schema_version`, `pack` metadata/licence/origin;
  - `sources` compatible with existing source/provenance records;
  - `parameter_records[]` with the fields in §1.2;
  - optional `instrument_models[]` (settings/default ranges, not measured
    outcomes) and `methods[]` references/validity metadata;
  - explicit `origin` separation (`synthetic_fixture`, `imported`,
    `generated`, plus user-defined records only in user/local packs).
- Reuse existing `AccuracyLabel`, `Uncertainty`, `Source`, `ImportRecord`
  and validation conventions. Add units needed by analytical quantities
  (absorbance, wavelength/wavenumber, molar absorptivity, electrode
  potential, current, scan rate, retention time, conductance, mass-to-charge)
  with explicit dimensions/conversion validation.
- Validator rules: every `sourced` record must reference an approved source
  and include reference/validity; imported data must preserve licence
  metadata; generated derivations must retain originals; user-defined
  records cannot claim a source; records with missing required fields are
  `unknown`/rejected; synthetic fixtures cannot be labelled `Measured`.
- **Migration plan**: no change to equilibrium `DataPack` v13 in the first
  analytical iteration; existing packs remain valid. Analytical packs are
  versioned independently and loaded alongside the equilibrium pack used to
  produce the sample. If a future unified pack is desired, add an optional
  `analytical` block in a new DataPack schema with an explicit in-memory
  upgrade path (legacy packs default to no analytical records) and regenerate
  generated packs; never silently invent missing parameter records.
- Schema generation/validation will produce
  `schema/analytical-parameter-pack.schema.json` and CLI validation tests.

### 3.3 Determinism on native and WASM

- Implement a small, documented, dependency-free integer PRNG in `sim-core`
  (fixed algorithm/version, e.g. a specified 64-bit generator) rather than
  relying on OS entropy or platform `rand` behaviour.
- Seed derivation uses stable identifiers and integer mixing:
  `stream_seed = derive(base_seed, method_id, step_index, replicate_index,
  channel_id)`. Every seeded result records base seed and derived stream ids.
- Uniform variates are platform-deterministic integers-to-floats. Gaussian/
  other variates and transcendental physics (`exp`, `ln`, etc.) may differ by
  a few ULPs across native/WASM math libraries; tests use documented
  numerical tolerances and cross-target consistency tests report differences
  rather than promising bit-identical floating point.
- No wall-clock time or hash-map iteration order enters a seeded result;
  time-dependent processes use the protocol's simulated time.
- Stochastic calibration/inversion accepts a seed and draw count; same
  inputs/seed produce the same result on the same build target, and within
  stated cross-target tolerance.

### 3.4 Worker execution

- Heavy analytical jobs (full titration curves, spectra, chromatograms,
  calibration/bootstrap uncertainty, validation batches) run in the existing
  native thread / WASM Web Worker, never on the UI thread.
- Extend the worker protocol with analytical request/reply DTOs (pack refs,
  sample/protocol snapshot, settings/parameter records, seed, sequence
  number) and progress/result messages. The worker loads/caches the
  analytical pack and reuses the solver engine; UI only sends intent and
  renders replies.
- Keep sequence-number checks and FIFO reply ordering; stale replies are
  discarded. Coarse jobs are split into bounded chunks if needed; each chunk
  carries job id/sequence metadata. Cancellation is cooperative between
  chunks; a cancelled job never partially updates displayed results.
- The same job runner is exercised headlessly by tests/CLI; WASM uses the
  same deterministic core.

### 3.5 Bench and protocol connection

The bench remains a presentation/interaction layer. Physical actions emit
protocol steps into the sample/protocol log; the worker computes from the
protocol snapshot.

| Bench tool/action | Protocol step/effect |
| --- | --- |
| Drag reagent/solid to vessel | `AddReagent`/`AddSolid` (amount from tool calibration; uncertainty recorded) |
| Burette stopcock/drops | `AddTitrant` increments with dispensed volume and burette reading/operator imperfection |
| Pipette/wash bottle | `Transfer`/`AddSolvent` with calibrated volume and tolerance |
| pH probe immersion | `Measure` pH from solved activity + electrode imperfections |
| Balance | `Weigh` from sample mass + balance resolution/calibration |
| Filter/dry/desiccator (future bench tools) | `Filter`, `Wash`, `Dry`, `Weigh` protocol steps |
| Virtual instrument bench | `SetInstrument`, `RunMeasurement`, calibration/unknown workflow; raw data and processed results shown with sources/warnings |

Sample lineage records every operation; a dilution creates a child sample
with a parent link, so inference always knows the dilution factor and its
uncertainty. Hidden truth is stored only in the simulation/session side and is
excluded from inference payloads.

## 4. Imperfection applicability matrix

`●` primary, `○` optional/only with supplied model, blank = not modelled
initially.

| Effect | Wet titr. | Precip/grav. | UV-Vis | ISE | CV | Flame/AAS/ICP | TLC/HPLC/GC | MS | TGA/DSC | XRD | SPE/digest |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Blank signal | ○ | ○ | ● | ○ | ● | ● | ● | ● | ● | ● | ○ |
| Random noise (seeded) | ● | ○ | ● | ● | ● | ● | ● | ● | ● | ● | ○ |
| Drift | ● | ○ | ● | ● | ● | ● | ● | ● | ● | ● | ○ |
| Carryover/contamination | ○ | ○ | ○ | ○ | ○ | ○ | ● | ● | ○ | ○ | ● |
| Stray light / saturation |  |  | ● |  | ○ detector | ● detector | ● detector | ● detector | ○ | ● detector |  |
| Resolution limit | ○ pH/indicator | ○ visual | ● bandpass/λ | ○ | ○ | ● spectral | ● chrom. | ● m/z | ● T range | ● 2θ |  |
| Matrix effect/interference | ● | ● | ● | ● | ○ | ● | ● | ● | ○ | ○ | ○ |
| Calibration error | ● | ○ balance | ● | ● | ● | ● | ● | ● | ● | ● | ○ |
| Operator/volume error | ● | ● | ● | ○ | ○ | ● | ● injection | ○ | ○ | ○ | ● |
| CO2/air/oxygen | ● NaOH | ○ oxidation |  |  | ○ | ● flame | ○ | ○ | ○ |  |  |
| Co-precipitation/occlusion |  | ● |  |  |  |  |  |  |  |  |  |
| Drying/thermal loss |  | ● |  |  |  |  |  |  | ● | ○ | ● digestion |
| Ion suppression/enhancement |  |  |  |  |  | ● | ○ | ● |  |  |  |
| Preferred orientation |  |  |  |  |  |  |  |  |  | ● |  |
| Breakthrough/wash loss |  |  |  |  |  |  |  |  |  |  | ● |
| Detector saturation |  |  | ● | ○ | ○ | ● | ● | ● | ○ | ● |  |

The protocol selects applicable effects with explicit parameters. Noise
without declared magnitude is not silently added; if an effect is required
but unsupported/unknown, the result is `Unknown` or explicitly flagged as
unmodelled.

## 5. Readiness summary

| Method | Status | Main blocker |
| --- | --- | --- |
| Acid–base/potentiometric titration | A | pH-probe cases using M3/M6 species; indicator endpoint needs approved indicator record |
| Precipitation/qualitative tests | A (AgCl subset) / B | broader halide/colour and observation records need curation/approval |
| Gravimetric analysis | B | co-precipitation/drying/occlusion parameters; ideal mass uses approved equilibrium data |
| EDTA titration | B | no EDTA/EBT records in approved curated packs |
| Redox/iodometric titration | B | limited curated redox/indicator/kinetic data |
| UV–Vis | B | molar absorptivity spectra and instrument records |
| ISE | B | selectivity/electrode records |
| Cyclic voltammetry | B (simple) / D (coupled mechanisms) | electrochemical parameters; mechanism prediction research-level |
| Flame/AAS/ICP | B | line/response/matrix records; flame colours illustrative |
| Paper/TLC | B | method-specific Rf/partition/detection records |
| HPLC/GC | B | method-specific retention/response/column records |
| Mass spectrometry | A (exact mass/isotopes after curation) / B / D | IAEA masses/abundances exist; resolution/suppression need records; untargeted ID research-level |
| TGA/DSC | B | decomposition/kinetics/phase-change records |
| XRD | B | raw COD limited; coordinates/scattering factors not yet available |
| SPE/digestion | C | declared recovery user-defined; optional sourced kinetics |
| Method validation | A | statistics only; no new scientific data |

"Computable now" still requires implementing the analytical layer and tests;
this table classifies data readiness only.

## 6. Ranked implementation order and risks

1. **Analytical core + validation math + schema**
   - Build generic types, provenance/status validation, seeded RNG, uncertainty,
     calibration/validation formulas, CLI serialization and tests.
   - Risks: over-general abstraction; ambiguous uncertainty semantics;
     accidental truth leakage into inference; schema-model mismatch.

2. **Acid–base/potentiometric titration**
   - Reuse equilibrium solver; add incremental additions, dilution accounting,
     pH-probe model, endpoint vs equivalence, unknown inference, CLI.
   - Risks: titrant density/solvent-mass convention; performance of many
     equilibrium solves; convergence near equivalence; electrode/operator
     parameters absent; indicator data still unapproved.

3. **Precipitation + gravimetric analysis**
   - Reuse approved AgCl pack; add filtration/wash/dry/weigh protocol steps
     and balance/uncertainty model.
   - Risks: missing co-precipitation/drying data; phase-selection sensitivity;
     visual/qualitative records; overstating precision.

4. **UV–Vis + ISE (shared calibration/optical-electrode framework)**
   - Implement Beer–Lambert/stray light/dilution and Nernst/selectivity models
     with user-defined parameters and synthetic tests.
   - Risks: no approved ε/selectivity data; activity-to-concentration
     conversion/density; stray-light/calibration assumptions.

5. **HPLC/GC/TLC separation layer**
   - Retention/plate/van Deemter/peak-shape/detector model; method parameters.
   - Risks: method-specific data almost entirely unavailable; risk of implying
     structure-based retention prediction; gradient/programmed elution scope.

6. **Mass spectrometry exact mass/isotope/resolution**
   - Curate approved IAEA mass/abundance fields for exact-mass/isotope engine;
     add resolution and calibration/suppression model.
   - Risks: isotope-abundance coverage in snapshot; ion/adduct conventions;
     fragmentation/library absence; overclaiming identification.

7. **EDTA and redox/iodometric titrations**
   - Reuse titration core; add conditional constants, indicator competition,
     redox/Nernst and kinetics gating.
   - Risks: missing constants/kinetic data; redox equilibrium vs real
     timescale; indicator colour records; source audit burden.

8. **Electrochemistry (CV)**
   - Implement reversible/quasi-reversible diffusion solver + diagnostics.
   - Risks: numerical stability/validation, mechanism over-interpretation,
     parameter gaps, performance.

9. **TGA/DSC**
   - Add temperature programs, kinetics, Cp/enthalpy and heat-flow baseline.
   - Risks: decomposition data missing; heat-transfer limitations; coupled
     kinetics/thermal model complexity.

10. **XRD**
    - Parse approved CIF coordinates/symmetry and add cell-based positions,
      then structure factors/scattering records/profile.
    - Risks: limited COD coverage, atomic scattering-factor source/licence,
      texture/quantitative phase complexity.

11. **Flame/AAS/ICP, sample prep, advanced validation workflows**
    - Flame/plasma line/response models and declared recovery steps.
    - Risks: line/matrix data licensing; colour/sample-prep models could be
      mistaken for quantitative predictions; keep limits explicit.

## 7. Approximation register

Every effect below remains an approximation even when implemented; the
result must state it.

- **Thermodynamic equilibrium vs time:** equilibrium solver assumes
  completeness; kinetic barriers/induction periods require sourced rate laws,
  otherwise timing/endpoint is `Unknown`.
- **Curated data range:** M3–M6 packs are restricted to 298.15 K/1 bar and
  declared composition/ionic-strength ranges; Davies above its warning
  threshold is approximate; Pitzer only where coefficients and T range exist.
- **Titrant dilution:** volume-to-solvent-mass conversion needs density/water
  content; without it dilution is estimated and explicitly labelled.
- **Indicators/visual endpoint:** colour transition depends on lighting,
  observer, ionic strength, temperature, solvent and indicator concentration;
  a record-based transition interval/visual model is an approximation, never
  a universal endpoint.
- **CO2 uptake:** closed-system CO2 equilibrium is not open-air absorption;
  uptake needs mass-transfer/kinetic parameters; air exposure is an
  approximation/`Unknown`.
- **Precipitation/gravimetry:** pure solid phase/ideal solid solution;
  co-precipitation, occlusion, Ostwald ripening, filtration efficiency and
  drying/thermal decomposition are simplified empirical models, not a
  first-principles prediction. Balance/glassware tolerances are user-supplied,
  not universal.
- **EDTA/redox:** conditional constants at fixed ionic strength/temperature
  and no kinetic limitation unless supplied; indicator blocking/competition
  approximated by included equilibria; redox potentials must be aligned with
  the same standard-state/activity model.
- **UV–Vis:** Beer–Lambert is linear only in the declared range; stray light
  is a scalar fraction unless a wavelength-dependent model is supplied;
  scattering/turbidity, fluorescence, refractive-index and polychromatic
  bandpass effects are simplified; ε temperature/pH dependence only where
  recorded.
- **ISE:** Nernst/Nikolsky–Eisenman is an equilibrium approximation; drift,
  hysteresis, response time, junction potential and fouling are simplified or
  user-defined; activity model range applies.
- **CV:** planar semi-infinite diffusion and Butler–Volmer kinetics are ideal
  models; migration, convection, adsorption, electrode roughness/fouling,
  uncompensated resistance distribution and coupled chemical reactions are
  limited/absent; a simulated CV does not identify a mechanism uniquely.
- **Flame/AAS/ICP:** emission colours are illustrative colorimetric rendering
  of lines, not a visual identification standard; atomization/excitation,
  matrix suppression, spectral overlap and plasma conditions are simplified/
  user-parameterized; flame/plasma conditions extend beyond the 298 K
  equilibrium data.
- **Chromatography:** linear isocratic/isothermal partition/plate models
  assume Gaussian/declared peak shapes, constant flow/temperature and no
  column aging; gradient/programmed runs require additional models;
  retention parameters are method-specific and cannot be predicted from
  structure.
- **Mass spectrometry:** exact mass/isotope pattern is ideal formula
  arithmetic; finite resolution, detector response, ion suppression and
  adducts/fragmentation are simplified; untargeted identification from a
  single spectrum is not supported without a sourced library/model.
- **TGA/DSC:** lumped sample temperature, no spatial gradients/heat transport
  unless a model is supplied; decomposition mechanism/kinetics and Cp data
  limited to sourced records; baseline/buoyancy simplified.
- **XRD:** ideal powder/kinematic scattering; no dynamical diffraction,
  texture/preferred orientation unless parameterized, no amorphous/phase
  quantification by default; cell-only positions do not imply intensities;
  limited approved structures.
- **SPE/digestion:** declared recovery is an empirical scalar/curve, not a
  prediction; breakthrough/carryover/kinetics only if supplied; microwave
  digestion heating is lumped/declared.
- **Validation statistics:** OLS/WLS, first-order uncertainty propagation and
  LOD/LOQ formulas rely on assumptions (linearity, variance model, blank
  definition, independence); Monte Carlo relies on declared distributions;
  results do not establish regulatory compliance.
- **Seeded imperfections:** reproducible on a given build target; Gaussian/
  transcendental operations may differ by small floating-point tolerances
  across native/WASM; parameter/model error is represented only by the
  declared uncertainty/noise model, not by unknown systematic truth.
- **Operator/visual errors:** simplified scalar/reading error models, not a
  full human-factors model.

## 8. Non-goals for the first implementation

- No stored spectra/chromatograms/outcomes or compound-to-result lookup.
- No untargeted identification, de novo structure elucidation, or
  structure-based prediction of retention/spectra without sourced models.
- No instrument manufacturer-specific performance claims.
- No regulatory compliance certification.
- No new data import without a separate owner-approved import record; the
  companion audit is a proposal only.
