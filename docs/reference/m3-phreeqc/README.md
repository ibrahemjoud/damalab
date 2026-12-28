# M3 PHREEQC reference runs

Permanent reference inputs/outputs for the M3 PHREEQC comparison described in
`docs/m3-equilibrium-review.md`.

- Test tool: PHREEQC 3.8.6-17100 built from the USGS source archive
  `phreeqc-3.8.6-17100.tar.gz` (SHA-256
  `b5c4a6dfea1a6bb6a3436857a50346bb943904a49582714494b4f1b1e54e64e1`).
- Database: approved `data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat`
  (SHA-256 `59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10`).
- Built binary used locally: SHA-256
  `022707bd5d69e2ed50f2bbc727bbe30a3883f7e934e7e8fc38b94c627f62ba7d`.
  The PHREEQC binary is not an application dependency and is not committed.

From the directory containing the inputs, the runs were made with:

```sh
for name in pure hcl naoh acetic; do
  phreeqc "$name.pqi" "$name.out" \
    /path/to/data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat
done
```

Selected output files (`*.tsv`) contain pH, ionic strength (`mu`, mol/kgw) and
water mass (kg). Values are compared against DamaLab in
`crates/sim-cli/tests/m3_reference.rs`. These are reference-test artifacts,
not scientific datasets and not part of the DamaLab runtime.
