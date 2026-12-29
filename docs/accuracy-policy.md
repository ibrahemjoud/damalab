# Accuracy labeling policy (equilibrium results)

Status: implemented for equilibrium reports (CLI/GUI/library) and documented
2026-12-30. Raw source-record labels are not modified.

## Rule

1. **Raw source records keep their upstream labels.** Imported PHREEQC, NASA
   CEA, CHNOSZ and IAEA records remain `accuracy = unknown` where the upstream
   files do not state a per-record accuracy label or uncertainty. No
   per-record uncertainty is invented.
2. **Result-level labels are determined by the computation and validity
   checks, not by silently upgrading raw records:**
   - **Calculated** — the solver converged, all declared temperature,
     pressure, phase/gas and composition ranges are satisfied, ionic strength
     is at or below the activity-model warning threshold (0.5 mol/kg for the
     Davies models), the result is computed from approved evaluated imported
     source data, and the model/implementation has a checked reference
     comparison or documented validation for the tested scope (for example
     the PHREEQC 3.8.6-17100 M3/M4 comparisons and the phreeqc.dat calcite
     `log_k = -8.48` precipitation/balance check).
   - **Estimated** — the calculation is outside a declared validity/accuracy
     threshold (for example ionic strength above the Davies warning threshold,
     an extrapolated automatic temperature range, or an input/model explicitly
     labelled estimated, such as missing-enthalpy logK held constant in T) or
     is a heat estimate. Every heat figure remains separately labelled
     `estimated` and does not downgrade the equilibrium-state label.
   - **Unknown** — no evaluated/accuracy-bearing source basis exists for the
     result (for example a synthetic test fixture or an unverified source
     record with no checked reference basis), or required data are missing.
     It is never used as a synonym for "uncertainty was not propagated".
   - **Measured** is reserved for direct experimental observations and is not
     emitted by the equilibrium solver. **Scripted** is reserved for add-on
     rules.
3. **Weakest-link propagation applies to derived values.** An explicit
   `estimated` input/model cannot produce a `calculated` result; an `unknown`
   source basis cannot be promoted to `calculated`.
4. **Reports expose the result label, method, assumptions, residuals and
   source/licence provenance.** The equilibrium report prints the result-level
   `accuracy label`; heat reports print their separate `heat accuracy =
   estimated` label and enthalpy source note.

## Implementation mapping

`sim-data::prepare_equilibrium_pack` keeps the raw weakest record label in
`AqueousModel::accuracy` (so existing source-faithful provenance and tests do
not change) and computes a separate `result_accuracy_basis`:

- for generated packs with approved imported evaluated sources and no
  synthetic-fixture source, `unknown` raw records whose notes do not contain
  an `estimated` caveat are treated as evaluated-source `calculated` inputs;
  estimated notes remain `estimated`;
- synthetic fixtures keep `unknown`;
- `sim-core::equilibrium::solve_equilibrium` starts from the weakest of
  `result_accuracy_basis` and the activity-model accuracy, then downgrades to
  `estimated` if the ionic-strength warning threshold is exceeded;
- heat accuracy remains independently `estimated`.

## Before/after examples (2026-12-30)

All four cases are inside the declared 298.15 K / 1 bar model ranges, converge,
and have ionic strength well below 0.5 mol/kg; each has approved evaluated
imported sources and a checked reference/property validation.

| Case | Pack | Key result | Accuracy before | Accuracy after | Validation basis |
| --- | --- | --- | --- | --- | --- |
| 0.001 mol NaOH + 0.001 mol HCl | M3 `damalab-m3-aqueous-davies-25c` | pH 6.9975 (neutralization; heat -56.353 J separately `estimated`) | `unknown` | `calculated` | PHREEQC water/HCl/NaOH cross-check (`docs/m3-equilibrium-review.md`), element/charge balance, neutralization properties |
| 0.1 mol acetic acid + 0.05 mol NaOH (and 0.1 mol acetic acid alone pH 2.8816) | M3 `damalab-m3-aqueous-davies-25c` | pH 4.6722 (NaOH case); 2.8816 (acid alone) | `unknown` | `calculated` | CHNOSZ OBIGT evaluated constants + PHREEQC acetic-acid cross-check (PHREEQC 2.8810 vs DamaLab 2.8816; within 0.001 pH) |
| 0.001 mol AgNO3 + 0.001 mol NaCl | M4 `damalab-m4-agcl-davies-25c` | AgCl(s) 9.8584e-4 mol, SI 0 | `unknown` | `calculated` | PHREEQC 3.8.6-17100 reference AgCl 9.858414e-4 mol (difference ~0.0002%) |
| 0.001 mol CaCl2 + 0.001 mol Na2CO3 | M6 `damalab-m6-lab-aqueous-davies-25c` | calcite precipitates; log10(a_Ca a_CO3) = -8.48, SI 0 | `unknown` | `calculated` | `phreeqc.dat` calcite `log_k = -8.48`, independent saturation-index/charge/element balance check |

Outside-validity check: 0.6 mol HCl (ionic strength above the 0.5 mol/kg
Davies warning threshold) reports `estimated` (previously `unknown`).
Synthetic fixtures (source origin `synthetic_fixture`) still report `unknown`
because they have no evaluated source basis.

### Ionic-strength boundary examples (M3 pack, NaCl additions)

The solver compares ionic strength to the activity warning threshold with a
`1e-6 mol/kg` numerical tolerance so nominal boundary solutions are not
downgraded by tiny water autoionization contributions (`H+`/`OH-`).

| Nominal NaCl (mol/kg) | Computed ionic strength (mol/kg) | Warning emitted | Accuracy label |
| ---: | ---: | --- | --- |
| 0.45 | 4.500001e-1 | no | `calculated` |
| 0.50 | 5.000001e-1 | no | `calculated` |
| 0.60 | 6.000001e-1 | yes | `estimated` |
