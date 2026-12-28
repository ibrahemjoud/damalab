# M4 PHREEQC AgCl reference run

Reference input and selected output for the M4 precipitation check.

- Test tool: PHREEQC 3.8.6-17100 built from the USGS source archive
  `phreeqc-3.8.6-17100.tar.gz` (SHA-256
  `b5c4a6dfea1a6bb6a3436857a50346bb943904a49582714494b4f1b1e54e64e1`).
- Database: approved `data/imported/usgs-phreeqc-3.8.6-17100/wateq4f.dat`
  (SHA-256 `7816c92eadd28f7e4703efa467a038a197748cd38f410d81aa7909fde1c8912f`).
- Run:

```sh
phreeqc agcl.pqi agcl.out \
  /path/to/data/imported/usgs-phreeqc-3.8.6-17100/wateq4f.dat
```

`agcl.pqi` defines 1 kg water at 25 C with 0.001 mol/kgw each of
AgNO3 and NaCl (as element totals Ag, N(5), Na, Cl), `pH 7 charge`, and
`EQUILIBRIUM_PHASES` Cerargyrite with 0 initial moles (precipitation allowed).

`agcl.tsv` has two rows: the initial aqueous solution and the equilibrated
state with precipitated Cerargyrite. Final values used by the test:

- Cerargyrite amount: `9.858414022274e-04` mol
- pH: `7.018304070382`
- ionic strength: `1.013919560338e-03` mol/kg

The PHREEQC binary is not an application dependency and is not committed.
