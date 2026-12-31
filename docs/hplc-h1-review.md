# HPLC Milestone H1 Review — Isocratic Model and Peaks

Status: implementation complete for review. No H2 gradient work has started.

Date: 2026-12-31

Design basis: [`docs/hplc-design.md`](hplc-design.md) and
[`docs/hplc-source-audit.md`](hplc-source-audit.md).

## Implemented

- `sim-core::analytical::hplc`:
  - `Column` geometry, `V0`, `t0=V0/F`, interstitial velocity, plate count
    from declared N or van Deemter, Kozeny–Carman backpressure.
  - `LssRetention` with `log10 k = log10 k_w - S*phi` and declared validity
    range check (out-of-range phi is an explicit error).
  - selectivity, plate/selectivity resolution, half-height resolution.
  - Gaussian and EMG peaks, stable documented `erfc` approximation, area
    conservation, extra-column variance, plate-number conversion.
  - seeded baseline offset/drift/Gaussian noise using existing
    `sim_core::analytical::rng`.
  - generated chromatogram measurement: half-height width, 5% width, USP
    tailing factor, apparent plate number, resolution.
- `sim-cli`:
  - TOML/JSON isocratic scenario schema (`hplc_scenario.rs`).
  - command `damalab-cli hplc isocratic <scenario.toml|scenario.json>`.
  - JSON output includes time series, model retention times, measured plate
    number, tailing factor, resolution to previous peak, integrated window
    area, accuracy labels, warnings, assumptions and mandatory disclaimer.
- No HPLC data was imported; all tests use synthetic fixtures explicitly
  marked "not scientific data".

## Tests and independent checks

- `tR = t0(1+k)` at multiple k values: relative error < `1e-9`.
- Generated Gaussian peaks: measured N recovers input N within 2% (test
  tolerance), tailing factor ~1 within 0.03, measured Rs matches half-height
  closed-form within 2%, plate/selectivity closed-form tested algebraically.
- EMG test: area conserved within 2%, tailing factor > 1.05.
- Peak area proportional to injected amount; integrated trapezoid area
  matches analytic area within 0.2%, doubling amount doubles area.
- Seeded noise bit-identical across repeated runs; changing seed changes
  samples.
- Overload produces warning + `Estimated`; out-of-range organic fraction
  returns explicit error.
- CLI binary test confirms valid JSON output and the required disclaimer.

## Not run / limits

- WASM runtime execution of the seed test: **NOT RUN** (no WASM test runner
  in this environment). `cargo check -p sim-core --target
  wasm32-unknown-unknown` passes.
- No visual UI exists for H1, so no screenshots/recording.
- Linear-range overload is warning-only; a nonlinear overload peak-shape
  model is not implemented (marked in warnings and design as research-level).
- UV absorbance/Beer–Lambert detector and detailed faults are H4 scope; H1
  uses the declared linear area response factor.
- Gradient elution is H2 scope and is not implemented.
- All parameters in H1 CLI scenarios are user-defined/synthetic; results are
  labelled `Estimated`, never `Measured`.
