# M4 PHREEQC reference runs

Reference inputs and selected outputs for the M4 precipitation and gas checks.

## Shared provenance

- Test tool: PHREEQC 3.8.6-17100 built from the USGS source archive
  `phreeqc-3.8.6-17100.tar.gz` (SHA-256
  `b5c4a6dfea1a6bb6a3436857a50346bb943904a49582714494b4f1b1e54e64e1`).
- Databases: approved files under
  `data/imported/usgs-phreeqc-3.8.6-17100/`.
- The PHREEQC binary is not an application dependency and is not committed.
- These runs are supporting cross-checks, not identity-of-model claims:
  DamaLab uses Davies activity for all ions, ideal mole-fraction water
  activity, and an ideal gas with standard pressure 1 bar, whereas PHREEQC
  uses its database activity models, water-activity treatment, and
  Peng-Robinson gas fugacity at 1 atm standard pressure.

## AgCl precipitation (`agcl.pqi`, `agcl.tsv`)

- Database: `wateq4f.dat` (SHA-256
  `7816c92eadd28f7e4703efa467a038a197748cd38f410d81aa7909fde1c8912f`).
- Run:

```sh
phreeqc agcl.pqi agcl.out \
  /path/to/data/imported/usgs-phreeqc-3.8.6-17100/wateq4f.dat
```

`agcl.pqi` defines 1 kg water at 25 C with 0.001 mol/kgw each of
AgNO3 and NaCl (as element totals Ag, N(5), Na, Cl), `pH 7 charge`, and
`EQUILIBRIUM_PHASES Cerargyrite` with 0 initial moles (precipitation allowed).

`agcl.tsv` has two rows: the initial aqueous solution and the equilibrated
state with precipitated Cerargyrite. Final values used by the test:

- Cerargyrite amount: `9.858414022274e-04` mol
- pH: `7.018304070382`
- ionic strength: `1.013919560338e-03` mol/kg

## CO2 fixed-volume gas equilibrium (`co2_gas.pqi`, `co2_gas.tsv`)

- Database: `phreeqc.dat` (SHA-256
  `59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10`).
- Run:

```sh
phreeqc co2_gas.pqi co2_gas.out \
  /path/to/data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat
```

`co2_gas.pqi` defines 1 kg water at 25 C with total `C(4) 0.01` mol/kgw,
`pH 7 charge`, and a fixed-volume `GAS_PHASE` of 1 L containing `CO2(g)`
with zero initial moles. `SELECTED_OUTPUT` requests pH, ionic strength,
water mass, total C, gas pressure, gas volume, total gas moles, and the
moles of `CO2(g)`.

`co2_gas.tsv` has two rows: the initial aqueous solution and the
equilibrated aqueous + gas state. Final values used by the test:

- pH: `4.348433762687`
- ionic strength: `4.517812123296e-05` mol/kg
- mass of water: `1.000000394579` kg
- dissolved total C molality: `4.564467550996e-03` mol/kgw
- dissolved total C amount: `4.564469352039e-03` mol
- gas-phase CO2: `5.435530647990e-03` mol
- gas pressure (Peng-Robinson): `1.328883613656e-01` atm =
  `13464.91321536942` Pa

DamaLab's curated M4 CO2 pack applies Davies activity to all ions, ideal
mole-fraction water activity, and the ideal gas law at `p/(1 bar)` with
fixed headspace volume. The 1 bar versus 1 atm gas standard pressure alone
is a ~1.3 % effect on the gas/aqueous split, and PHREEQC's Peng-Robinson
compressibility factor here is 0.999. The test therefore compares gas and
dissolved CO2 amounts and total pressure within 2 % relative, and pH
within 0.01 units. Observed DamaLab values for the same inputs are pH
`4.3467`, gas CO2 `5.399760e-03` mol, dissolved C `4.600240e-03` mol,
ionic strength `4.536163e-05` mol/kg, and total pressure `1.338577e+04` Pa.
