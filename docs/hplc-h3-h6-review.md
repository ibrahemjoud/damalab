# HPLC Milestones H3–H6 Review

Status: implementation complete for review. All values in the H6 bench are
from a synthetic teaching fixture; no scientific dataset was imported.

## H3 — pH-dependent retention

Implemented in `sim_core::analytical::hplc::ph_retention`:

- `IonisableRetention` with acid/base neutral/ionic retention factors, pKa,
  and ionic activity coefficient;
- acid fraction `[A-]/[HA] = 10^(pH-pKa)/gamma_A-` and base fraction
  `[BH+]/[B] = 1/(10^(pH-pKa)*gamma_BH+)`;
- `k_obs = f_neutral*k_neutral + f_ion*k_ion`;
- `observed_retention_from_equilibrium` reads pH and the ionic species
  activity coefficient from an existing `EquilibriumSolution`; missing pH or
  species is an explicit error.

Tests: acid retention falls and base retention rises with pH; finite-difference
maximum change occurs near pKa; pH << pKa acid limit approaches `k_neutral`;
independent Henderson–Hasselbalch/activity arithmetic matches; a sim-cli test
uses the approved M3 equilibrium pack/solver with acetic acid/NaOH to show
opposite/falling retention from real solver pH and acetate activity
coefficient.

Limits: mixed water–organic pH/pKa is not modelled; only the declared aqueous
activity coefficient is used. No new pKa data imported.

## H4 — detector, imperfections, troubleshooting

- `hplc::detector`: UV detector wrapper over the existing Beer–Lambert/stray
  light model and causal first-order detector time-constant filter.
- `hplc::faults`: partial blockage pressure multiplier, air-bubble transient
  pressure/baseline disturbance, column-ageing plate-number reduction, and
  bubble baseline application.
- Existing H1 baseline/drift/noise and overload warning remain.

Tests: blockage raises backpressure proportionally; bubble disturbs pressure
and baseline only near its time window; ageing lowers N according to the
declared relation (and a simulated aged column can be created); UV absorbance
uses Beer–Lambert; detector time constant broadens a pulse without changing
its DC behaviour.

Limits: fault models are declared empirical mechanisms, not first-principles
fluid/electrokinetic simulations. Bubble/blockage effects on retention are not
coupled back into the flow/peak model yet; only the tested signatures are
modelled.

## H5 — sequence, integration, calibration, validation

- `hplc::processing::integrate_with_linear_baseline`: drop-line/linear
  baseline integration.
- `hplc::sequence`:
  - autosampler entries for Blank, Standard, QC, Unknown;
  - external-standard linear calibration using the shared `fit_linear`;
  - regression uncertainty propagation for unknown concentration;
  - LOD/LOQ from replicate blanks via the shared `detection_limits` formula;
  - `validate_hplc_runs` wrapper around the existing documented validation
    calculations (linearity, LOD/LOQ, recovery, matrix effect, precision).
- Hidden true concentration is not an argument to sequence inference; tests
  show equal areas with different hidden truth infer identically, while a
  separately stored truth is recovered within regression uncertainty.

Tests: synthetic known concentration recovery; LOD/LOQ/recovery/matrix/precision
formulas; rejection of missing standards. No FDA/ICH compliance claim is made.

Limits: sequence processing is headless/core only (no `hplc sequence` CLI yet);
precision/recovery require the user to supply separate validation observations;
matrix effect requires user neat/matrix slopes.

## H6 — Virtual Lab HPLC bench

Added a gesture-only HPLC panel inside the Virtual Lab bench toolbar
("HPLC bench"):

- tap challenge cards: separate three compounds (`Rs >= 1.5` and last
  retention `<= 600 s`) or find cause of tailing;
- tap mobile-phase bottle cards (20%, 50%, 80% synthetic organic fractions);
- tap sample loading;
- hold "HOLD TO RUN" to advance the live chromatogram;
- tap troubleshooting actions (replace tubing, dilute sample, replace column);
- tap Science view to inspect synthetic parameter values, model assumptions,
  sources/limitations and cosmetic-only list;
- no sliders or numeric input fields; all displayed numbers come from engine
  outputs; accuracy label is Estimated; disclaimer is always shown.

Tests: separation challenge passes at 50% organic and fails at the fast/slow
choices; tailing challenge fails until the tubing fix is selected; headless
egui rendering test exercises the bench and science view.

Limits:

- Bench simulation is computed in-process from the core model for this small
  synthetic fixture; it is not yet routed through the solver worker protocol
  (worker integration remains for a follow-up).
- No real screenshots/recording were produced in this environment; visual
  verification is **NOT RUN**.
- The bench uses a synthetic teaching fixture, not an imported/approved HPLC
  method.
- Tailing troubleshooting uses an EMG extra-column mixing mechanism; overload
  peak shape and detailed aged-column shape are not implemented beyond the
  declared warning/widening model.
