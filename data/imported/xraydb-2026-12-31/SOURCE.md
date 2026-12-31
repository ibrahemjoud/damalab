# XrayDB Waasmaier–Kirfel scattering factors

- Dataset: `xraydb-2026-12-31`
- Source: XrayDB (`https://github.com/xraypy/XrayDB`), `data_sources/waasmaeir_kirfel.dat`
- Upstream commit: `5d6cc37680563350c745be84df5daadcc50e6b5b` (2026-12-27)
- Retrieved: 2026-12-31
- Licence: XrayDB data/documentation files are dedicated to the public domain
  under CC0 1.0 (`LICENSE` retained verbatim).
- Modification: none; the raw file is retained unchanged.

The file's own header states that it belongs to the DABAX library and contains
elastic photon-atom scattering factors calculated by D. Waasmaier and
A. Kirfel, valid for `sin(theta)/lambda` from 0.0 to 6.0 A^-1. The XrayDB
compilation also cites Waasmaier & Kirfel (1995), *Acta Crystallographica*
A51, 416–431. XrayDB is maintained by Matt Newville and contributors.

Owner instruction recorded for this import: “Ok, go for what do you think is
more accurate, search more for the missing, after that pull them integrate
them then add the new test to the virtual lab” (2026-12-31). This file is used
only as a scattering-factor source; it is not a crystal-structure or
thermodynamic dataset.
