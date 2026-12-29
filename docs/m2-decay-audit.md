# M2 IAEA decay audit

Exhaustive check of the decay adapter and Bateman solver over every IAEA
`ground_states` nuclide in
`data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`.

## Method

- Command (release build):
  `damalab-cli decay-audit --database data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`
- Every one of the 3,386 IAEA ground-state nuclides is used as the initial
  nuclide (`1.0e6` atoms) and its reachable decay network is built with
  `IaeaGroundStateDataset::build_decay_network`.
- Networks that build are solved at four fixed spans: **1 µs, 1 s, 1 year,
  1e10 years** (solver unit seconds; 1 year = 31,557,600 s Julian year).
- Build failures happen before solving and therefore block all four spans;
  they are listed once as `stage=build_decay_network | span=build`.
- All solve errors are collected per span without short-circuiting; no error
  is truncated or omitted.
- Audit runtime was about 152 s in release mode.

## Summary

| Item | Value |
| --- | ---: |
| Total IAEA ground-state nuclides | 3,386 |
| Nuclides built and solved at all four spans | 2,266 |
| Nuclides failing network build | 1,120 |
| Build failures (block all four spans) | 1,120 |
| Solve attempts | 9,064 |
| Solve failures | 0 |
| Nuclides with warnings | 2,030 |
| Warning entries across built networks | 6,439 |

## Results by time span

| Span | Solve attempts | Solve failures | Errors at span |
| --- | ---: | ---: | --- |
| 1 µs | 2,266 | 0 | none |
| 1 s | 2,266 | 0 | none |
| 1 year | 2,266 | 0 | none |
| 1e10 years | 2,266 | 0 | none |

All 1,120 build failures happen in the IAEA adapter/build stage, not in the
numerical solver; every solve attempt at every span succeeds.

## Build-failure root causes

Error-entry counts (one starting nuclide can inherit the same bad reachable
nuclide):

- 774: source decay mode has no branching percentage
- 226: unstable source nuclide has no half-life in seconds
- 62: source marks a nuclide stable but lists decay modes
- 40: unstable source nuclide has no decay modes
- 18: source has no positive branching percentages

These are source-data gaps/anomalies preserved from the imported IAEA
snapshot; the adapter reports them explicitly rather than inventing values.
Branch-sum behavior verified in the audit: source sums above 100% emit
explicit warnings and are normalized for the stochastic solver; sums below
100% emit warnings and route the unlisted fraction to the explicit sink.

## Commonly used nuclides

The eight listed commonly used nuclides were checked against the 1,120 build
failures and separately built/solved at all four audit spans:

**0 of the 1,120 build failures affect Co-60, Cs-137, I-131,
U-235, U-238, Ra-226, Pu-239 or Am-241.** All eight build and solve at all
four spans (also covered by `commonly_used_nuclides_build_and_solve_at_all_audit_spans`).

| Nuclide | Build failure | Solve failures |
| --- | --- | ---: |
| Co-60 | no | 0 |
| Cs-137 | no | 0 |
| I-131 | no | 0 |
| U-235 | no | 0 |
| U-238 | no | 0 |
| Ra-226 | no | 0 |
| Pu-239 | no | 0 |
| Am-241 | no | 0 |

## Proposal for missing branch data (not implemented; owner approval required)

792 of the 1,120 build failures are branch-data gaps where the half-life is
known: 774 rows name a decay mode but omit its branching percentage, and 18
rows name only modes with zero percentages (no positive branching). DamaLab
currently refuses to build any reachable network containing such a row; it
does not assume 100% or split the missing percentage evenly. Proposed
conservative handling for owner approval:

1. Preserve the source record unchanged and keep the strict error available as
   the default or selectable policy.
2. Add an explicit **unknown-branch sink** distinct from the physical
   unmodelled sink. When a nuclide has a known half-life and source-stated
   branch percentages whose sum is at most 100%, preserve the stated branches
   and route the unexplained fraction to the unknown-branch sink. Do not route
   it to a guessed daughter; if no percentage is stated, or all stated
   percentages are zero, route all decay of that nuclide to the
   unknown-branch sink.
3. Emit a per-nuclide warning and keep derived accuracy `unknown`; route heat
   associated with the unknown fraction to unaccounted activity.
4. Keep missing half-life, missing decay modes and stable-with-modes conflicts
   as explicit unsolvable `Unknown` boundaries/errors, because no decay rate or
   valid branch set can be justified (328 error entries here).
5. Label any CLI/UI result downstream of an unknown-branch boundary as partial
   with `accuracy = unknown` and list the affected nuclides.

This would remove the 792 branch-data build failures without inventing branch
splits; the other source gaps would still require source correction or an
explicit `Unknown` result.

## Complete error list (all 1,120 entries)

<details>
<summary>Complete error list from the audit output</summary>

```text
DamaLab IAEA decay audit
database_pack: iaea-livechart-ground-states-2023-10-18-ground_states-csv
source: Imported dataset iaea-livechart-ground-states-2023-10-18 | dataset_id=iaea-livechart-ground-states-2023-10-18 | version=IAEA LiveChart Data Download API (v1), fields=ground_states&nuclides=all; extraction_date 2023-10-18; retrieved 2026-12-28 | licence=IAEA Terms of Use (NUCLEUS)
method: every IAEA ground-state nuclide is built into its reachable decay network and solved at four fixed time spans with the same solver used by the CLI/UI
time_spans: 1 µs, 1 s, 1 year, 1e10 years
nuclides_total: 3386
nuclides_passed: 2266
nuclides_failed: 1120
build_failures: 1120
solve_attempts: 9064
solve_failures: 0
span: 1 µs | solve_attempts=2266 | solve_failures=0
span: 1 s | solve_attempts=2266 | solve_failures=0
span: 1 year | solve_attempts=2266 | solve_failures=0
span: 1e10 years | solve_attempts=2266 | solve_failures=0
nuclides_with_warnings: 2030 | warning_entries: 6439
errors (1120):
  - n-4 | stage=build_decay_network | span=build | unstable nuclide `n-4` has no decay modes in IAEA data
  - n-6 | stage=build_decay_network | span=build | unstable nuclide `n-6` has no half-life in seconds in IAEA data
  - H-4 | stage=build_decay_network | span=build | unstable nuclide `H-4` has no half-life in seconds in IAEA data
  - H-6 | stage=build_decay_network | span=build | unstable nuclide `H-6` has no decay modes in IAEA data
  - H-7 | stage=build_decay_network | span=build | unstable nuclide `H-7` has no decay modes in IAEA data
  - He-5 | stage=build_decay_network | span=build | nuclide `He-5` mode `N` has no branching percentage in IAEA data
  - He-7 | stage=build_decay_network | span=build | nuclide `He-7` mode `N` has no branching percentage in IAEA data
  - He-9 | stage=build_decay_network | span=build | unstable nuclide `He-9` has no half-life in seconds in IAEA data
  - He-10 | stage=build_decay_network | span=build | unstable nuclide `He-9` has no half-life in seconds in IAEA data
  - Li-4 | stage=build_decay_network | span=build | unstable nuclide `Li-4` has no half-life in seconds in IAEA data
  - Li-5 | stage=build_decay_network | span=build | nuclide `Li-5` mode `P` has no branching percentage in IAEA data
  - Li-10 | stage=build_decay_network | span=build | unstable nuclide `Li-10` has no half-life in seconds in IAEA data
  - Li-11 | stage=build_decay_network | span=build | nuclide `Li-11` mode `B-N` has no branching percentage in IAEA data
  - Li-12 | stage=build_decay_network | span=build | unstable nuclide `Li-12` has no half-life in seconds in IAEA data
  - Be-13 | stage=build_decay_network | span=build | nuclide `Be-13` mode `N` has no branching percentage in IAEA data
  - B-18 | stage=build_decay_network | span=build | unstable nuclide `B-18` has no half-life in seconds in IAEA data
  - C-9 | stage=build_decay_network | span=build | nuclide `Li-5` mode `P` has no branching percentage in IAEA data
  - N-10 | stage=build_decay_network | span=build | nuclide `Li-5` mode `P` has no branching percentage in IAEA data
  - N-24 | stage=build_decay_network | span=build | nuclide `N-24` mode `N` has no branching percentage in IAEA data
  - O-11 | stage=build_decay_network | span=build | nuclide `Li-5` mode `P` has no branching percentage in IAEA data
  - O-25 | stage=build_decay_network | span=build | unstable nuclide `O-25` has no half-life in seconds in IAEA data
  - F-13 | stage=build_decay_network | span=build | unstable nuclide `F-13` has no decay modes in IAEA data
  - F-14 | stage=build_decay_network | span=build | unstable nuclide `F-14` has no decay modes in IAEA data
  - F-30 | stage=build_decay_network | span=build | unstable nuclide `F-30` has no half-life in seconds in IAEA data
  - F-31 | stage=build_decay_network | span=build | unstable nuclide `F-31` has no half-life in seconds in IAEA data
  - Ne-31 | stage=build_decay_network | span=build | nuclide `Ne-31` mode `B-2N` has no branching percentage in IAEA data
  - Ne-32 | stage=build_decay_network | span=build | nuclide `Ne-32` mode `B-N` has no branching percentage in IAEA data
  - Ne-33 | stage=build_decay_network | span=build | nuclide `Ne-33` mode `N` has no branching percentage in IAEA data
  - Ne-34 | stage=build_decay_network | span=build | nuclide `Ne-34` mode `B-` has no branching percentage in IAEA data
  - Na-17 | stage=build_decay_network | span=build | unstable nuclide `Na-17` has no half-life in seconds in IAEA data
  - Na-34 | stage=build_decay_network | span=build | nuclide `Mg-34` mode `B-N` has no branching percentage in IAEA data
  - Na-35 | stage=build_decay_network | span=build | nuclide `Na-35` mode `B-5N` has no branching percentage in IAEA data
  - Na-36 | stage=build_decay_network | span=build | nuclide `Na-36` mode `N` has no branching percentage in IAEA data
  - Na-37 | stage=build_decay_network | span=build | nuclide `Na-37` mode `B-` has no branching percentage in IAEA data
  - Mg-34 | stage=build_decay_network | span=build | nuclide `Mg-34` mode `B-N` has no branching percentage in IAEA data
  - Mg-35 | stage=build_decay_network | span=build | nuclide `Mg-35` mode `B-3N` has no branching percentage in IAEA data
  - Mg-36 | stage=build_decay_network | span=build | nuclide `Mg-36` mode `B-N` has no branching percentage in IAEA data
  - Mg-37 | stage=build_decay_network | span=build | nuclide `Mg-37` mode `N` has no branching percentage in IAEA data
  - Mg-38 | stage=build_decay_network | span=build | unstable nuclide `Mg-38` has no half-life in seconds in IAEA data
  - Mg-39 | stage=build_decay_network | span=build | nuclide `Mg-39` mode `N` has no branching percentage in IAEA data
  - Mg-40 | stage=build_decay_network | span=build | unstable nuclide `Mg-40` has no half-life in seconds in IAEA data
  - Al-21 | stage=build_decay_network | span=build | nuclide `Al-21` mode `P` has no branching percentage in IAEA data
  - Al-37 | stage=build_decay_network | span=build | nuclide `Al-37` mode `B-N` has no branching percentage in IAEA data
  - Al-38 | stage=build_decay_network | span=build | nuclide `Al-38` mode `B-N` has no branching percentage in IAEA data
  - Al-39 | stage=build_decay_network | span=build | nuclide `Al-39` mode `B-2N` has no branching percentage in IAEA data
  - Al-40 | stage=build_decay_network | span=build | nuclide `Al-40` mode `B-2N` has no branching percentage in IAEA data
  - Al-41 | stage=build_decay_network | span=build | unstable nuclide `Al-41` has no half-life in seconds in IAEA data
  - Al-42 | stage=build_decay_network | span=build | nuclide `Al-42` mode `B-` has no branching percentage in IAEA data
  - Al-43 | stage=build_decay_network | span=build | nuclide `Al-43` mode `B-` has no branching percentage in IAEA data
  - Si-37 | stage=build_decay_network | span=build | nuclide `Si-37` mode `B-2N` has no branching percentage in IAEA data
  - Si-39 | stage=build_decay_network | span=build | nuclide `Si-39` mode `B-2N` has no branching percentage in IAEA data
  - Si-40 | stage=build_decay_network | span=build | nuclide `Si-40` mode `B-2N` has no branching percentage in IAEA data
  - Si-41 | stage=build_decay_network | span=build | nuclide `S-41` mode `B-N` has no branching percentage in IAEA data
  - Si-42 | stage=build_decay_network | span=build | nuclide `Si-42` mode `B-N` has no branching percentage in IAEA data
  - Si-43 | stage=build_decay_network | span=build | nuclide `Si-43` mode `B-` has no branching percentage in IAEA data
  - Si-44 | stage=build_decay_network | span=build | nuclide `Si-44` mode `B-N` has no branching percentage in IAEA data
  - P-40 | stage=build_decay_network | span=build | nuclide `P-40` mode `B-2N` has no branching percentage in IAEA data
  - P-41 | stage=build_decay_network | span=build | nuclide `S-41` mode `B-N` has no branching percentage in IAEA data
  - P-42 | stage=build_decay_network | span=build | nuclide `P-42` mode `B-2N` has no branching percentage in IAEA data
  - P-43 | stage=build_decay_network | span=build | nuclide `P-43` mode `B-2N` has no branching percentage in IAEA data
  - P-44 | stage=build_decay_network | span=build | nuclide `P-44` mode `B-` has no branching percentage in IAEA data
  - P-45 | stage=build_decay_network | span=build | nuclide `P-45` mode `B-` has no branching percentage in IAEA data
  - P-46 | stage=build_decay_network | span=build | unstable nuclide `P-46` has no half-life in seconds in IAEA data
  - S-26 | stage=build_decay_network | span=build | nuclide `S-26` mode `P` has no branching percentage in IAEA data
  - S-41 | stage=build_decay_network | span=build | nuclide `S-41` mode `B-N` has no branching percentage in IAEA data
  - S-48 | stage=build_decay_network | span=build | unstable nuclide `S-48` has no half-life in seconds in IAEA data
  - Cl-30 | stage=build_decay_network | span=build | nuclide `Cl-30` mode `P` has no branching percentage in IAEA data
  - Cl-48 | stage=build_decay_network | span=build | unstable nuclide `Cl-48` has no half-life in seconds in IAEA data
  - Cl-49 | stage=build_decay_network | span=build | nuclide `Cl-49` mode `B-` has no branching percentage in IAEA data
  - Cl-50 | stage=build_decay_network | span=build | unstable nuclide `Cl-50` has no half-life in seconds in IAEA data
  - Cl-51 | stage=build_decay_network | span=build | unstable nuclide `Cl-51` has no half-life in seconds in IAEA data
  - Cl-52 | stage=build_decay_network | span=build | unstable nuclide `Cl-52` has no half-life in seconds in IAEA data
  - Ar-50 | stage=build_decay_network | span=build | nuclide `Ar-50` mode `B-2N` has no branching percentage in IAEA data
  - Ar-51 | stage=build_decay_network | span=build | unstable nuclide `Ar-51` has no half-life in seconds in IAEA data
  - Ar-52 | stage=build_decay_network | span=build | unstable nuclide `Ar-52` has no half-life in seconds in IAEA data
  - Ar-53 | stage=build_decay_network | span=build | nuclide `Ar-53` mode `B-2N` has no branching percentage in IAEA data
  - K-33 | stage=build_decay_network | span=build | nuclide `K-33` mode `P` has no branching percentage in IAEA data
  - K-34 | stage=build_decay_network | span=build | nuclide `K-34` mode `P` has no branching percentage in IAEA data
  - K-50 | stage=build_decay_network | span=build | nuclide `K-50` mode `B-2N` has no branching percentage in IAEA data
  - K-51 | stage=build_decay_network | span=build | nuclide `Ca-51` mode `B-N` has no branching percentage in IAEA data
  - K-52 | stage=build_decay_network | span=build | nuclide `Ca-52` mode `B-N` has no branching percentage in IAEA data
  - K-53 | stage=build_decay_network | span=build | nuclide `Ca-52` mode `B-N` has no branching percentage in IAEA data
  - K-54 | stage=build_decay_network | span=build | nuclide `K-54` mode `B-2N` has no branching percentage in IAEA data
  - K-55 | stage=build_decay_network | span=build | unstable nuclide `K-55` has no half-life in seconds in IAEA data
  - K-56 | stage=build_decay_network | span=build | unstable nuclide `K-56` has no half-life in seconds in IAEA data
  - Ca-34 | stage=build_decay_network | span=build | nuclide `Ca-34` mode `P` has no branching percentage in IAEA data
  - Ca-51 | stage=build_decay_network | span=build | nuclide `Ca-51` mode `B-N` has no branching percentage in IAEA data
  - Ca-52 | stage=build_decay_network | span=build | nuclide `Ca-52` mode `B-N` has no branching percentage in IAEA data
  - Ca-53 | stage=build_decay_network | span=build | nuclide `Sc-53` mode `B-N` has no branching percentage in IAEA data
  - Ca-54 | stage=build_decay_network | span=build | nuclide `Ca-54` mode `B-2N` has no branching percentage in IAEA data
  - Ca-55 | stage=build_decay_network | span=build | nuclide `Ca-55` mode `B-2N` has no branching percentage in IAEA data
  - Ca-56 | stage=build_decay_network | span=build | nuclide `Ca-56` mode `B-N` has no branching percentage in IAEA data
  - Ca-57 | stage=build_decay_network | span=build | nuclide `Ca-57` mode `B-2N` has no branching percentage in IAEA data
  - Ca-58 | stage=build_decay_network | span=build | nuclide `Ca-58` mode `B-N` has no branching percentage in IAEA data
  - Sc-38 | stage=build_decay_network | span=build | unstable nuclide `Sc-38` has no half-life in seconds in IAEA data
  - Sc-51 | stage=build_decay_network | span=build | nuclide `Sc-51` mode `B-N` has no branching percentage in IAEA data
  - Sc-53 | stage=build_decay_network | span=build | nuclide `Sc-53` mode `B-N` has no branching percentage in IAEA data
  - Sc-56 | stage=build_decay_network | span=build | nuclide `Sc-56` mode `B-N` has no branching percentage in IAEA data
  - Sc-57 | stage=build_decay_network | span=build | nuclide `Sc-57` mode `B-2N` has no branching percentage in IAEA data
  - Sc-58 | stage=build_decay_network | span=build | nuclide `Sc-58` mode `B-N` has no branching percentage in IAEA data
  - Sc-59 | stage=build_decay_network | span=build | unstable nuclide `Sc-59` has no half-life in seconds in IAEA data
  - Sc-61 | stage=build_decay_network | span=build | unstable nuclide `Sc-61` has no half-life in seconds in IAEA data
  - Ti-38 | stage=build_decay_network | span=build | nuclide `Ti-38` mode `2P` has no branching percentage in IAEA data
  - Ti-43 | stage=build_decay_network | span=build | nuclide `Ti-43` mode `ECP` has no branching percentage in IAEA data
  - Ti-56 | stage=build_decay_network | span=build | nuclide `Ti-56` mode `B-N` has no branching percentage in IAEA data
  - Ti-57 | stage=build_decay_network | span=build | nuclide `Ti-57` mode `B-N` has no branching percentage in IAEA data
  - Ti-58 | stage=build_decay_network | span=build | nuclide `Ti-58` mode `B-N` has no branching percentage in IAEA data
  - Ti-60 | stage=build_decay_network | span=build | nuclide `Ti-60` mode `B-N` has no branching percentage in IAEA data
  - Ti-61 | stage=build_decay_network | span=build | nuclide `Ti-61` mode `B-2N` has no branching percentage in IAEA data
  - Ti-62 | stage=build_decay_network | span=build | nuclide `Ti-62` mode `B-` has no branching percentage in IAEA data
  - Ti-63 | stage=build_decay_network | span=build | nuclide `Ti-63` mode `B-N` has no branching percentage in IAEA data
  - Ti-64 | stage=build_decay_network | span=build | unstable nuclide `Ti-64` has no half-life in seconds in IAEA data
  - V-42 | stage=build_decay_network | span=build | nuclide `V-42` mode `P` has no branching percentage in IAEA data
  - V-43 | stage=build_decay_network | span=build | nuclide `V-43` mode `ECP` has no branching percentage in IAEA data
  - V-44 | stage=build_decay_network | span=build | nuclide `V-44` mode `ECA` has no branching percentage in IAEA data
  - V-50 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - V-56 | stage=build_decay_network | span=build | nuclide `V-56` mode `B-N` has no branching percentage in IAEA data
  - V-57 | stage=build_decay_network | span=build | nuclide `V-57` mode `B-N` has no branching percentage in IAEA data
  - V-58 | stage=build_decay_network | span=build | nuclide `V-58` mode `B-N` has no branching percentage in IAEA data
  - V-60 | stage=build_decay_network | span=build | nuclide `V-60` mode `B-2N` has no branching percentage in IAEA data
  - V-61 | stage=build_decay_network | span=build | nuclide `V-61` mode `B-2N` has no branching percentage in IAEA data
  - V-62 | stage=build_decay_network | span=build | nuclide `V-62` mode `B-N` has no branching percentage in IAEA data
  - V-63 | stage=build_decay_network | span=build | nuclide `Cr-63` mode `B-N` has no branching percentage in IAEA data
  - V-64 | stage=build_decay_network | span=build | nuclide `V-64` mode `B-N` has no branching percentage in IAEA data
  - V-65 | stage=build_decay_network | span=build | nuclide `V-65` mode `B-N` has no branching percentage in IAEA data
  - V-66 | stage=build_decay_network | span=build | nuclide `V-66` mode `B-` has no branching percentage in IAEA data
  - V-67 | stage=build_decay_network | span=build | nuclide `V-67` mode `B-` has no branching percentage in IAEA data
  - Cr-42 | stage=build_decay_network | span=build | nuclide `V-42` mode `P` has no branching percentage in IAEA data
  - Cr-43 | stage=build_decay_network | span=build | nuclide `V-43` mode `ECP` has no branching percentage in IAEA data
  - Cr-44 | stage=build_decay_network | span=build | nuclide `V-44` mode `ECA` has no branching percentage in IAEA data
  - Cr-50 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - Cr-60 | stage=build_decay_network | span=build | nuclide `Cr-60` mode `B-N` has no branching percentage in IAEA data
  - Cr-61 | stage=build_decay_network | span=build | nuclide `Cr-61` mode `B-N` has no branching percentage in IAEA data
  - Cr-62 | stage=build_decay_network | span=build | nuclide `Cr-62` mode `B-N` has no branching percentage in IAEA data
  - Cr-63 | stage=build_decay_network | span=build | nuclide `Cr-63` mode `B-N` has no branching percentage in IAEA data
  - Cr-64 | stage=build_decay_network | span=build | nuclide `Cr-64` mode `B-N` has no branching percentage in IAEA data
  - Cr-67 | stage=build_decay_network | span=build | unstable nuclide `Cr-67` has no half-life in seconds in IAEA data
  - Cr-69 | stage=build_decay_network | span=build | nuclide `Cr-69` mode `B-` has no branching percentage in IAEA data
  - Cr-70 | stage=build_decay_network | span=build | nuclide `Cr-70` mode `B-` has no branching percentage in IAEA data
  - Mn-44 | stage=build_decay_network | span=build | nuclide `Mn-44` mode `EC` has no branching percentage in IAEA data
  - Mn-45 | stage=build_decay_network | span=build | unstable nuclide `Mn-45` has no half-life in seconds in IAEA data
  - Mn-50 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - Mn-62 | stage=build_decay_network | span=build | nuclide `Mn-62` mode `B-N` has no branching percentage in IAEA data
  - Mn-63 | stage=build_decay_network | span=build | nuclide `Mn-63` mode `B-N` has no branching percentage in IAEA data
  - Mn-67 | stage=build_decay_network | span=build | nuclide `Mn-67` mode `B-N` has no branching percentage in IAEA data
  - Mn-69 | stage=build_decay_network | span=build | nuclide `Ni-69` mode `B-N` has no branching percentage in IAEA data
  - Mn-70 | stage=build_decay_network | span=build | nuclide `Fe-70` mode `B-N` has no branching percentage in IAEA data
  - Mn-72 | stage=build_decay_network | span=build | nuclide `Mn-72` mode `B-` has no branching percentage in IAEA data
  - Mn-73 | stage=build_decay_network | span=build | unstable nuclide `Mn-73` has no half-life in seconds in IAEA data
  - Fe-45 | stage=build_decay_network | span=build | unstable nuclide `Mn-45` has no half-life in seconds in IAEA data
  - Fe-47 | stage=build_decay_network | span=build | nuclide `Fe-47` mode `EC2P` has no branching percentage in IAEA data
  - Fe-50 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - Fe-69 | stage=build_decay_network | span=build | nuclide `Ni-69` mode `B-N` has no branching percentage in IAEA data
  - Fe-70 | stage=build_decay_network | span=build | nuclide `Fe-70` mode `B-N` has no branching percentage in IAEA data
  - Fe-71 | stage=build_decay_network | span=build | nuclide `Fe-71` mode `B-2N` has no branching percentage in IAEA data
  - Fe-72 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Fe-73 | stage=build_decay_network | span=build | nuclide `Fe-73` mode `B-N` has no branching percentage in IAEA data
  - Fe-74 | stage=build_decay_network | span=build | nuclide `Fe-74` mode `B-2N` has no branching percentage in IAEA data
  - Fe-75 | stage=build_decay_network | span=build | nuclide `Fe-75` mode `B-` has no branching percentage in IAEA data
  - Fe-76 | stage=build_decay_network | span=build | unstable nuclide `Fe-76` has no half-life in seconds in IAEA data
  - Co-48 | stage=build_decay_network | span=build | unstable nuclide `Co-48` has no half-life in seconds in IAEA data
  - Co-50 | stage=build_decay_network | span=build | nuclide `Co-50` mode `EC2P` has no branching percentage in IAEA data
  - Co-51 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - Co-52 | stage=build_decay_network | span=build | nuclide `Co-52` mode `B+P` has no branching percentage in IAEA data
  - Co-69 | stage=build_decay_network | span=build | nuclide `Ni-69` mode `B-N` has no branching percentage in IAEA data
  - Co-70 | stage=build_decay_network | span=build | nuclide `Co-70` mode `B-N` has no branching percentage in IAEA data
  - Co-71 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Co-73 | stage=build_decay_network | span=build | nuclide `Co-73` mode `B-2N` has no branching percentage in IAEA data
  - Co-74 | stage=build_decay_network | span=build | nuclide `Co-74` mode `B-2N` has no branching percentage in IAEA data
  - Co-75 | stage=build_decay_network | span=build | nuclide `Co-75` mode `B-2N` has no branching percentage in IAEA data
  - Co-76 | stage=build_decay_network | span=build | nuclide `Co-76` mode `B-2N` has no branching percentage in IAEA data
  - Co-77 | stage=build_decay_network | span=build | nuclide `Co-77` mode `B-N` has no branching percentage in IAEA data
  - Co-78 | stage=build_decay_network | span=build | unstable nuclide `Co-78` has no half-life in seconds in IAEA data
  - Ni-48 | stage=build_decay_network | span=build | nuclide `Fe-47` mode `EC2P` has no branching percentage in IAEA data
  - Ni-50 | stage=build_decay_network | span=build | nuclide `Co-50` mode `EC2P` has no branching percentage in IAEA data
  - Ni-51 | stage=build_decay_network | span=build | nuclide `Cr-50` mode `2EC` has no branching percentage in IAEA data
  - Ni-52 | stage=build_decay_network | span=build | nuclide `Co-52` mode `B+P` has no branching percentage in IAEA data
  - Ni-69 | stage=build_decay_network | span=build | nuclide `Ni-69` mode `B-N` has no branching percentage in IAEA data
  - Ni-70 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Ni-73 | stage=build_decay_network | span=build | nuclide `Ni-73` mode `B-N` has no branching percentage in IAEA data
  - Ni-74 | stage=build_decay_network | span=build | nuclide `Ni-74` mode `B-N` has no branching percentage in IAEA data
  - Ni-76 | stage=build_decay_network | span=build | nuclide `Ni-76` mode `B-N` has no branching percentage in IAEA data
  - Ni-77 | stage=build_decay_network | span=build | nuclide `Ni-77` mode `B-2N` has no branching percentage in IAEA data
  - Ni-78 | stage=build_decay_network | span=build | nuclide `Ni-78` mode `B-N` has no branching percentage in IAEA data
  - Ni-79 | stage=build_decay_network | span=build | nuclide `Ni-79` mode `B-N` has no branching percentage in IAEA data
  - Ni-80 | stage=build_decay_network | span=build | nuclide `Ni-80` mode `B-N` has no branching percentage in IAEA data
  - Ni-81 | stage=build_decay_network | span=build | unstable nuclide `Ni-81` has no half-life in seconds in IAEA data
  - Ni-82 | stage=build_decay_network | span=build | unstable nuclide `Ni-82` has no half-life in seconds in IAEA data
  - Cu-53 | stage=build_decay_network | span=build | nuclide `Cu-53` mode `P` has no branching percentage in IAEA data
  - Cu-54 | stage=build_decay_network | span=build | nuclide `Cu-54` mode `P` has no branching percentage in IAEA data
  - Cu-55 | stage=build_decay_network | span=build | nuclide `Cu-55` mode `ECP` has no branching percentage in IAEA data
  - Cu-70 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Cu-73 | stage=build_decay_network | span=build | nuclide `Cu-73` mode `B-N` has no branching percentage in IAEA data
  - Cu-79 | stage=build_decay_network | span=build | nuclide `Cu-79` mode `B-2N` has no branching percentage in IAEA data
  - Cu-80 | stage=build_decay_network | span=build | nuclide `Cu-80` mode `B-2N` has no branching percentage in IAEA data
  - Cu-81 | stage=build_decay_network | span=build | nuclide `Cu-81` mode `B-2N` has no branching percentage in IAEA data
  - Cu-82 | stage=build_decay_network | span=build | nuclide `Cu-82` mode `B-2N` has no branching percentage in IAEA data
  - Cu-83 | stage=build_decay_network | span=build | unstable nuclide `Cu-83` has no half-life in seconds in IAEA data
  - Zn-54 | stage=build_decay_network | span=build | nuclide `Co-52` mode `B+P` has no branching percentage in IAEA data
  - Zn-55 | stage=build_decay_network | span=build | nuclide `Cu-55` mode `ECP` has no branching percentage in IAEA data
  - Zn-70 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Zn-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Zn-81 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Zn-82 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Zn-83 | stage=build_decay_network | span=build | nuclide `Zn-83` mode `B-N` has no branching percentage in IAEA data
  - Zn-84 | stage=build_decay_network | span=build | nuclide `Zn-84` mode `B-3N` has no branching percentage in IAEA data
  - Zn-85 | stage=build_decay_network | span=build | nuclide `Zn-85` mode `B-2N` has no branching percentage in IAEA data
  - Ga-59 | stage=build_decay_network | span=build | nuclide `Ga-59` mode `P` has no branching percentage in IAEA data
  - Ga-62 | stage=build_decay_network | span=build | nuclide `Ga-62` mode `ECP` has no branching percentage in IAEA data
  - Ga-70 | stage=build_decay_network | span=build | nuclide `Zn-70` mode `2B-` has no branching percentage in IAEA data
  - Ga-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Ga-81 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Ga-83 | stage=build_decay_network | span=build | nuclide `Ge-83` mode `B-N` has no branching percentage in IAEA data
  - Ga-84 | stage=build_decay_network | span=build | nuclide `Ge-83` mode `B-N` has no branching percentage in IAEA data
  - Ga-85 | stage=build_decay_network | span=build | nuclide `Ge-85` mode `B-2N` has no branching percentage in IAEA data
  - Ga-86 | stage=build_decay_network | span=build | nuclide `Ge-85` mode `B-2N` has no branching percentage in IAEA data
  - Ga-87 | stage=build_decay_network | span=build | nuclide `Ga-87` mode `B-N` has no branching percentage in IAEA data
  - Ge-59 | stage=build_decay_network | span=build | nuclide `Ge-59` mode `EC+B+` has no branching percentage in IAEA data
  - Ge-60 | stage=build_decay_network | span=build | nuclide `Ge-60` mode `EC+B+` has no branching percentage in IAEA data
  - Ge-62 | stage=build_decay_network | span=build | nuclide `Ge-62` mode `ECP` has no branching percentage in IAEA data
  - Ge-64 | stage=build_decay_network | span=build | nuclide `Ge-64` mode `ECP` has no branching percentage in IAEA data
  - Ge-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Ge-83 | stage=build_decay_network | span=build | nuclide `Ge-83` mode `B-N` has no branching percentage in IAEA data
  - Ge-85 | stage=build_decay_network | span=build | nuclide `Ge-85` mode `B-2N` has no branching percentage in IAEA data
  - Ge-86 | stage=build_decay_network | span=build | nuclide `As-86` mode `B-2N` has no branching percentage in IAEA data
  - Ge-87 | stage=build_decay_network | span=build | nuclide `Ge-87` mode `B-N` has no branching percentage in IAEA data
  - Ge-88 | stage=build_decay_network | span=build | nuclide `Ge-88` mode `B-` has no branching percentage in IAEA data
  - Ge-89 | stage=build_decay_network | span=build | unstable nuclide `Ge-89` has no half-life in seconds in IAEA data
  - Ge-90 | stage=build_decay_network | span=build | unstable nuclide `Ge-90` has no half-life in seconds in IAEA data
  - As-63 | stage=build_decay_network | span=build | nuclide `As-63` mode `P` has no branching percentage in IAEA data
  - As-64 | stage=build_decay_network | span=build | nuclide `As-64` mode `ECP` has no branching percentage in IAEA data
  - As-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - As-86 | stage=build_decay_network | span=build | nuclide `As-86` mode `B-2N` has no branching percentage in IAEA data
  - As-88 | stage=build_decay_network | span=build | nuclide `As-88` mode `B-N` has no branching percentage in IAEA data
  - As-89 | stage=build_decay_network | span=build | unstable nuclide `As-89` has no half-life in seconds in IAEA data
  - As-90 | stage=build_decay_network | span=build | unstable nuclide `As-90` has no half-life in seconds in IAEA data
  - As-91 | stage=build_decay_network | span=build | unstable nuclide `As-91` has no half-life in seconds in IAEA data
  - As-92 | stage=build_decay_network | span=build | unstable nuclide `As-92` has no half-life in seconds in IAEA data
  - Se-63 | stage=build_decay_network | span=build | nuclide `As-63` mode `P` has no branching percentage in IAEA data
  - Se-64 | stage=build_decay_network | span=build | unstable nuclide `Se-64` has no half-life in seconds in IAEA data
  - Se-65 | stage=build_decay_network | span=build | nuclide `Ge-64` mode `ECP` has no branching percentage in IAEA data
  - Se-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Se-90 | stage=build_decay_network | span=build | nuclide `Se-90` mode `B-N` has no branching percentage in IAEA data
  - Se-92 | stage=build_decay_network | span=build | unstable nuclide `Se-92` has no half-life in seconds in IAEA data
  - Se-93 | stage=build_decay_network | span=build | unstable nuclide `Se-93` has no half-life in seconds in IAEA data
  - Se-95 | stage=build_decay_network | span=build | nuclide `Se-95` mode `B-` has no branching percentage in IAEA data
  - Br-67 | stage=build_decay_network | span=build | unstable nuclide `Br-67` has no half-life in seconds in IAEA data
  - Br-68 | stage=build_decay_network | span=build | unstable nuclide `Br-68` has no decay modes in IAEA data
  - Br-80 | stage=build_decay_network | span=build | stable nuclide `Se-80` unexpectedly carries decay modes in IAEA data
  - Br-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Br-97 | stage=build_decay_network | span=build | unstable nuclide `Br-97` has no half-life in seconds in IAEA data
  - Br-98 | stage=build_decay_network | span=build | unstable nuclide `Br-98` has no half-life in seconds in IAEA data
  - Br-101 | stage=build_decay_network | span=build | unstable nuclide `Br-101` has no half-life in seconds in IAEA data
  - Kr-67 | stage=build_decay_network | span=build | unstable nuclide `Br-67` has no half-life in seconds in IAEA data
  - Kr-68 | stage=build_decay_network | span=build | unstable nuclide `Br-68` has no decay modes in IAEA data
  - Kr-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Kr-97 | stage=build_decay_network | span=build | nuclide `Rb-97` mode `B-2N` has no branching percentage in IAEA data
  - Kr-98 | stage=build_decay_network | span=build | nuclide `Kr-98` mode `B-2N` has no branching percentage in IAEA data
  - Kr-99 | stage=build_decay_network | span=build | nuclide `Rb-99` mode `B-2N` has no branching percentage in IAEA data
  - Kr-100 | stage=build_decay_network | span=build | nuclide `Kr-100` mode `B-N` has no branching percentage in IAEA data
  - Kr-101 | stage=build_decay_network | span=build | nuclide `Kr-101` mode `B-` has no branching percentage in IAEA data
  - Kr-102 | stage=build_decay_network | span=build | unstable nuclide `Kr-102` has no half-life in seconds in IAEA data
  - Rb-72 | stage=build_decay_network | span=build | nuclide `Rb-72` mode `P` has no branching percentage in IAEA data
  - Rb-73 | stage=build_decay_network | span=build | nuclide `Rb-73` mode `P` has no branching percentage in IAEA data
  - Rb-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Rb-97 | stage=build_decay_network | span=build | nuclide `Rb-97` mode `B-2N` has no branching percentage in IAEA data
  - Rb-98 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Rb-99 | stage=build_decay_network | span=build | nuclide `Rb-99` mode `B-2N` has no branching percentage in IAEA data
  - Rb-100 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Rb-103 | stage=build_decay_network | span=build | nuclide `Rb-103` mode `B-N` has no branching percentage in IAEA data
  - Rb-104 | stage=build_decay_network | span=build | unstable nuclide `Rb-104` has no half-life in seconds in IAEA data
  - Rb-105 | stage=build_decay_network | span=build | unstable nuclide `Rb-105` has no half-life in seconds in IAEA data
  - Rb-106 | stage=build_decay_network | span=build | unstable nuclide `Rb-106` has no half-life in seconds in IAEA data
  - Sr-73 | stage=build_decay_network | span=build | nuclide `Sr-73` mode `ECP` has no branching percentage in IAEA data
  - Sr-74 | stage=build_decay_network | span=build | nuclide `Sr-74` mode `ECP` has no branching percentage in IAEA data
  - Sr-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Sr-97 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Sr-98 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Sr-103 | stage=build_decay_network | span=build | nuclide `Sr-103` mode `B-2N` has no branching percentage in IAEA data
  - Sr-104 | stage=build_decay_network | span=build | nuclide `Sr-104` mode `B-2N` has no branching percentage in IAEA data
  - Sr-105 | stage=build_decay_network | span=build | nuclide `Sr-105` mode `B-N` has no branching percentage in IAEA data
  - Sr-106 | stage=build_decay_network | span=build | nuclide `Sr-106` mode `B-N` has no branching percentage in IAEA data
  - Sr-107 | stage=build_decay_network | span=build | nuclide `Sr-107` mode `B-` has no branching percentage in IAEA data
  - Sr-108 | stage=build_decay_network | span=build | unstable nuclide `Sr-108` has no half-life in seconds in IAEA data
  - Y-76 | stage=build_decay_network | span=build | nuclide `Y-76` mode `P` has no branching percentage in IAEA data
  - Y-77 | stage=build_decay_network | span=build | nuclide `Y-77` mode `ECP` has no branching percentage in IAEA data
  - Y-78 | stage=build_decay_network | span=build | nuclide `Y-78` mode `ECP` has no branching percentage in IAEA data
  - Y-79 | stage=build_decay_network | span=build | nuclide `Y-79` mode `ECP` has no branching percentage in IAEA data
  - Y-80 | stage=build_decay_network | span=build | nuclide `Y-80` mode `ECP` has no branching percentage in IAEA data
  - Y-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Y-97 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Y-104 | stage=build_decay_network | span=build | nuclide `Y-104` mode `B-2N` has no branching percentage in IAEA data
  - Y-106 | stage=build_decay_network | span=build | nuclide `Y-106` mode `B-N` has no branching percentage in IAEA data
  - Y-107 | stage=build_decay_network | span=build | nuclide `Y-107` mode `B-N` has no branching percentage in IAEA data
  - Y-108 | stage=build_decay_network | span=build | nuclide `Y-108` mode `B-N` has no branching percentage in IAEA data
  - Y-110 | stage=build_decay_network | span=build | unstable nuclide `Y-110` has no half-life in seconds in IAEA data
  - Y-111 | stage=build_decay_network | span=build | unstable nuclide `Y-111` has no half-life in seconds in IAEA data
  - Zr-77 | stage=build_decay_network | span=build | unstable nuclide `Zr-77` has no half-life in seconds in IAEA data
  - Zr-78 | stage=build_decay_network | span=build | nuclide `Zr-78` mode `EC+B+` has no branching percentage in IAEA data
  - Zr-79 | stage=build_decay_network | span=build | nuclide `Zr-79` mode `ECP` has no branching percentage in IAEA data
  - Zr-80 | stage=build_decay_network | span=build | nuclide `Zr-80` mode `ECP` has no branching percentage in IAEA data
  - Zr-83 | stage=build_decay_network | span=build | nuclide `Zr-83` mode `ECP` has no branching percentage in IAEA data
  - Zr-96 | stage=build_decay_network | span=build | unstable nuclide `Zr-96` has no decay modes in IAEA data
  - Zr-108 | stage=build_decay_network | span=build | nuclide `Zr-108` mode `B-N` has no branching percentage in IAEA data
  - Zr-110 | stage=build_decay_network | span=build | nuclide `Zr-110` mode `B-2N` has no branching percentage in IAEA data
  - Zr-111 | stage=build_decay_network | span=build | nuclide `Zr-111` mode `B-2N` has no branching percentage in IAEA data
  - Zr-112 | stage=build_decay_network | span=build | nuclide `Zr-112` mode `B-2N` has no branching percentage in IAEA data
  - Zr-113 | stage=build_decay_network | span=build | unstable nuclide `Zr-113` has no half-life in seconds in IAEA data
  - Zr-114 | stage=build_decay_network | span=build | unstable nuclide `Zr-114` has no half-life in seconds in IAEA data
  - Nb-81 | stage=build_decay_network | span=build | nuclide `Nb-81` mode `EC+B+` has no branching percentage in IAEA data
  - Nb-82 | stage=build_decay_network | span=build | nuclide `Nb-82` mode `ECP` has no branching percentage in IAEA data
  - Nb-83 | stage=build_decay_network | span=build | nuclide `Zr-83` mode `ECP` has no branching percentage in IAEA data
  - Nb-84 | stage=build_decay_network | span=build | nuclide `Nb-84` mode `ECP` has no branching percentage in IAEA data
  - Nb-108 | stage=build_decay_network | span=build | nuclide `Nb-108` mode `B-2N` has no branching percentage in IAEA data
  - Nb-111 | stage=build_decay_network | span=build | nuclide `Nb-111` mode `B-N` has no branching percentage in IAEA data
  - Nb-113 | stage=build_decay_network | span=build | nuclide `Nb-113` mode `B-N` has no branching percentage in IAEA data
  - Nb-114 | stage=build_decay_network | span=build | nuclide `Nb-114` mode `B-N` has no branching percentage in IAEA data
  - Nb-115 | stage=build_decay_network | span=build | nuclide `Nb-115` mode `B-N` has no branching percentage in IAEA data
  - Nb-116 | stage=build_decay_network | span=build | unstable nuclide `Nb-116` has no half-life in seconds in IAEA data
  - Nb-117 | stage=build_decay_network | span=build | unstable nuclide `Nb-117` has no half-life in seconds in IAEA data
  - Mo-81 | stage=build_decay_network | span=build | nuclide `Mo-81` mode `ECP` has no branching percentage in IAEA data
  - Mo-82 | stage=build_decay_network | span=build | unstable nuclide `Mo-82` has no half-life in seconds in IAEA data
  - Mo-83 | stage=build_decay_network | span=build | nuclide `Zr-83` mode `ECP` has no branching percentage in IAEA data
  - Mo-84 | stage=build_decay_network | span=build | nuclide `Mo-84` mode `ECP` has no branching percentage in IAEA data
  - Mo-113 | stage=build_decay_network | span=build | nuclide `Mo-113` mode `B-N` has no branching percentage in IAEA data
  - Mo-114 | stage=build_decay_network | span=build | nuclide `Mo-114` mode `B-N` has no branching percentage in IAEA data
  - Mo-115 | stage=build_decay_network | span=build | nuclide `Mo-115` mode `B-N` has no branching percentage in IAEA data
  - Mo-116 | stage=build_decay_network | span=build | nuclide `Mo-116` mode `B-2N` has no branching percentage in IAEA data
  - Mo-117 | stage=build_decay_network | span=build | nuclide `Mo-117` mode `B-2N` has no branching percentage in IAEA data
  - Mo-118 | stage=build_decay_network | span=build | nuclide `Mo-118` mode `B-2N` has no branching percentage in IAEA data
  - Mo-119 | stage=build_decay_network | span=build | unstable nuclide `Mo-119` has no half-life in seconds in IAEA data
  - Tc-85 | stage=build_decay_network | span=build | nuclide `Tc-85` mode `P` has no branching percentage in IAEA data
  - Tc-86 | stage=build_decay_network | span=build | nuclide `Tc-86` mode `ECP` has no branching percentage in IAEA data
  - Tc-88 | stage=build_decay_network | span=build | nuclide `Tc-88` mode `ECP` has no branching percentage in IAEA data
  - Tc-114 | stage=build_decay_network | span=build | nuclide `Tc-114` mode `B-N` has no branching percentage in IAEA data
  - Tc-115 | stage=build_decay_network | span=build | nuclide `Tc-115` mode `B-N` has no branching percentage in IAEA data
  - Tc-116 | stage=build_decay_network | span=build | nuclide `Tc-116` mode `B-2N` has no branching percentage in IAEA data
  - Tc-117 | stage=build_decay_network | span=build | nuclide `Tc-117` mode `B-N` has no branching percentage in IAEA data
  - Tc-118 | stage=build_decay_network | span=build | nuclide `Tc-118` mode `B-N` has no branching percentage in IAEA data
  - Tc-119 | stage=build_decay_network | span=build | nuclide `Tc-119` mode `B-N` has no branching percentage in IAEA data
  - Tc-120 | stage=build_decay_network | span=build | nuclide `Tc-120` mode `B-2N` has no branching percentage in IAEA data
  - Tc-121 | stage=build_decay_network | span=build | nuclide `Tc-121` mode `B-N` has no branching percentage in IAEA data
  - Tc-122 | stage=build_decay_network | span=build | unstable nuclide `Tc-122` has no half-life in seconds in IAEA data
  - Ru-85 | stage=build_decay_network | span=build | nuclide `Ru-85` mode `P` has no branching percentage in IAEA data
  - Ru-86 | stage=build_decay_network | span=build | nuclide `Ru-86` mode `EC+B+` has no branching percentage in IAEA data
  - Ru-87 | stage=build_decay_network | span=build | unstable nuclide `Ru-87` has no half-life in seconds in IAEA data
  - Ru-88 | stage=build_decay_network | span=build | nuclide `Ru-88` mode `ECP` has no branching percentage in IAEA data
  - Ru-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - Ru-115 | stage=build_decay_network | span=build | nuclide `Ru-115` mode `B-N` has no branching percentage in IAEA data
  - Ru-116 | stage=build_decay_network | span=build | nuclide `Ru-116` mode `B-N` has no branching percentage in IAEA data
  - Ru-117 | stage=build_decay_network | span=build | nuclide `Ru-117` mode `B-N` has no branching percentage in IAEA data
  - Ru-119 | stage=build_decay_network | span=build | nuclide `Ru-119` mode `B-N` has no branching percentage in IAEA data
  - Ru-120 | stage=build_decay_network | span=build | nuclide `Ru-120` mode `B-N` has no branching percentage in IAEA data
  - Ru-121 | stage=build_decay_network | span=build | nuclide `Ru-121` mode `B-N` has no branching percentage in IAEA data
  - Ru-122 | stage=build_decay_network | span=build | nuclide `Ru-122` mode `B-N` has no branching percentage in IAEA data
  - Ru-123 | stage=build_decay_network | span=build | nuclide `Ru-123` mode `B-N` has no branching percentage in IAEA data
  - Ru-124 | stage=build_decay_network | span=build | nuclide `Ru-124` mode `B-N` has no branching percentage in IAEA data
  - Ru-125 | stage=build_decay_network | span=build | unstable nuclide `Ru-125` has no half-life in seconds in IAEA data
  - Rh-89 | stage=build_decay_network | span=build | nuclide `Rh-89` mode `P` has no branching percentage in IAEA data
  - Rh-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - Rh-116 | stage=build_decay_network | span=build | nuclide `Cd-116` mode `2B-` has no branching percentage in IAEA data
  - Rh-120 | stage=build_decay_network | span=build | nuclide `Rh-120` mode `B-2N` has no branching percentage in IAEA data
  - Rh-121 | stage=build_decay_network | span=build | nuclide `Rh-121` mode `B-N` has no branching percentage in IAEA data
  - Rh-122 | stage=build_decay_network | span=build | nuclide `Rh-122` mode `B-` has no branching percentage in IAEA data
  - Rh-123 | stage=build_decay_network | span=build | nuclide `Rh-123` mode `B-2N` has no branching percentage in IAEA data
  - Rh-124 | stage=build_decay_network | span=build | nuclide `Rh-124` mode `B-N` has no branching percentage in IAEA data
  - Rh-125 | stage=build_decay_network | span=build | nuclide `Rh-125` mode `B-N` has no branching percentage in IAEA data
  - Rh-126 | stage=build_decay_network | span=build | nuclide `Rh-126` mode `B-N` has no branching percentage in IAEA data
  - Rh-127 | stage=build_decay_network | span=build | nuclide `Rh-127` mode `B-N` has no branching percentage in IAEA data
  - Rh-128 | stage=build_decay_network | span=build | unstable nuclide `Rh-128` has no half-life in seconds in IAEA data
  - Pd-90 | stage=build_decay_network | span=build | unstable nuclide `Pd-90` has no half-life in seconds in IAEA data
  - Pd-91 | stage=build_decay_network | span=build | unstable nuclide `Pd-91` has no half-life in seconds in IAEA data
  - Pd-93 | stage=build_decay_network | span=build | nuclide `Pd-93` mode `ECP` has no branching percentage in IAEA data
  - Pd-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - Pd-116 | stage=build_decay_network | span=build | nuclide `Cd-116` mode `2B-` has no branching percentage in IAEA data
  - Pd-124 | stage=build_decay_network | span=build | nuclide `Pd-124` mode `B-N` has no branching percentage in IAEA data
  - Pd-125 | stage=build_decay_network | span=build | nuclide `Pd-125` mode `B-N` has no branching percentage in IAEA data
  - Pd-126 | stage=build_decay_network | span=build | nuclide `Ag-126` mode `B-N` has no branching percentage in IAEA data
  - Pd-127 | stage=build_decay_network | span=build | nuclide `Pd-127` mode `B-2N` has no branching percentage in IAEA data
  - Pd-128 | stage=build_decay_network | span=build | nuclide `Pd-128` mode `B-N` has no branching percentage in IAEA data
  - Pd-129 | stage=build_decay_network | span=build | nuclide `Pd-129` mode `B-N` has no branching percentage in IAEA data
  - Pd-130 | stage=build_decay_network | span=build | unstable nuclide `Pd-130` has no half-life in seconds in IAEA data
  - Pd-131 | stage=build_decay_network | span=build | unstable nuclide `Pd-131` has no half-life in seconds in IAEA data
  - Ag-92 | stage=build_decay_network | span=build | unstable nuclide `Ag-92` has no half-life in seconds in IAEA data
  - Ag-93 | stage=build_decay_network | span=build | nuclide `Ag-93` mode `P` has no branching percentage in IAEA data
  - Ag-94 | stage=build_decay_network | span=build | nuclide `Ag-94` mode `ECP` has no branching percentage in IAEA data
  - Ag-95 | stage=build_decay_network | span=build | nuclide `Ag-95` mode `ECP` has no branching percentage in IAEA data
  - Ag-106 | stage=build_decay_network | span=build | stable nuclide `Cd-106` unexpectedly carries decay modes in IAEA data
  - Ag-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - Ag-116 | stage=build_decay_network | span=build | nuclide `Cd-116` mode `2B-` has no branching percentage in IAEA data
  - Ag-125 | stage=build_decay_network | span=build | nuclide `Ag-125` mode `B-N` has no branching percentage in IAEA data
  - Ag-126 | stage=build_decay_network | span=build | nuclide `Ag-126` mode `B-N` has no branching percentage in IAEA data
  - Ag-128 | stage=build_decay_network | span=build | nuclide `Ag-128` mode `B-N` has no branching percentage in IAEA data
  - Ag-130 | stage=build_decay_network | span=build | nuclide `Ag-130` mode `B-2N` has no branching percentage in IAEA data
  - Ag-131 | stage=build_decay_network | span=build | nuclide `Ag-131` mode `B-N` has no branching percentage in IAEA data
  - Ag-132 | stage=build_decay_network | span=build | nuclide `Ag-132` mode `B-N` has no branching percentage in IAEA data
  - Cd-94 | stage=build_decay_network | span=build | nuclide `Cd-94` mode `ECP` has no branching percentage in IAEA data
  - Cd-95 | stage=build_decay_network | span=build | nuclide `Ag-95` mode `ECP` has no branching percentage in IAEA data
  - Cd-97 | stage=build_decay_network | span=build | nuclide `Cd-97` mode `ECP` has no branching percentage in IAEA data
  - Cd-106 | stage=build_decay_network | span=build | stable nuclide `Cd-106` unexpectedly carries decay modes in IAEA data
  - Cd-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - Cd-116 | stage=build_decay_network | span=build | nuclide `Cd-116` mode `2B-` has no branching percentage in IAEA data
  - Cd-132 | stage=build_decay_network | span=build | nuclide `Cd-132` mode `B-2N` has no branching percentage in IAEA data
  - Cd-133 | stage=build_decay_network | span=build | nuclide `Cd-133` mode `B-N` has no branching percentage in IAEA data
  - Cd-134 | stage=build_decay_network | span=build | nuclide `Cd-134` mode `B-N` has no branching percentage in IAEA data
  - In-96 | stage=build_decay_network | span=build | unstable nuclide `In-96` has no half-life in seconds in IAEA data
  - In-97 | stage=build_decay_network | span=build | nuclide `Cd-97` mode `ECP` has no branching percentage in IAEA data
  - In-101 | stage=build_decay_network | span=build | nuclide `In-101` mode `B+P` has no branching percentage in IAEA data
  - In-106 | stage=build_decay_network | span=build | stable nuclide `Cd-106` unexpectedly carries decay modes in IAEA data
  - In-114 | stage=build_decay_network | span=build | stable nuclide `Cd-114` unexpectedly carries decay modes in IAEA data
  - In-116 | stage=build_decay_network | span=build | nuclide `Cd-116` mode `2B-` has no branching percentage in IAEA data
  - In-132 | stage=build_decay_network | span=build | nuclide `In-132` mode `B-2N` has no branching percentage in IAEA data
  - In-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - In-135 | stage=build_decay_network | span=build | nuclide `In-135` mode `B-2N` has no branching percentage in IAEA data
  - In-136 | stage=build_decay_network | span=build | nuclide `In-136` mode `B-N` has no branching percentage in IAEA data
  - In-137 | stage=build_decay_network | span=build | nuclide `In-137` mode `B-2N` has no branching percentage in IAEA data
  - Sn-99 | stage=build_decay_network | span=build | nuclide `Sn-99` mode `EC+B+` has no branching percentage in IAEA data
  - Sn-101 | stage=build_decay_network | span=build | nuclide `In-101` mode `B+P` has no branching percentage in IAEA data
  - Sn-106 | stage=build_decay_network | span=build | stable nuclide `Cd-106` unexpectedly carries decay modes in IAEA data
  - Sn-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sn-135 | stage=build_decay_network | span=build | nuclide `Sn-135` mode `B-2N` has no branching percentage in IAEA data
  - Sn-136 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sn-137 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sn-138 | stage=build_decay_network | span=build | nuclide `Sn-138` mode `B-2N` has no branching percentage in IAEA data
  - Sn-139 | stage=build_decay_network | span=build | nuclide `Sn-139` mode `B-N` has no branching percentage in IAEA data
  - Sn-140 | stage=build_decay_network | span=build | unstable nuclide `Sn-140` has no half-life in seconds in IAEA data
  - Sb-103 | stage=build_decay_network | span=build | nuclide `Sb-103` mode `P` has no branching percentage in IAEA data
  - Sb-105 | stage=build_decay_network | span=build | nuclide `Sb-105` mode `P` has no branching percentage in IAEA data
  - Sb-106 | stage=build_decay_network | span=build | nuclide `Sb-106` mode `EC+B+` has no branching percentage in IAEA data
  - Sb-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sb-135 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sb-136 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Sb-138 | stage=build_decay_network | span=build | nuclide `Sb-138` mode `B-` has no branching percentage in IAEA data
  - Sb-139 | stage=build_decay_network | span=build | nuclide `Sb-139` mode `B-2N` has no branching percentage in IAEA data
  - Sb-140 | stage=build_decay_network | span=build | nuclide `Te-140` mode `B-N` has no branching percentage in IAEA data
  - Sb-141 | stage=build_decay_network | span=build | nuclide `Sb-141` mode `B-2N` has no branching percentage in IAEA data
  - Sb-142 | stage=build_decay_network | span=build | nuclide `Sb-142` mode `B-2N` has no branching percentage in IAEA data
  - Te-104 | stage=build_decay_network | span=build | nuclide `Te-104` mode `2P` has no branching percentage in IAEA data
  - Te-105 | stage=build_decay_network | span=build | nuclide `In-101` mode `B+P` has no branching percentage in IAEA data
  - Te-110 | stage=build_decay_network | span=build | stable nuclide `Cd-106` unexpectedly carries decay modes in IAEA data
  - Te-111 | stage=build_decay_network | span=build | nuclide `Te-111` mode `B+P` has no branching percentage in IAEA data
  - Te-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Te-139 | stage=build_decay_network | span=build | nuclide `Te-139` mode `B-N` has no branching percentage in IAEA data
  - Te-140 | stage=build_decay_network | span=build | nuclide `Te-140` mode `B-N` has no branching percentage in IAEA data
  - Te-141 | stage=build_decay_network | span=build | nuclide `Te-141` mode `B-N` has no branching percentage in IAEA data
  - Te-142 | stage=build_decay_network | span=build | unstable nuclide `Te-142` has no half-life in seconds in IAEA data
  - Te-143 | stage=build_decay_network | span=build | nuclide `Te-143` mode `B-` has no branching percentage in IAEA data
  - Te-144 | stage=build_decay_network | span=build | unstable nuclide `Te-144` has no half-life in seconds in IAEA data
  - Te-145 | stage=build_decay_network | span=build | unstable nuclide `Te-145` has no half-life in seconds in IAEA data
  - I-109 | stage=build_decay_network | span=build | nuclide `Sb-105` mode `P` has no branching percentage in IAEA data
  - I-110 | stage=build_decay_network | span=build | nuclide `Sb-106` mode `EC+B+` has no branching percentage in IAEA data
  - I-111 | stage=build_decay_network | span=build | nuclide `Te-111` mode `B+P` has no branching percentage in IAEA data
  - I-114 | stage=build_decay_network | span=build | nuclide `I-114` mode `B+P` has no branching percentage in IAEA data
  - I-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - I-142 | stage=build_decay_network | span=build | unstable nuclide `I-142` has no decay modes in IAEA data
  - I-143 | stage=build_decay_network | span=build | nuclide `I-143` mode `B-` has no branching percentage in IAEA data
  - I-144 | stage=build_decay_network | span=build | unstable nuclide `I-144` has no decay modes in IAEA data
  - I-145 | stage=build_decay_network | span=build | nuclide `I-145` mode `B-N` has no branching percentage in IAEA data
  - I-146 | stage=build_decay_network | span=build | nuclide `I-146` mode `B-2N` has no branching percentage in IAEA data
  - I-147 | stage=build_decay_network | span=build | unstable nuclide `I-147` has no half-life in seconds in IAEA data
  - Xe-108 | stage=build_decay_network | span=build | nuclide `Xe-108` mode `2P` has no branching percentage in IAEA data
  - Xe-109 | stage=build_decay_network | span=build | nuclide `In-101` mode `B+P` has no branching percentage in IAEA data
  - Xe-110 | stage=build_decay_network | span=build | nuclide `Xe-110` mode `ECP` has no branching percentage in IAEA data
  - Xe-111 | stage=build_decay_network | span=build | nuclide `Xe-111` mode `EC+B+` has no branching percentage in IAEA data
  - Xe-114 | stage=build_decay_network | span=build | nuclide `I-114` mode `B+P` has no branching percentage in IAEA data
  - Xe-115 | stage=build_decay_network | span=build | nuclide `Te-111` mode `B+P` has no branching percentage in IAEA data
  - Xe-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - Xe-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Xe-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Xe-143 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Xe-148 | stage=build_decay_network | span=build | nuclide `Xe-148` mode `B-N` has no branching percentage in IAEA data
  - Xe-149 | stage=build_decay_network | span=build | unstable nuclide `Xe-149` has no half-life in seconds in IAEA data
  - Xe-150 | stage=build_decay_network | span=build | unstable nuclide `Xe-150` has no half-life in seconds in IAEA data
  - Cs-112 | stage=build_decay_network | span=build | nuclide `Xe-111` mode `EC+B+` has no branching percentage in IAEA data
  - Cs-114 | stage=build_decay_network | span=build | nuclide `I-114` mode `B+P` has no branching percentage in IAEA data
  - Cs-115 | stage=build_decay_network | span=build | nuclide `I-114` mode `B+P` has no branching percentage in IAEA data
  - Cs-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - Cs-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Cs-134 | stage=build_decay_network | span=build | nuclide `Xe-134` has no positive branching percentages
  - Cs-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Cs-143 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Cs-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Cs-149 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Cs-150 | stage=build_decay_network | span=build | nuclide `Ba-150` mode `B-N` has no branching percentage in IAEA data
  - Cs-151 | stage=build_decay_network | span=build | nuclide `Cs-151` mode `B-N` has no branching percentage in IAEA data
  - Cs-152 | stage=build_decay_network | span=build | nuclide `Cs-152` mode `B-N` has no branching percentage in IAEA data
  - Ba-114 | stage=build_decay_network | span=build | nuclide `Xe-110` mode `ECP` has no branching percentage in IAEA data
  - Ba-115 | stage=build_decay_network | span=build | nuclide `I-114` mode `B+P` has no branching percentage in IAEA data
  - Ba-116 | stage=build_decay_network | span=build | nuclide `Te-111` mode `B+P` has no branching percentage in IAEA data
  - Ba-118 | stage=build_decay_network | span=build | nuclide `Ba-118` mode `ECP` has no branching percentage in IAEA data
  - Ba-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - Ba-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Ba-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Ba-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Ba-149 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Ba-150 | stage=build_decay_network | span=build | nuclide `Ba-150` mode `B-N` has no branching percentage in IAEA data
  - Ba-151 | stage=build_decay_network | span=build | nuclide `Ba-151` mode `B-N` has no branching percentage in IAEA data
  - Ba-152 | stage=build_decay_network | span=build | nuclide `Ba-152` mode `B-N` has no branching percentage in IAEA data
  - Ba-153 | stage=build_decay_network | span=build | nuclide `Ba-153` mode `B-N` has no branching percentage in IAEA data
  - Ba-154 | stage=build_decay_network | span=build | nuclide `Ba-154` mode `B-N` has no branching percentage in IAEA data
  - La-117 | stage=build_decay_network | span=build | nuclide `Te-111` mode `B+P` has no branching percentage in IAEA data
  - La-122 | stage=build_decay_network | span=build | nuclide `La-122` mode `ECP` has no branching percentage in IAEA data
  - La-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - La-126 | stage=build_decay_network | span=build | nuclide `La-126` has no positive branching percentages
  - La-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - La-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - La-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - La-149 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - La-151 | stage=build_decay_network | span=build | nuclide `La-151` mode `B-N` has no branching percentage in IAEA data
  - La-152 | stage=build_decay_network | span=build | nuclide `La-152` mode `B-N` has no branching percentage in IAEA data
  - La-153 | stage=build_decay_network | span=build | nuclide `La-153` mode `B-N` has no branching percentage in IAEA data
  - La-154 | stage=build_decay_network | span=build | nuclide `La-154` mode `B-N` has no branching percentage in IAEA data
  - La-155 | stage=build_decay_network | span=build | nuclide `La-155` mode `B-N` has no branching percentage in IAEA data
  - La-156 | stage=build_decay_network | span=build | nuclide `La-156` mode `B-N` has no branching percentage in IAEA data
  - La-157 | stage=build_decay_network | span=build | unstable nuclide `La-157` has no half-life in seconds in IAEA data
  - Ce-122 | stage=build_decay_network | span=build | unstable nuclide `Ce-122` has no half-life in seconds in IAEA data
  - Ce-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - Ce-125 | stage=build_decay_network | span=build | nuclide `Ce-125` mode `B+P` has no branching percentage in IAEA data
  - Ce-126 | stage=build_decay_network | span=build | nuclide `La-126` has no positive branching percentages
  - Ce-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Ce-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Ce-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Ce-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Ce-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Ce-153 | stage=build_decay_network | span=build | nuclide `Ce-153` mode `B-N` has no branching percentage in IAEA data
  - Ce-154 | stage=build_decay_network | span=build | nuclide `Ce-154` mode `B-N` has no branching percentage in IAEA data
  - Ce-155 | stage=build_decay_network | span=build | nuclide `Ce-155` mode `B-N` has no branching percentage in IAEA data
  - Ce-156 | stage=build_decay_network | span=build | nuclide `Ce-156` mode `B-N` has no branching percentage in IAEA data
  - Ce-157 | stage=build_decay_network | span=build | nuclide `Ce-157` mode `B-N` has no branching percentage in IAEA data
  - Ce-158 | stage=build_decay_network | span=build | nuclide `Ce-158` mode `B-N` has no branching percentage in IAEA data
  - Pr-124 | stage=build_decay_network | span=build | nuclide `Xe-124` mode `2B+` has no branching percentage in IAEA data
  - Pr-125 | stage=build_decay_network | span=build | nuclide `Pr-125` mode `B+P` has no branching percentage in IAEA data
  - Pr-126 | stage=build_decay_network | span=build | nuclide `Pr-126` mode `ECP` has no branching percentage in IAEA data
  - Pr-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Pr-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Pr-142 | stage=build_decay_network | span=build | unstable nuclide `Ce-142` has no decay modes in IAEA data
  - Pr-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Pr-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Pr-153 | stage=build_decay_network | span=build | nuclide `Pr-153` mode `B-N` has no branching percentage in IAEA data
  - Pr-155 | stage=build_decay_network | span=build | nuclide `Pr-155` mode `B-N` has no branching percentage in IAEA data
  - Pr-156 | stage=build_decay_network | span=build | nuclide `Pr-156` mode `B-N` has no branching percentage in IAEA data
  - Pr-157 | stage=build_decay_network | span=build | nuclide `Pr-157` mode `B-N` has no branching percentage in IAEA data
  - Pr-158 | stage=build_decay_network | span=build | nuclide `Pr-158` mode `B-N` has no branching percentage in IAEA data
  - Pr-159 | stage=build_decay_network | span=build | nuclide `Pr-159` mode `B-N` has no branching percentage in IAEA data
  - Pr-160 | stage=build_decay_network | span=build | nuclide `Pr-160` mode `B-N` has no branching percentage in IAEA data
  - Pr-161 | stage=build_decay_network | span=build | unstable nuclide `Pr-161` has no half-life in seconds in IAEA data
  - Nd-125 | stage=build_decay_network | span=build | nuclide `Pr-125` mode `B+P` has no branching percentage in IAEA data
  - Nd-126 | stage=build_decay_network | span=build | unstable nuclide `Nd-126` has no half-life in seconds in IAEA data
  - Nd-127 | stage=build_decay_network | span=build | nuclide `Nd-127` mode `ECP` has no branching percentage in IAEA data
  - Nd-128 | stage=build_decay_network | span=build | nuclide `Nd-128` mode `ECP` has no branching percentage in IAEA data
  - Nd-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Nd-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Nd-148 | stage=build_decay_network | span=build | stable nuclide `Nd-148` unexpectedly carries decay modes in IAEA data
  - Nd-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Nd-158 | stage=build_decay_network | span=build | nuclide `Nd-158` mode `B-N` has no branching percentage in IAEA data
  - Nd-159 | stage=build_decay_network | span=build | nuclide `Nd-159` mode `B-N` has no branching percentage in IAEA data
  - Nd-160 | stage=build_decay_network | span=build | nuclide `Nd-160` mode `B-N` has no branching percentage in IAEA data
  - Nd-161 | stage=build_decay_network | span=build | nuclide `Nd-161` mode `B-N` has no branching percentage in IAEA data
  - Nd-162 | stage=build_decay_network | span=build | nuclide `Nd-162` mode `B-N` has no branching percentage in IAEA data
  - Nd-163 | stage=build_decay_network | span=build | unstable nuclide `Nd-163` has no half-life in seconds in IAEA data
  - Pm-128 | stage=build_decay_network | span=build | nuclide `Pm-128` mode `ECP` has no branching percentage in IAEA data
  - Pm-129 | stage=build_decay_network | span=build | nuclide `Pm-129` mode `P` has no branching percentage in IAEA data
  - Pm-130 | stage=build_decay_network | span=build | nuclide `Pm-130` mode `ECP` has no branching percentage in IAEA data
  - Pm-132 | stage=build_decay_network | span=build | nuclide `Ba-132` mode `2B+` has no branching percentage in IAEA data
  - Pm-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Pm-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Pm-160 | stage=build_decay_network | span=build | nuclide `Pm-160` mode `B-N` has no branching percentage in IAEA data
  - Pm-161 | stage=build_decay_network | span=build | nuclide `Pm-161` mode `B-N` has no branching percentage in IAEA data
  - Pm-162 | stage=build_decay_network | span=build | nuclide `Pm-162` mode `B-N` has no branching percentage in IAEA data
  - Pm-163 | stage=build_decay_network | span=build | nuclide `Pm-163` mode `B-N` has no branching percentage in IAEA data
  - Pm-164 | stage=build_decay_network | span=build | unstable nuclide `Pm-164` has no half-life in seconds in IAEA data
  - Pm-165 | stage=build_decay_network | span=build | unstable nuclide `Pm-165` has no half-life in seconds in IAEA data
  - Sm-129 | stage=build_decay_network | span=build | nuclide `Pm-129` mode `P` has no branching percentage in IAEA data
  - Sm-130 | stage=build_decay_network | span=build | unstable nuclide `Sm-130` has no half-life in seconds in IAEA data
  - Sm-132 | stage=build_decay_network | span=build | nuclide `Sm-132` mode `ECP` has no branching percentage in IAEA data
  - Sm-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Sm-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Sm-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Sm-163 | stage=build_decay_network | span=build | nuclide `Sm-163` mode `B-N` has no branching percentage in IAEA data
  - Sm-164 | stage=build_decay_network | span=build | nuclide `Sm-164` mode `B-N` has no branching percentage in IAEA data
  - Sm-165 | stage=build_decay_network | span=build | nuclide `Sm-165` mode `B-N` has no branching percentage in IAEA data
  - Sm-166 | stage=build_decay_network | span=build | nuclide `Sm-166` mode `B-N` has no branching percentage in IAEA data
  - Sm-167 | stage=build_decay_network | span=build | unstable nuclide `Sm-167` has no half-life in seconds in IAEA data
  - Sm-168 | stage=build_decay_network | span=build | unstable nuclide `Sm-168` has no half-life in seconds in IAEA data
  - Eu-130 | stage=build_decay_network | span=build | nuclide `Pm-129` mode `P` has no branching percentage in IAEA data
  - Eu-131 | stage=build_decay_network | span=build | unstable nuclide `Sm-130` has no half-life in seconds in IAEA data
  - Eu-132 | stage=build_decay_network | span=build | unstable nuclide `Eu-132` has no half-life in seconds in IAEA data
  - Eu-135 | stage=build_decay_network | span=build | nuclide `Eu-135` mode `ECP` has no branching percentage in IAEA data
  - Eu-136 | stage=build_decay_network | span=build | stable nuclide `Ce-136` unexpectedly carries decay modes in IAEA data
  - Eu-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Eu-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Eu-166 | stage=build_decay_network | span=build | nuclide `Eu-166` mode `B-N` has no branching percentage in IAEA data
  - Eu-167 | stage=build_decay_network | span=build | nuclide `Eu-167` mode `B-N` has no branching percentage in IAEA data
  - Eu-168 | stage=build_decay_network | span=build | nuclide `Eu-168` mode `B-N` has no branching percentage in IAEA data
  - Eu-169 | stage=build_decay_network | span=build | unstable nuclide `Eu-169` has no half-life in seconds in IAEA data
  - Gd-134 | stage=build_decay_network | span=build | unstable nuclide `Gd-134` has no half-life in seconds in IAEA data
  - Gd-135 | stage=build_decay_network | span=build | nuclide `Eu-135` mode `ECP` has no branching percentage in IAEA data
  - Gd-136 | stage=build_decay_network | span=build | unstable nuclide `Gd-136` has no decay modes in IAEA data
  - Gd-137 | stage=build_decay_network | span=build | nuclide `Gd-137` mode `ECP` has no branching percentage in IAEA data
  - Gd-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Gd-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Gd-169 | stage=build_decay_network | span=build | nuclide `Gd-169` mode `B-N` has no branching percentage in IAEA data
  - Gd-170 | stage=build_decay_network | span=build | nuclide `Gd-170` mode `B-N` has no branching percentage in IAEA data
  - Gd-171 | stage=build_decay_network | span=build | unstable nuclide `Gd-171` has no half-life in seconds in IAEA data
  - Gd-172 | stage=build_decay_network | span=build | unstable nuclide `Gd-172` has no half-life in seconds in IAEA data
  - Tb-135 | stage=build_decay_network | span=build | nuclide `Tb-135` mode `EC+B+` has no branching percentage in IAEA data
  - Tb-139 | stage=build_decay_network | span=build | nuclide `Tb-139` mode `ECP` has no branching percentage in IAEA data
  - Tb-145 | stage=build_decay_network | span=build | unstable nuclide `Tb-145` has no half-life in seconds in IAEA data
  - Tb-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Tb-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Tb-169 | stage=build_decay_network | span=build | nuclide `Tb-169` mode `B-N` has no branching percentage in IAEA data
  - Tb-170 | stage=build_decay_network | span=build | nuclide `Tb-170` mode `B-N` has no branching percentage in IAEA data
  - Tb-171 | stage=build_decay_network | span=build | nuclide `Tb-171` mode `B-N` has no branching percentage in IAEA data
  - Tb-172 | stage=build_decay_network | span=build | nuclide `Tb-172` mode `B-N` has no branching percentage in IAEA data
  - Tb-173 | stage=build_decay_network | span=build | unstable nuclide `Tb-173` has no half-life in seconds in IAEA data
  - Tb-174 | stage=build_decay_network | span=build | unstable nuclide `Tb-174` has no half-life in seconds in IAEA data
  - Dy-139 | stage=build_decay_network | span=build | nuclide `Tb-139` mode `ECP` has no branching percentage in IAEA data
  - Dy-140 | stage=build_decay_network | span=build | unstable nuclide `Dy-140` has no half-life in seconds in IAEA data
  - Dy-141 | stage=build_decay_network | span=build | nuclide `Dy-141` mode `B+P` has no branching percentage in IAEA data
  - Dy-143 | stage=build_decay_network | span=build | nuclide `Dy-143` mode `ECP` has no branching percentage in IAEA data
  - Dy-144 | stage=build_decay_network | span=build | nuclide `Dy-144` mode `ECP` has no branching percentage in IAEA data
  - Dy-145 | stage=build_decay_network | span=build | unstable nuclide `Tb-145` has no half-life in seconds in IAEA data
  - Dy-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Dy-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Dy-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Dy-172 | stage=build_decay_network | span=build | nuclide `Dy-172` mode `B-` has no branching percentage in IAEA data
  - Dy-174 | stage=build_decay_network | span=build | nuclide `Dy-174` mode `B-` has no branching percentage in IAEA data
  - Dy-175 | stage=build_decay_network | span=build | unstable nuclide `Dy-175` has no half-life in seconds in IAEA data
  - Dy-176 | stage=build_decay_network | span=build | unstable nuclide `Dy-176` has no half-life in seconds in IAEA data
  - Ho-140 | stage=build_decay_network | span=build | nuclide `Tb-139` mode `ECP` has no branching percentage in IAEA data
  - Ho-141 | stage=build_decay_network | span=build | unstable nuclide `Dy-140` has no half-life in seconds in IAEA data
  - Ho-143 | stage=build_decay_network | span=build | unstable nuclide `Ho-143` has no half-life in seconds in IAEA data
  - Ho-144 | stage=build_decay_network | span=build | nuclide `Ho-144` mode `ECP` has no branching percentage in IAEA data
  - Ho-145 | stage=build_decay_network | span=build | unstable nuclide `Tb-145` has no half-life in seconds in IAEA data
  - Ho-146 | stage=build_decay_network | span=build | nuclide `Ho-146` mode `ECP` has no branching percentage in IAEA data
  - Ho-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Ho-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Ho-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Ho-174 | stage=build_decay_network | span=build | nuclide `Ho-174` mode `B-N` has no branching percentage in IAEA data
  - Ho-175 | stage=build_decay_network | span=build | nuclide `Ho-175` mode `B-N` has no branching percentage in IAEA data
  - Ho-176 | stage=build_decay_network | span=build | nuclide `Ho-176` mode `B-N` has no branching percentage in IAEA data
  - Ho-177 | stage=build_decay_network | span=build | unstable nuclide `Ho-177` has no half-life in seconds in IAEA data
  - Ho-178 | stage=build_decay_network | span=build | unstable nuclide `Ho-178` has no half-life in seconds in IAEA data
  - Er-143 | stage=build_decay_network | span=build | unstable nuclide `Er-143` has no half-life in seconds in IAEA data
  - Er-144 | stage=build_decay_network | span=build | nuclide `Ho-144` mode `ECP` has no branching percentage in IAEA data
  - Er-145 | stage=build_decay_network | span=build | unstable nuclide `Er-145` has no half-life in seconds in IAEA data
  - Er-146 | stage=build_decay_network | span=build | nuclide `Ho-146` mode `ECP` has no branching percentage in IAEA data
  - Er-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Er-155 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Er-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Er-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Er-176 | stage=build_decay_network | span=build | nuclide `Er-176` mode `B-` has no branching percentage in IAEA data
  - Er-177 | stage=build_decay_network | span=build | unstable nuclide `Er-177` has no half-life in seconds in IAEA data
  - Er-178 | stage=build_decay_network | span=build | nuclide `Er-178` mode `B-` has no branching percentage in IAEA data
  - Er-179 | stage=build_decay_network | span=build | unstable nuclide `Er-179` has no half-life in seconds in IAEA data
  - Er-180 | stage=build_decay_network | span=build | unstable nuclide `Er-180` has no half-life in seconds in IAEA data
  - Tm-144 | stage=build_decay_network | span=build | nuclide `Tm-144` has no positive branching percentages
  - Tm-145 | stage=build_decay_network | span=build | nuclide `Ho-144` mode `ECP` has no branching percentage in IAEA data
  - Tm-146 | stage=build_decay_network | span=build | nuclide `Tm-146` mode `P` has no branching percentage in IAEA data
  - Tm-147 | stage=build_decay_network | span=build | nuclide `Ho-146` mode `ECP` has no branching percentage in IAEA data
  - Tm-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Tm-155 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Tm-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Tm-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Tm-178 | stage=build_decay_network | span=build | nuclide `Tm-178` mode `B-` has no branching percentage in IAEA data
  - Tm-179 | stage=build_decay_network | span=build | nuclide `Tm-179` mode `B-` has no branching percentage in IAEA data
  - Tm-181 | stage=build_decay_network | span=build | nuclide `Tm-181` mode `B-` has no branching percentage in IAEA data
  - Yb-150 | stage=build_decay_network | span=build | unstable nuclide `Yb-150` has no decay modes in IAEA data
  - Yb-151 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Yb-152 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Yb-155 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Yb-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Yb-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Yb-181 | stage=build_decay_network | span=build | nuclide `Yb-181` mode `B-` has no branching percentage in IAEA data
  - Yb-182 | stage=build_decay_network | span=build | nuclide `Yb-182` mode `B-` has no branching percentage in IAEA data
  - Yb-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Yb-184 | stage=build_decay_network | span=build | nuclide `Yb-184` mode `B-` has no branching percentage in IAEA data
  - Yb-185 | stage=build_decay_network | span=build | nuclide `Yb-185` mode `B-` has no branching percentage in IAEA data
  - Lu-150 | stage=build_decay_network | span=build | unstable nuclide `Yb-150` has no decay modes in IAEA data
  - Lu-151 | stage=build_decay_network | span=build | unstable nuclide `Yb-150` has no decay modes in IAEA data
  - Lu-152 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Lu-153 | stage=build_decay_network | span=build | nuclide `Lu-153` mode `A` has no branching percentage in IAEA data
  - Lu-154 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Lu-155 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Lu-156 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Lu-157 | stage=build_decay_network | span=build | nuclide `Lu-157` has no positive branching percentages
  - Lu-159 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Lu-160 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Lu-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Lu-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Lu-185 | stage=build_decay_network | span=build | nuclide `Lu-185` mode `B-` has no branching percentage in IAEA data
  - Lu-186 | stage=build_decay_network | span=build | unstable nuclide `Lu-186` has no half-life in seconds in IAEA data
  - Lu-187 | stage=build_decay_network | span=build | unstable nuclide `Lu-187` has no half-life in seconds in IAEA data
  - Lu-188 | stage=build_decay_network | span=build | unstable nuclide `Lu-188` has no half-life in seconds in IAEA data
  - Hf-151 | stage=build_decay_network | span=build | unstable nuclide `Hf-151` has no half-life in seconds in IAEA data
  - Hf-153 | stage=build_decay_network | span=build | unstable nuclide `Hf-153` has no half-life in seconds in IAEA data
  - Hf-154 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Hf-155 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Hf-156 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Hf-157 | stage=build_decay_network | span=build | nuclide `Lu-157` has no positive branching percentages
  - Hf-159 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Hf-160 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Hf-161 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Hf-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Hf-187 | stage=build_decay_network | span=build | unstable nuclide `Hf-187` has no half-life in seconds in IAEA data
  - Hf-188 | stage=build_decay_network | span=build | unstable nuclide `Hf-188` has no half-life in seconds in IAEA data
  - Hf-189 | stage=build_decay_network | span=build | unstable nuclide `Hf-189` has no half-life in seconds in IAEA data
  - Hf-190 | stage=build_decay_network | span=build | unstable nuclide `Hf-190` has no half-life in seconds in IAEA data
  - Ta-155 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Ta-156 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Ta-157 | stage=build_decay_network | span=build | nuclide `Lu-153` mode `A` has no branching percentage in IAEA data
  - Ta-158 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Ta-159 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Ta-160 | stage=build_decay_network | span=build | stable nuclide `Dy-156` unexpectedly carries decay modes in IAEA data
  - Ta-161 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Ta-162 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Ta-163 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Ta-164 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Ta-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Ta-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Ta-189 | stage=build_decay_network | span=build | unstable nuclide `Ta-189` has no half-life in seconds in IAEA data
  - Ta-191 | stage=build_decay_network | span=build | nuclide `Ta-191` mode `B-` has no branching percentage in IAEA data
  - Ta-192 | stage=build_decay_network | span=build | unstable nuclide `W-192` has no half-life in seconds in IAEA data
  - Ta-193 | stage=build_decay_network | span=build | unstable nuclide `Ta-193` has no half-life in seconds in IAEA data
  - Ta-194 | stage=build_decay_network | span=build | unstable nuclide `Ta-194` has no half-life in seconds in IAEA data
  - W-157 | stage=build_decay_network | span=build | nuclide `W-157` mode `EC` has no branching percentage in IAEA data
  - W-158 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - W-159 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - W-160 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - W-161 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - W-162 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - W-163 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - W-164 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - W-165 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - W-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - W-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - W-191 | stage=build_decay_network | span=build | unstable nuclide `W-191` has no half-life in seconds in IAEA data
  - W-192 | stage=build_decay_network | span=build | unstable nuclide `W-192` has no half-life in seconds in IAEA data
  - W-193 | stage=build_decay_network | span=build | unstable nuclide `W-193` has no half-life in seconds in IAEA data
  - W-194 | stage=build_decay_network | span=build | unstable nuclide `W-194` has no half-life in seconds in IAEA data
  - W-195 | stage=build_decay_network | span=build | nuclide `W-195` mode `B-` has no branching percentage in IAEA data
  - W-196 | stage=build_decay_network | span=build | nuclide `W-196` mode `B-` has no branching percentage in IAEA data
  - W-197 | stage=build_decay_network | span=build | nuclide `W-197` mode `B-` has no branching percentage in IAEA data
  - Re-159 | stage=build_decay_network | span=build | unstable nuclide `Re-159` has no half-life in seconds in IAEA data
  - Re-160 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Re-161 | stage=build_decay_network | span=build | nuclide `Lu-153` mode `A` has no branching percentage in IAEA data
  - Re-162 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Re-163 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Re-164 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Re-165 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Re-166 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Re-167 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Re-168 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Re-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Re-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Re-193 | stage=build_decay_network | span=build | unstable nuclide `Re-193` has no half-life in seconds in IAEA data
  - Re-195 | stage=build_decay_network | span=build | nuclide `Os-195` mode `B-` has no branching percentage in IAEA data
  - Re-197 | stage=build_decay_network | span=build | nuclide `Re-197` mode `B-` has no branching percentage in IAEA data
  - Re-198 | stage=build_decay_network | span=build | nuclide `Re-198` mode `B-` has no branching percentage in IAEA data
  - Re-199 | stage=build_decay_network | span=build | nuclide `Re-199` mode `B-` has no branching percentage in IAEA data
  - Os-161 | stage=build_decay_network | span=build | nuclide `W-157` mode `EC` has no branching percentage in IAEA data
  - Os-162 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Os-163 | stage=build_decay_network | span=build | nuclide `Os-163` mode `EC+B+` has no branching percentage in IAEA data
  - Os-164 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Os-165 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Os-166 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Os-167 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Os-168 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Os-169 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Os-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Os-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Os-195 | stage=build_decay_network | span=build | nuclide `Os-195` mode `B-` has no branching percentage in IAEA data
  - Os-198 | stage=build_decay_network | span=build | unstable nuclide `Os-198` has no half-life in seconds in IAEA data
  - Os-199 | stage=build_decay_network | span=build | nuclide `Ir-199` mode `B-` has no branching percentage in IAEA data
  - Os-200 | stage=build_decay_network | span=build | nuclide `Ir-200` mode `B-` has no branching percentage in IAEA data
  - Os-201 | stage=build_decay_network | span=build | unstable nuclide `Os-201` has no half-life in seconds in IAEA data
  - Os-202 | stage=build_decay_network | span=build | nuclide `Os-202` mode `B-` has no branching percentage in IAEA data
  - Os-203 | stage=build_decay_network | span=build | unstable nuclide `Os-203` has no half-life in seconds in IAEA data
  - Ir-164 | stage=build_decay_network | span=build | unstable nuclide `Ir-164` has no half-life in seconds in IAEA data
  - Ir-165 | stage=build_decay_network | span=build | nuclide `Ir-165` mode `P` has no branching percentage in IAEA data
  - Ir-166 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Ir-167 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Ir-168 | stage=build_decay_network | span=build | nuclide `Ir-168` mode `EC+B+` has no branching percentage in IAEA data
  - Ir-169 | stage=build_decay_network | span=build | nuclide `Ir-169` mode `EC+B+` has no branching percentage in IAEA data
  - Ir-170 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Ir-171 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Ir-172 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Ir-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Ir-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Ir-198 | stage=build_decay_network | span=build | stable nuclide `Pt-198` unexpectedly carries decay modes in IAEA data
  - Ir-199 | stage=build_decay_network | span=build | nuclide `Ir-199` mode `B-` has no branching percentage in IAEA data
  - Ir-200 | stage=build_decay_network | span=build | nuclide `Ir-200` mode `B-` has no branching percentage in IAEA data
  - Ir-203 | stage=build_decay_network | span=build | unstable nuclide `Ir-203` has no half-life in seconds in IAEA data
  - Ir-204 | stage=build_decay_network | span=build | nuclide `Ir-204` mode `B-` has no branching percentage in IAEA data
  - Ir-205 | stage=build_decay_network | span=build | unstable nuclide `Ir-205` has no half-life in seconds in IAEA data
  - Pt-165 | stage=build_decay_network | span=build | nuclide `W-157` mode `EC` has no branching percentage in IAEA data
  - Pt-166 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Pt-167 | stage=build_decay_network | span=build | nuclide `Os-163` mode `EC+B+` has no branching percentage in IAEA data
  - Pt-168 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Pt-169 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Pt-170 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Pt-171 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Pt-172 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Pt-173 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Pt-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Pt-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Pt-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Pt-198 | stage=build_decay_network | span=build | stable nuclide `Pt-198` unexpectedly carries decay modes in IAEA data
  - Pt-205 | stage=build_decay_network | span=build | unstable nuclide `Pt-205` has no half-life in seconds in IAEA data
  - Pt-206 | stage=build_decay_network | span=build | nuclide `Pt-206` mode `B-` has no branching percentage in IAEA data
  - Pt-207 | stage=build_decay_network | span=build | unstable nuclide `Pt-207` has no half-life in seconds in IAEA data
  - Pt-208 | stage=build_decay_network | span=build | unstable nuclide `Pt-208` has no half-life in seconds in IAEA data
  - Au-170 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Au-171 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Au-172 | stage=build_decay_network | span=build | nuclide `Au-172` mode `P` has no branching percentage in IAEA data
  - Au-173 | stage=build_decay_network | span=build | nuclide `Au-173` mode `P` has no branching percentage in IAEA data
  - Au-174 | stage=build_decay_network | span=build | nuclide `Au-174` has no positive branching percentages
  - Au-175 | stage=build_decay_network | span=build | unstable nuclide `Au-175` has no half-life in seconds in IAEA data
  - Au-176 | stage=build_decay_network | span=build | unstable nuclide `Au-176` has no half-life in seconds in IAEA data
  - Au-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Au-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Au-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Au-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Au-207 | stage=build_decay_network | span=build | nuclide `Au-207` mode `B-N` has no branching percentage in IAEA data
  - Au-208 | stage=build_decay_network | span=build | unstable nuclide `Au-208` has no half-life in seconds in IAEA data
  - Au-210 | stage=build_decay_network | span=build | nuclide `Au-210` mode `B-` has no branching percentage in IAEA data
  - Hg-170 | stage=build_decay_network | span=build | unstable nuclide `Lu-154` has no half-life in seconds in IAEA data
  - Hg-171 | stage=build_decay_network | span=build | nuclide `Os-163` mode `EC+B+` has no branching percentage in IAEA data
  - Hg-172 | stage=build_decay_network | span=build | nuclide `Yb-152` mode `B+P` has no branching percentage in IAEA data
  - Hg-173 | stage=build_decay_network | span=build | unstable nuclide `Ta-161` has no half-life in seconds in IAEA data
  - Hg-174 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Hg-175 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Hg-176 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Hg-177 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Hg-183 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Hg-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Hg-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Hg-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Hg-210 | stage=build_decay_network | span=build | unstable nuclide `Hg-210` has no half-life in seconds in IAEA data
  - Hg-211 | stage=build_decay_network | span=build | nuclide `Hg-211` mode `B-` has no branching percentage in IAEA data
  - Hg-212 | stage=build_decay_network | span=build | unstable nuclide `Hg-212` has no half-life in seconds in IAEA data
  - Hg-213 | stage=build_decay_network | span=build | unstable nuclide `Hg-213` has no half-life in seconds in IAEA data
  - Hg-214 | stage=build_decay_network | span=build | unstable nuclide `Hg-214` has no half-life in seconds in IAEA data
  - Hg-215 | stage=build_decay_network | span=build | unstable nuclide `Hg-215` has no half-life in seconds in IAEA data
  - Hg-216 | stage=build_decay_network | span=build | nuclide `Hg-216` mode `B-` has no branching percentage in IAEA data
  - Tl-176 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Tl-177 | stage=build_decay_network | span=build | nuclide `Au-173` mode `P` has no branching percentage in IAEA data
  - Tl-178 | stage=build_decay_network | span=build | nuclide `Au-174` has no positive branching percentages
  - Tl-179 | stage=build_decay_network | span=build | nuclide `Tl-179` mode `EC+B+` has no branching percentage in IAEA data
  - Tl-180 | stage=build_decay_network | span=build | unstable nuclide `Au-176` has no half-life in seconds in IAEA data
  - Tl-183 | stage=build_decay_network | span=build | nuclide `Tl-183` mode `A` has no branching percentage in IAEA data
  - Tl-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Tl-185 | stage=build_decay_network | span=build | nuclide `Tl-185` mode `EC+B+` has no branching percentage in IAEA data
  - Tl-186 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Tl-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Tl-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Tl-191 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Tl-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Tl-211 | stage=build_decay_network | span=build | nuclide `Tl-211` mode `B-N` has no branching percentage in IAEA data
  - Tl-216 | stage=build_decay_network | span=build | nuclide `Tl-216` mode `B-` has no branching percentage in IAEA data
  - Tl-217 | stage=build_decay_network | span=build | unstable nuclide `Tl-217` has no half-life in seconds in IAEA data
  - Pb-178 | stage=build_decay_network | span=build | nuclide `Ta-162` mode `ECP` has no branching percentage in IAEA data
  - Pb-179 | stage=build_decay_network | span=build | nuclide `Eu-151` mode `A` has no branching percentage in IAEA data
  - Pb-180 | stage=build_decay_network | span=build | nuclide `Ta-164` mode `A` has no branching percentage in IAEA data
  - Pb-181 | stage=build_decay_network | span=build | stable nuclide `Dy-161` unexpectedly carries decay modes in IAEA data
  - Pb-184 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Pb-185 | stage=build_decay_network | span=build | nuclide `Pb-185` mode `EC+B+` has no branching percentage in IAEA data
  - Pb-186 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Pb-187 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Pb-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Pb-191 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Pb-192 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Pb-193 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - Pb-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Pb-216 | stage=build_decay_network | span=build | nuclide `Pb-216` mode `B-` has no branching percentage in IAEA data
  - Pb-219 | stage=build_decay_network | span=build | unstable nuclide `Pb-219` has no half-life in seconds in IAEA data
  - Pb-220 | stage=build_decay_network | span=build | nuclide `Pb-220` mode `B-` has no branching percentage in IAEA data
  - Bi-184 | stage=build_decay_network | span=build | unstable nuclide `Au-176` has no half-life in seconds in IAEA data
  - Bi-185 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Bi-186 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Bi-187 | stage=build_decay_network | span=build | nuclide `Tl-183` mode `A` has no branching percentage in IAEA data
  - Bi-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Bi-189 | stage=build_decay_network | span=build | nuclide `Tl-185` mode `EC+B+` has no branching percentage in IAEA data
  - Bi-190 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Bi-191 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Bi-192 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Bi-193 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - Bi-195 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Bi-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Bi-220 | stage=build_decay_network | span=build | nuclide `Bi-220` mode `B-` has no branching percentage in IAEA data
  - Bi-221 | stage=build_decay_network | span=build | nuclide `Bi-221` mode `B-N` has no branching percentage in IAEA data
  - Bi-222 | stage=build_decay_network | span=build | nuclide `Bi-222` mode `B-N` has no branching percentage in IAEA data
  - Bi-223 | stage=build_decay_network | span=build | nuclide `Bi-223` mode `B-N` has no branching percentage in IAEA data
  - Bi-224 | stage=build_decay_network | span=build | unstable nuclide `Bi-224` has no half-life in seconds in IAEA data
  - Po-188 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Po-189 | stage=build_decay_network | span=build | nuclide `Pb-185` mode `EC+B+` has no branching percentage in IAEA data
  - Po-190 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Po-191 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Po-192 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Po-195 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Po-196 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Po-197 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - Po-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Po-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Po-220 | stage=build_decay_network | span=build | nuclide `Po-220` mode `B-` has no branching percentage in IAEA data
  - Po-222 | stage=build_decay_network | span=build | unstable nuclide `Po-222` has no decay modes in IAEA data
  - Po-223 | stage=build_decay_network | span=build | nuclide `Po-223` mode `B-` has no branching percentage in IAEA data
  - Po-224 | stage=build_decay_network | span=build | unstable nuclide `Po-224` has no half-life in seconds in IAEA data
  - Po-225 | stage=build_decay_network | span=build | nuclide `Po-225` mode `B-` has no branching percentage in IAEA data
  - Po-226 | stage=build_decay_network | span=build | nuclide `Po-226` mode `B-` has no branching percentage in IAEA data
  - Po-227 | stage=build_decay_network | span=build | nuclide `Po-227` mode `B-` has no branching percentage in IAEA data
  - At-191 | stage=build_decay_network | span=build | nuclide `Tl-183` mode `A` has no branching percentage in IAEA data
  - At-192 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - At-193 | stage=build_decay_network | span=build | nuclide `Tl-185` mode `EC+B+` has no branching percentage in IAEA data
  - At-194 | stage=build_decay_network | span=build | nuclide `At-194` mode `EC+B+` has no branching percentage in IAEA data
  - At-195 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - At-196 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - At-197 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - At-199 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - At-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - At-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - At-224 | stage=build_decay_network | span=build | nuclide `At-224` mode `B-` has no branching percentage in IAEA data
  - At-225 | stage=build_decay_network | span=build | nuclide `At-225` mode `B-` has no branching percentage in IAEA data
  - At-226 | stage=build_decay_network | span=build | nuclide `At-226` mode `B-` has no branching percentage in IAEA data
  - At-227 | stage=build_decay_network | span=build | nuclide `At-227` mode `B-` has no branching percentage in IAEA data
  - At-228 | stage=build_decay_network | span=build | nuclide `At-228` mode `B-` has no branching percentage in IAEA data
  - At-229 | stage=build_decay_network | span=build | nuclide `At-229` mode `B-N` has no branching percentage in IAEA data
  - Rn-193 | stage=build_decay_network | span=build | nuclide `Pb-185` mode `EC+B+` has no branching percentage in IAEA data
  - Rn-194 | stage=build_decay_network | span=build | nuclide `Tl-186` mode `A` has no branching percentage in IAEA data
  - Rn-195 | stage=build_decay_network | span=build | nuclide `W-183` mode `A` has no branching percentage in IAEA data
  - Rn-196 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Rn-198 | stage=build_decay_network | span=build | nuclide `Rn-198` mode `EC+B+` has no branching percentage in IAEA data
  - Rn-199 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Rn-200 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Rn-201 | stage=build_decay_network | span=build | nuclide `Rn-201` mode `EC+B+` has no branching percentage in IAEA data
  - Rn-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Rn-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Rn-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Rn-230 | stage=build_decay_network | span=build | unstable nuclide `Rn-230` has no half-life in seconds in IAEA data
  - Rn-231 | stage=build_decay_network | span=build | unstable nuclide `Rn-231` has no half-life in seconds in IAEA data
  - Fr-197 | stage=build_decay_network | span=build | nuclide `Tl-185` mode `EC+B+` has no branching percentage in IAEA data
  - Fr-198 | stage=build_decay_network | span=build | nuclide `At-194` mode `EC+B+` has no branching percentage in IAEA data
  - Fr-199 | stage=build_decay_network | span=build | nuclide `Fr-199` mode `EC+B+` has no branching percentage in IAEA data
  - Fr-200 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Fr-201 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - Fr-203 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Fr-204 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Fr-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Fr-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Fr-233 | stage=build_decay_network | span=build | nuclide `Fr-233` mode `B-N` has no branching percentage in IAEA data
  - Ra-202 | stage=build_decay_network | span=build | nuclide `Rn-198` mode `EC+B+` has no branching percentage in IAEA data
  - Ra-203 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Ra-204 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Ra-205 | stage=build_decay_network | span=build | nuclide `Rn-201` mode `EC+B+` has no branching percentage in IAEA data
  - Ra-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ra-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ra-216 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ac-205 | stage=build_decay_network | span=build | unstable nuclide `Pb-193` has no half-life in seconds in IAEA data
  - Ac-207 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Ac-208 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ac-210 | stage=build_decay_network | span=build | nuclide `Ac-210` mode `EC+B+` has no branching percentage in IAEA data
  - Ac-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ac-216 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Ac-235 | stage=build_decay_network | span=build | unstable nuclide `Ac-235` has no decay modes in IAEA data
  - Th-207 | stage=build_decay_network | span=build | unstable nuclide `Tl-191` has no half-life in seconds in IAEA data
  - Th-208 | stage=build_decay_network | span=build | nuclide `Os-184` mode `2B+` has no branching percentage in IAEA data
  - Th-209 | stage=build_decay_network | span=build | nuclide `Rn-201` mode `EC+B+` has no branching percentage in IAEA data
  - Th-210 | stage=build_decay_network | span=build | nuclide `Th-210` mode `EC+B+` has no branching percentage in IAEA data
  - Th-211 | stage=build_decay_network | span=build | nuclide `Th-211` mode `A` has no branching percentage in IAEA data
  - Th-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Th-216 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Th-220 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Pa-211 | stage=build_decay_network | span=build | nuclide `Pa-211` mode `A` has no branching percentage in IAEA data
  - Pa-212 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Pa-214 | stage=build_decay_network | span=build | nuclide `Ac-210` mode `EC+B+` has no branching percentage in IAEA data
  - Pa-216 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Pa-220 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Pa-232 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - U-214 | stage=build_decay_network | span=build | nuclide `Th-210` mode `EC+B+` has no branching percentage in IAEA data
  - U-215 | stage=build_decay_network | span=build | nuclide `U-215` mode `EC+B+` has no branching percentage in IAEA data
  - U-216 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - U-217 | stage=build_decay_network | span=build | nuclide `U-217` mode `EC+B+` has no branching percentage in IAEA data
  - U-224 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - U-241 | stage=build_decay_network | span=build | unstable nuclide `U-241` has no half-life in seconds in IAEA data
  - U-243 | stage=build_decay_network | span=build | unstable nuclide `U-243` has no half-life in seconds in IAEA data
  - U-244 | stage=build_decay_network | span=build | unstable nuclide `U-244` has no half-life in seconds in IAEA data
  - U-245 | stage=build_decay_network | span=build | unstable nuclide `U-245` has no half-life in seconds in IAEA data
  - U-246 | stage=build_decay_network | span=build | unstable nuclide `U-246` has no half-life in seconds in IAEA data
  - U-247 | stage=build_decay_network | span=build | unstable nuclide `U-247` has no half-life in seconds in IAEA data
  - U-248 | stage=build_decay_network | span=build | unstable nuclide `U-248` has no half-life in seconds in IAEA data
  - U-249 | stage=build_decay_network | span=build | unstable nuclide `U-249` has no half-life in seconds in IAEA data
  - U-250 | stage=build_decay_network | span=build | unstable nuclide `U-250` has no half-life in seconds in IAEA data
  - U-251 | stage=build_decay_network | span=build | unstable nuclide `U-251` has no half-life in seconds in IAEA data
  - U-253 | stage=build_decay_network | span=build | unstable nuclide `U-253` has no half-life in seconds in IAEA data
  - U-254 | stage=build_decay_network | span=build | unstable nuclide `U-254` has no half-life in seconds in IAEA data
  - U-255 | stage=build_decay_network | span=build | unstable nuclide `U-255` has no half-life in seconds in IAEA data
  - Np-219 | stage=build_decay_network | span=build | nuclide `Np-219` mode `P` has no branching percentage in IAEA data
  - Np-220 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Np-224 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Np-225 | stage=build_decay_network | span=build | nuclide `Np-225` mode `EC+B+` has no branching percentage in IAEA data
  - Np-236 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Pu-228 | stage=build_decay_network | span=build | nuclide `Pb-204` mode `A` has no branching percentage in IAEA data
  - Am-223 | stage=build_decay_network | span=build | nuclide `Np-219` mode `P` has no branching percentage in IAEA data
  - Am-229 | stage=build_decay_network | span=build | nuclide `Np-225` mode `EC+B+` has no branching percentage in IAEA data
  - Am-230 | stage=build_decay_network | span=build | nuclide `Am-230` mode `SF` has no branching percentage in IAEA data
  - Am-234 | stage=build_decay_network | span=build | nuclide `Am-234` mode `A` has no branching percentage in IAEA data
  - Am-240 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Am-248 | stage=build_decay_network | span=build | unstable nuclide `Am-248` has no half-life in seconds in IAEA data
  - Cm-234 | stage=build_decay_network | span=build | nuclide `Am-234` mode `A` has no branching percentage in IAEA data
  - Cm-235 | stage=build_decay_network | span=build | unstable nuclide `Cm-235` has no half-life in seconds in IAEA data
  - Cm-237 | stage=build_decay_network | span=build | unstable nuclide `Cm-237` has no half-life in seconds in IAEA data
  - Cm-240 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Cm-251 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Bk-233 | stage=build_decay_network | span=build | nuclide `Bk-233` mode `EC+B+` has no branching percentage in IAEA data
  - Bk-234 | stage=build_decay_network | span=build | nuclide `Am-230` mode `SF` has no branching percentage in IAEA data
  - Bk-239 | stage=build_decay_network | span=build | unstable nuclide `Bk-239` has no half-life in seconds in IAEA data
  - Bk-240 | stage=build_decay_network | span=build | nuclide `Bk-240` mode `EC+B+` has no branching percentage in IAEA data
  - Bk-241 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Bk-244 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Bk-248 | stage=build_decay_network | span=build | unstable nuclide `Bk-248` has no decay modes in IAEA data
  - Bk-251 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Bk-253 | stage=build_decay_network | span=build | unstable nuclide `Bk-253` has no decay modes in IAEA data
  - Cf-236 | stage=build_decay_network | span=build | unstable nuclide `Cf-236` has no half-life in seconds in IAEA data
  - Cf-238 | stage=build_decay_network | span=build | nuclide `Am-234` mode `A` has no branching percentage in IAEA data
  - Cf-239 | stage=build_decay_network | span=build | nuclide `Cf-239` mode `EC` has no branching percentage in IAEA data
  - Cf-240 | stage=build_decay_network | span=build | nuclide `Cf-240` mode `EC+B+` has no branching percentage in IAEA data
  - Cf-241 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Cf-244 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Cf-251 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Cf-255 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Es-240 | stage=build_decay_network | span=build | nuclide `Cf-240` mode `EC+B+` has no branching percentage in IAEA data
  - Es-241 | stage=build_decay_network | span=build | nuclide `Es-241` mode `A` has no branching percentage in IAEA data
  - Es-243 | stage=build_decay_network | span=build | unstable nuclide `Bk-239` has no half-life in seconds in IAEA data
  - Es-244 | stage=build_decay_network | span=build | nuclide `Bk-240` mode `EC+B+` has no branching percentage in IAEA data
  - Es-245 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Es-247 | stage=build_decay_network | span=build | unstable nuclide `Es-247` has no half-life in seconds in IAEA data
  - Es-248 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Es-251 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Es-252 | stage=build_decay_network | span=build | unstable nuclide `Bk-248` has no decay modes in IAEA data
  - Es-255 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Es-257 | stage=build_decay_network | span=build | nuclide `Es-257` mode `B-` has no branching percentage in IAEA data
  - Fm-241 | stage=build_decay_network | span=build | nuclide `Es-241` mode `A` has no branching percentage in IAEA data
  - Fm-243 | stage=build_decay_network | span=build | nuclide `Cf-239` mode `EC` has no branching percentage in IAEA data
  - Fm-244 | stage=build_decay_network | span=build | nuclide `Cf-240` mode `EC+B+` has no branching percentage in IAEA data
  - Fm-245 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Fm-247 | stage=build_decay_network | span=build | unstable nuclide `Es-247` has no half-life in seconds in IAEA data
  - Fm-248 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Fm-251 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Fm-255 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Md-244 | stage=build_decay_network | span=build | nuclide `Cf-240` mode `EC+B+` has no branching percentage in IAEA data
  - Md-245 | stage=build_decay_network | span=build | nuclide `Md-245` mode `A` has no branching percentage in IAEA data
  - Md-246 | stage=build_decay_network | span=build | nuclide `Md-246` mode `SF` has no branching percentage in IAEA data
  - Md-247 | stage=build_decay_network | span=build | unstable nuclide `Bk-239` has no half-life in seconds in IAEA data
  - Md-248 | stage=build_decay_network | span=build | nuclide `Bk-240` mode `EC+B+` has no branching percentage in IAEA data
  - Md-249 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Md-251 | stage=build_decay_network | span=build | unstable nuclide `Es-247` has no half-life in seconds in IAEA data
  - Md-255 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Md-256 | stage=build_decay_network | span=build | unstable nuclide `Bk-248` has no decay modes in IAEA data
  - Md-259 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - No-248 | stage=build_decay_network | span=build | unstable nuclide `No-248` has no decay modes in IAEA data
  - No-249 | stage=build_decay_network | span=build | nuclide `No-249` mode `ECP` has no branching percentage in IAEA data
  - No-251 | stage=build_decay_network | span=build | nuclide `No-251` mode `EC+B+` has no branching percentage in IAEA data
  - No-252 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - No-255 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - No-259 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Lr-252 | stage=build_decay_network | span=build | nuclide `Bk-240` mode `EC+B+` has no branching percentage in IAEA data
  - Lr-253 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Lr-255 | stage=build_decay_network | span=build | unstable nuclide `Es-247` has no half-life in seconds in IAEA data
  - Lr-259 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Lr-260 | stage=build_decay_network | span=build | unstable nuclide `Bk-248` has no decay modes in IAEA data
  - Lr-261 | stage=build_decay_network | span=build | nuclide `Lr-261` mode `SF` has no branching percentage in IAEA data
  - Lr-262 | stage=build_decay_network | span=build | nuclide `Lr-262` mode `A` has no branching percentage in IAEA data
  - Rf-253 | stage=build_decay_network | span=build | nuclide `No-249` mode `ECP` has no branching percentage in IAEA data
  - Rf-255 | stage=build_decay_network | span=build | nuclide `No-251` mode `EC+B+` has no branching percentage in IAEA data
  - Rf-256 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Rf-259 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Rf-263 | stage=build_decay_network | span=build | nuclide `Rf-263` mode `SF` has no branching percentage in IAEA data
  - Db-256 | stage=build_decay_network | span=build | nuclide `Db-256` mode `SF` has no branching percentage in IAEA data
  - Db-257 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Db-259 | stage=build_decay_network | span=build | nuclide `Db-259` mode `A` has no branching percentage in IAEA data
  - Db-263 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Db-266 | stage=build_decay_network | span=build | nuclide `Db-266` mode `EC` has no branching percentage in IAEA data
  - Db-268 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Db-270 | stage=build_decay_network | span=build | nuclide `Db-270` mode `A` has no branching percentage in IAEA data
  - Sg-259 | stage=build_decay_network | span=build | nuclide `Db-259` mode `A` has no branching percentage in IAEA data
  - Sg-260 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Sg-263 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Sg-267 | stage=build_decay_network | span=build | nuclide `Rf-263` mode `SF` has no branching percentage in IAEA data
  - Bh-260 | stage=build_decay_network | span=build | nuclide `Db-256` mode `SF` has no branching percentage in IAEA data
  - Bh-261 | stage=build_decay_network | span=build | nuclide `Bk-241` mode `A` has no branching percentage in IAEA data
  - Bh-263 | stage=build_decay_network | span=build | unstable nuclide `Bh-263` has no half-life in seconds in IAEA data
  - Bh-265 | stage=build_decay_network | span=build | unstable nuclide `Bh-265` has no half-life in seconds in IAEA data
  - Bh-266 | stage=build_decay_network | span=build | nuclide `Bh-266` mode `SF` has no branching percentage in IAEA data
  - Bh-267 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Bh-270 | stage=build_decay_network | span=build | nuclide `Bh-270` mode `SF` has no branching percentage in IAEA data
  - Bh-272 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Bh-274 | stage=build_decay_network | span=build | nuclide `Bh-274` mode `SF` has no branching percentage in IAEA data
  - Hs-263 | stage=build_decay_network | span=build | unstable nuclide `Hs-263` has no half-life in seconds in IAEA data
  - Hs-264 | stage=build_decay_network | span=build | nuclide `Pa-232` mode `EC` has no branching percentage in IAEA data
  - Hs-267 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Hs-271 | stage=build_decay_network | span=build | unstable nuclide `Hs-271` has no half-life in seconds in IAEA data
  - Mt-270 | stage=build_decay_network | span=build | nuclide `Bh-266` mode `SF` has no branching percentage in IAEA data
  - Mt-274 | stage=build_decay_network | span=build | nuclide `Mt-274` mode `SF` has no branching percentage in IAEA data
  - Mt-276 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Mt-278 | stage=build_decay_network | span=build | nuclide `Mt-278` mode `SF` has no branching percentage in IAEA data
  - Ds-267 | stage=build_decay_network | span=build | unstable nuclide `Hs-263` has no half-life in seconds in IAEA data
  - Ds-270 | stage=build_decay_network | span=build | nuclide `Ds-270` mode `SF` has no branching percentage in IAEA data
  - Ds-271 | stage=build_decay_network | span=build | nuclide `Cf-251` mode `SF` has no branching percentage in IAEA data
  - Rg-274 | stage=build_decay_network | span=build | nuclide `Bh-266` mode `SF` has no branching percentage in IAEA data
  - Rg-278 | stage=build_decay_network | span=build | nuclide `Rg-278` mode `SF` has no branching percentage in IAEA data
  - Rg-280 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Rg-282 | stage=build_decay_network | span=build | nuclide `Rg-282` mode `SF` has no branching percentage in IAEA data
  - Nh-278 | stage=build_decay_network | span=build | nuclide `Bh-266` mode `SF` has no branching percentage in IAEA data
  - Nh-282 | stage=build_decay_network | span=build | nuclide `Nh-282` mode `SF` has no branching percentage in IAEA data
  - Nh-284 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Nh-286 | stage=build_decay_network | span=build | nuclide `Nh-286` mode `SF` has no branching percentage in IAEA data
  - Mc-288 | stage=build_decay_network | span=build | nuclide `Db-268` mode `EC+B+` has no branching percentage in IAEA data
  - Mc-290 | stage=build_decay_network | span=build | nuclide `Mc-290` mode `SF` has no branching percentage in IAEA data
  - Lv-294 | stage=build_decay_network | span=build | unstable nuclide `Lv-294` has no half-life in seconds in IAEA data
  - Ts-294 | stage=build_decay_network | span=build | nuclide `Mc-290` mode `SF` has no branching percentage in IAEA data
```

</details>
