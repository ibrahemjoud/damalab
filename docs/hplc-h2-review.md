# HPLC Milestone H2 Review — Gradient Elution with Dwell Volume

Status: implementation complete for review. H3 has not been started.

Date: 2026-12-31

Design basis: [`docs/hplc-design.md`](hplc-design.md) §4.3 (corrected formula)
and [`docs/hplc-source-audit.md`](hplc-source-audit.md).

## Implemented

- `sim_core::analytical::hplc::gradient`:
  - piecewise-linear `GradientProgram` with segment validation and declared
    LSS organic-fraction range checks;
  - `dwell_time_s = V_D / F`;
  - fundamental gradient migration equation using the corrected
    `tR - t0` upper limit;
  - numerical integration by composite Simpson panel refinement split at
    dwell and segment boundaries, with error estimate `|I_2n - I_n|/15`;
  - bisection root solve with bracket expansion, residual/iteration reporting;
  - closed-form linear-gradient LSS solution for the single-ramp case;
  - isocratic branch when the analyte elutes before the delayed gradient
    reaches the column.
- `sim-cli`:
  - TOML/JSON gradient scenario schema;
  - `damalab-cli hplc gradient <scenario.toml|scenario.json>` JSON output with
    per-analyte numerical tR, optional closed-form check, iterations,
    residual, tolerance, warnings, assumptions, accuracy and disclaimer.
- No dataset imported; all scenarios are synthetic/user-defined.

## Independent high-precision reference

`scripts/hplc_gradient_reference.py` uses Python `Decimal` with 60-digit
precision, independent composite Simpson integration and 90-step bisection
for the same fundamental equation, plus an independent closed-form formula.
It produced (2026-12-31):

| Case | Numeric Decimal tR (s) | Closed-form tR (s) |
| --- | ---: | ---: |
| linear with dwell | 61.463718838690866 | 61.463718838798646 |
| linear no dwell | 46.973411951419205 | 46.973411951533327 |
| isocratic before dwell | 41.622776601683793 | 41.622776601683793 |
| second linear case | 19.359178436312867 | 19.359178436312875 |

Rust tests assert numerical agreement within `1e-5 s` against the Decimal
reference, closed-form agreement within `1e-8 s`, and integral residual
`< 1e-8`. Convergence/error control is reported by the solver iterations and
`integration_tolerance = 1e-10`; the bisection time tolerance is `1e-9 s`.

## Tests

- `sim-core` gradient tests: linear with dwell, linear without dwell,
  isocratic-before-dwell branch, second linear case, out-of-range phi and
  invalid nonlinear segment rejection.
- `sim-cli` gradient tests: TOML simulation output with closed-form match,
  CLI binary JSON output, mandatory disclaimer and Estimated accuracy label.

## Known limits / NOT RUN

- WASM runtime execution: **NOT RUN** (no WASM runner); WASM compile check
  for `sim-core` is planned/verified separately in milestone checks.
- Visual UI: **NOT RUN**; H2 has no visual interface.
- The closed-form branch applies only to a single positive linear ramp and
  elution during that ramp; all other gradients use numerical integration.
- Flow is constant; viscosity/flow changes, temperature gradients, mixed-solvent
  pH shifts and peak-shape changes under gradient conditions are not modelled
  in H2 (later milestones).
- No gradient data imported; user-defined/synthetic parameter sets only.
