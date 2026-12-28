# CalebBell/thermo Joback group table (MIT)

- Upstream project: https://github.com/CalebBell/thermo
- File: `thermo/group_contribution/joback.py` (master branch, retrieved 2026-12-29)
- Raw URL: https://raw.githubusercontent.com/CalebBell/thermo/master/thermo/group_contribution/joback.py
- Licence: MIT (see `LICENSE.txt`; copyright Caleb Bell)
- Purpose: source of the 41 Joback-Reid group parameter rows embedded in `crates/sim-data/src/joback_data.rs`.
- Underlying method citation: Joback, K.G. and Reid, R.C. (1987), "Estimation of Pure-Component Properties from Group-Contributions", Chemical Engineering Communications 57, 233-243, doi:10.1080/00986448708960487.
- Modifications: the 41 JOBACK_GROUPS rows were mechanically extracted into Rust; the upstream Python source is retained unmodified here for audit. Only estimated properties are labelled `estimated`; upstream values are never presented as measured data.
