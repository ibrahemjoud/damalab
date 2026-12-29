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
- **Gas standard-state convention:** the PHREEQC 3 manual documents gas-phase
  pressure in atm and states that the CO2 Henry's-law constant `10^-1.468`
  has units of atm (partial pressure/fugacity in atm). PHREEQC-sourced gas
  logK values therefore use the 1 atm standard state. DamaLab's solver uses
  `f = p/(1 bar)`, so the curated PHREEQC gas records convert
  `log10 K_bar = log10 K_atm - log10(1.01325) = log10 K_atm - 0.005717...`.
  NASA CEA gas data already use the 1 bar standard state and are not
  converted. Source-faithful PHREEQC packs keep the original atm-based logK
  values; curated packs store the converted bar-based model and document the
  conversion in each gas record note.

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
fixed headspace volume, after converting the PHREEQC atm-based gas logK to
the bar standard state as described above. PHREEQC's Peng-Robinson
compressibility factor here is 0.999. The original regression check compares
gas and dissolved CO2 amounts and total pressure within 2 % relative and pH
within 0.01 units; the gas-standard-state check additionally requires gas CO2
within 0.2 % and pH within 0.003. Observed DamaLab values for the same inputs
are pH `4.3483`, gas CO2 `5.432352e-03` mol, dissolved C
`4.567649e-03` mol, ionic strength `4.519979e-05` mol/kg, and total pressure
`1.346657e+04` Pa (gas difference `0.058 %`, pH difference `0.00013`).

## Fe/O2 redox equilibrium (`fe_o2_redox.pqi`, `fe_o2_redox.tsv`)

- Database: `phreeqc.dat` (SHA-256
  `59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10`).
- Run:

```sh
phreeqc fe_o2_redox.pqi fe_o2_redox.out \
  /path/to/data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat
```

`fe_o2_redox.pqi` defines 1 kg water at 25 C with `Fe(2) 0.001` mol/kgw,
`Cl 0.002` mol/kgw, `pH 7 charge`, and a fixed-volume `GAS_PHASE` of 0.1 L
containing `O2(g)` at initial partial pressure `0.244632` atm (initial gas
amount 0.001 mol in PHREEQC's gas phase printout). PHREEQC equilibrates Fe
redox with O2(g) and produces the final state. Key values from
`fe_o2_redox.tsv`:

- pH: `3.449925622424`, pe: `17.13330967933`
- ionic strength: `2.718513017410e-03` mol/kg
- O2(aq) molality: `1.789027975854e-04` mol/kg
- gas O2 final moles: `5.712117445561e-04` mol
- Fe+3 molality: `3.691626002420e-05`
- Fe+2 molality: `2.202895340097e-09`
- FeOH+2 molality: `5.220653314674e-04`
- Fe(OH)2+ molality: `4.111340717763e-04`
- Fe(OH)3 molality: `1.410161907047e-07`
- Fe2(OH)2+4 molality: `1.167450045640e-05`
- Fe3(OH)4+5 molality: `1.587145120448e-06`
- FeCl+2 molality: `1.634787549511e-06`
- FeCl2+ molality: `1.163081145382e-08`
- FeCl3 molality: `2.072422891190e-12`

DamaLab's curated Fe/O2 redox pack uses the same Fe/O2/H2O reaction derived
from `phreeqc.dat` lines 520 and 218, Davies activity for all ions, and an
ideal gas at `p/(1 bar)`, with the PHREEQC gas logK converted from 1 atm to
1 bar. The original regression check compares pH within 0.01, ionic strength
within 2 %, gas and dissolved O2 within 2 %, and major Fe species within 5 %;
the gas-standard-state check additionally requires O2(g) and O2(aq) within
0.5 % and pH within 0.003. Observed DamaLab values are pH `3.4522` (difference
`0.0023`), ionic strength `2.719729e-03` mol/kg (`0.04 %`), O2(g)
`5.710099e-04` mol (`0.035 %`), O2(aq) `1.789935e-04` mol/kg (`0.051 %`),
Fe+3 `3.7925e-05` (`2.7 %`), FeOH+2 `5.2097e-04` (`0.21 %`) and Fe(OH)2+
`4.1154e-04` (`0.11 %`). Remaining differences come from PHREEQC's extended
Debye-Huckel ion parameters versus DamaLab's Davies model. The test also
checks closed-system redox stoichiometry: O2 consumed equals Fe(III) formed
divided by four. Nitrogen, sulfur and carbon redox couples are explicitly
disabled in the curated pack with visible notes and are not included in the
solver.

## Fe/O2 ion-specific Debye-Huckel (`-gamma`) sensitivity

The PHREEQC manual states that species with `-gamma a b` use the WATEQ
Debye-Huckel equation
`log10 gamma = -A z^2 sqrt(I)/(1 + B a sqrt(I)) + b I`; species without
`-gamma` use Davies, and neutral species default to `log10 gamma = 0.1 I`.

The approved `phreeqc.dat` specifies `-gamma` values for Fe species:

| Species | `-gamma a b` source values |
| --- | --- |
| Fe+3 | `9 0` (line 523; applies to Fe+3 from reaction `Fe+2 = Fe+3 + e-` line 520) |
| Fe+2 | `6 0` (line 124) |
| FeOH+2, FeOH+, Fe(OH)3-, FeCl+2, FeCl2+ | `5 0` (lines 527, 492, 496, 551, 554) |
| Fe(OH)2+, Fe(OH)4- | `5.4 0` (lines 531, 538) |
| H+ | `9 0` (line 68) |
| OH- | `3.5 0` (line 214) |
| Cl- | `3.5 0.015` and alternate `3.63 0.017` (lines 139-140) |

Species without `-gamma` (for example Fe(OH)3 neutral, FeCl+,
Fe2(OH)2+4, Fe3(OH)4+5) use Davies charged / `0.1 I` neutral defaults in
PHREEQC. At the Fe/O2 scenario ionic strength `I = 0.0027185 mol/kg`, the
WATEQ/Davies gamma ratio relative to all-Davies is:

- Fe+3: `0.621184` vs `0.597560` (`+3.95 %`, `+0.01684` log units)
- Fe+2: `0.801347` vs `0.795452` (`+0.74 %`)
- FeOH+2: `0.798555` vs `0.795452` (`+0.39 %`)
- Fe(OH)2+: `0.945647` vs `0.944395` (`+0.13 %`)
- H+: `0.948472` vs `0.944395` (`+0.43 %`)
- OH-: `0.944028` vs `0.944395` (`-0.04 %`)

A diagnostic solve using a custom PHREEQC-compatible WATEQ/Davies activity
model (`A = 0.5085`, `B = 0.3281`, neutral `0.1 I`) gives:

| Output | DamaLab all-Davies | WATEQ/Davies diagnostic | PHREEQC reference |
| --- | ---: | ---: | ---: |
| pH | 3.452177 | 3.449634 | 3.449926 |
| O2(g) mol | 5.710099e-4 | 5.710952e-4 | 5.712117e-4 |
| O2(aq) mol/kg | 1.789935e-4 | 1.789082e-4 | 1.789028e-4 |
| Fe+3 mol/kg | 3.792494e-5 | 3.691961e-5 | 3.691626e-5 |
| FeOH+2 mol/kg | 5.209735e-4 | 5.221271e-4 | 5.220653e-4 |
| Fe(OH)2+ mol/kg | 4.115379e-4 | 4.111081e-4 | 4.111341e-4 |

Thus using PHREEQC's ion-specific Fe/H/Cl `-gamma` terms explains most of the
residual: Fe+3 moves from 2.73 % high to 0.009 % high, pH from +0.00225 to
-0.00029, and the other Fe species move within ~0.01 %. The production solver
retains the declared Davies activity model; the WATEQ/Davies diagnostic above
was run with a temporary custom activity implementation to quantify the
effect and was not committed as a production activity model.

## CO2 heat reference (`co2_heat.pqi`, `co2_heat.tsv`)

- Database: `phreeqc.dat` (SHA-256
  `59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10`).
- Run:

```sh
phreeqc co2_heat.pqi co2_heat.out \
  /path/to/data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat
```

`co2_heat.pqi` defines 1 kg pure water at 25 C (`pH 7 charge`) with a
fixed-volume 1 L `GAS_PHASE` initially containing `CO2(g)` at partial
pressure `0.244632` atm (PHREEQC initial gas 0.0100123838736 mol after its
Peng-Robinson gas calculation). `USER_PUNCH` records PHREEQC
`DELTA_H_SPECIES("OH-")`, `DELTA_H_SPECIES("HCO3-")`,
`DELTA_H_SPECIES("CO2")`, and `DELTA_H_PHASE("CO2(g)")`, and sums the total
solution + gas enthalpy in the basis gauge (`H2O`, `H+`, `CO3-2` = 0):

- `DELTA_H_SPECIES("OH-")` = `+56.36166422640` kJ/mol
- `DELTA_H_SPECIES("HCO3-")` = `-14.90227022240` kJ/mol
- `DELTA_H_SPECIES("CO2")` = `-24.01323313267` kJ/mol
- `DELTA_H_PHASE("CO2(g)")` = `-19.98193844662` kJ/mol (dissolution)
- final total relative enthalpy = `-0.1312523950863` kJ
- initial gas enthalpy = `n0 * (h_CO2 - h_gas_dissolution)` =
  `-0.0403628699044` kJ
- reference enthalpy change = `-90.8895251819` J (exothermic)

DamaLab's gas pack retains PHREEQC `-delta_h` values (bicarbonate -3.561
kcal/mol, aqueous CO2 -5.738 kcal/mol, CO2(g) dissolution -4.776 kcal/mol)
and derives water autoprotolysis enthalpy from the PHREEQC analytical logK
expression (`+56.3589273386` kJ/mol). Only the solvent water heat capacity
(75.3505574529 J/(mol K)) is evaluated from NASA CEA `thermo.inp` H2O(L) at
298.15 K; solute partial molar heat capacities are not included. For the
same 0.01 mol initial gas in 1 L at 25 C, DamaLab gives
`delta H = -90.862613` J (0.030 % from the PHREEQC reference after converting
the PHREEQC gas logK from the 1 atm to the 1 bar standard state). The test
tolerance is 2 % relative, and additionally checks
adiabatic and heat-loss temperature estimates against the independent
formula using the reported heat capacity. Every DamaLab heat figure is
labelled **estimated** per owner-approved M4 scope; adiabatic/lossy estimates
ignore re-equilibration at the shifted temperature. Approved `wateq4f.dat`
was checked for the Fe-chloride enthalpies missing from `phreeqc.dat` and
also lacks `-delta_h` for FeCl+ (line 1590), FeCl2+ (line 279) and FeCl3
(line 283), so Fe/O2 heat remains unavailable without a new source.
