# Analytical Chemistry Data-Gap and Licence Audit

Status: **audit proposal only — no data imported, no parameter approved, no
code changed.**

Date: 2026-12-31

Companion design:
[`docs/analytical-design.md`](analytical-design.md)

This audit inventories the parameter sets needed by the proposed analytical
layer, identifies candidate sources, states the current licence/import status,
and shows the required format for a single cited constant proposal. It does
not decide that a source may be used and does not copy values into DamaLab.
Existing approvals are only those recorded in [`DATA_LICENSES.md`](../DATA_LICENSES.md).

## 1. Rules used in this audit

1. Only sources with a completed, owner-approved `ImportRecord` may be
   imported or used as built-in data.
2. A single published constant is proposed one record at a time with exact
   citation, conditions, units, uncertainty (or `not_stated`), validity range,
   and source location. Owner approval is required before it becomes a
   `sourced` record.
3. User-entered parameters are always allowed and are labelled
   `user_defined`; they never silently become built-in sourced data.
4. A missing required parameter produces `Unknown`; the engine does not fill
   gaps with defaults.
5. Candidate-source names below are leads for audit, not permission. In
   particular, sources listed as not approved in `DATA_LICENSES.md` remain
   unavailable unless the owner changes that decision after a new dataset
   check.
6. This document makes no claim about copyright/redistribution terms of
   sources not already audited. Those terms must be checked from the source's
   own licence/notice before any import.

## 2. Existing approved data relevant to analytical methods

| Approved source | Status and scope | Analytical usefulness | Limits |
| --- | --- | --- | --- |
| USGS PHREEQC 3.8.6-17100 (`phreeqc.dat`, `wateq4f.dat`, `pitzer.dat`) | Imported, owner-approved, raw source-faithful packs; USGS notice | Aqueous equilibria, activity models, phases/gases/redox, some enthalpies; raw files contain records relevant to `AgBr`, `AgI`, `BaSO4`, iodine, permanganate, thiosulfate | Curated solver packs cover only selected species (M3/M6, AgCl, CO2, Fe/O2). No EDTA, phenolphthalein, Eriochrome Black T, ascorbate, or starch records found. Raw records carry uncertainty/accuracy `unknown` where stated. |
| CHNOSZ v2.3.0 OBIGT (`organic_aq.csv`) | Imported, owner-approved under GPL-3.0-only; attribution/notices retained | Organic aqueous species, including acetate/acetic acid in M3; Gibbs/enthalpy/entropy/Cp/HKF | No indicator/ascorbate/starch entries found in current search; any future extraction requires curation and retains CHNOSZ licence attribution. |
| NASA CEA v3.3.4 (`thermo.inp`, `trans.inp`) | Imported, owner-approved Apache-2.0 with notices | Heat capacities, enthalpies, gas/species thermo, transport data | Not a thermal-analysis kinetics/decomposition database for arbitrary solids; source records retain `unknown` accuracy. |
| IAEA LiveChart ground states snapshot (2023-10-18) | Imported/owner-approved dataset-specific; IAEA terms/notices | Ground-state nuclide properties; CSV columns include `atomic_mass`, `unc_am`, `abundance`, `unc_a`, mass excess | Not a complete analytical mass-spectrometry library; isomers/excited states absent; candidate for exact-mass/isotope-pattern engine only after curation. |
| COD crystal structures (`9007689`, `9009005`, `9008597`) | Imported, owner-approved CC0-1.0; attribution preserved | Unit-cell/space-group metadata and raw CIFs for calcite, fluorite, chlorargyrite | Generated catalog currently carries cell/space-group metadata; coordinates/symmetry remain in raw CIFs. Only three structures; no atomic scattering factors. |
| Open Reaction Database shard | Imported, CC-BY-SA-4.0 | Literature reaction lookup/inspiration | Not validated thermodynamic/kinetic parameters; not an analytical response database. |
| NASA/JPL Evaluation 19 HOx rows | Imported with licence notice discrepancy recorded; limited extraction | Atmospheric gas kinetics HOx only | Not general analytical chemistry data; not used as analytical parameters. |
| CalebBell/thermo Joback table | Imported, MIT; estimated structure-based predictions | Explicitly estimated molecular property predictions | Estimated only; not measured analytical method data. |
| Shared mathematical/physical constants in `sim-core` | Existing code constants used by solvers | Gas constant, Faraday-like conversions once added, Avogadro, water properties | Existing code constants have their own documented implementation basis; analytical constants must be traced/checked before use. |

### Explicitly not approved for import

Per `DATA_LICENSES.md`: LLNL, MINTEQ, ThermoChimie, PubChem bulk, ENSDF/NNDC,
NIST Chemistry WebBook, and CODATA datasets without explicit redistribution
permission. Other IAEA datasets (levels, gammas, beta spectra, fission yields)
remain on hold pending dataset-specific review.

## 3. Candidate source register

| Candidate source | Licence/import status | How it might be used | Constraint |
| --- | --- | --- | --- |
| Existing approved PHREEQC/CHNOSZ/NASA/IAEA/COD packs | Approved within recorded scope | Curate missing analytical records from already imported raw files where the value exists | Still requires curation/provenance and owner approval for the specific record; raw files contain some relevant species but not indicators/EDTA. |
| Peer-reviewed journal articles, IUPAC technical reports/recommendations, reviewed monographs | Not audited as a dataset | Single cited constants (pKa, log K, λmax, ε, retention index, E°, D, k0, selectivity, thermal data) proposed record-by-record | Each proposed record needs exact citation/source location, conditions, uncertainty, validity; bulk extraction/import not permitted until dataset check. |
| IUPAC/NIST/other evaluated chemical databases | NIST WebBook explicitly not approved; other databases not audited | Candidate only | Do not import; any future use requires owner dataset check and explicit licence permission. |
| Instrument manufacturer manuals / calibration certificates | Not approved as dataset; proprietary documents | User-defined instrument parameters (tolerances, noise, resolution, linearity) | User enters their own instrument's values or approves a cited single record; do not copy tables wholesale. |
| ISO/ASTM/EPA/ICH method documents | Not data imports; copyrighted standards | Method formulas/definitions and citation only; no compliance claim | Cite the method/guideline; values/acceptance limits supplied by user; do not redistribute standards text. |
| User-defined records | Allowed by design | Any missing parameter; declared recovery, instrument tolerance, calibration | Always labelled `user_defined`; never presented as sourced or universally valid. |
| Synthetic test fixtures | Test-only | Verify implementation of formulas/models | Clearly marked synthetic; never used as production scientific data or labelled `Measured`. |

## 4. Parameter-set inventory

Legend for **Need**:

- **S** — single published constant/record suitable for one-by-one approval.
- **G** — group/dataset of constants requiring a dataset check (even if small).
- **U** — instrument/operator value normally supplied as user-defined record.
- **E** — already approved data may supply it after curation.

**Licence/status** uses: `Approved` (existing approved source within scope),
`Not approved` (explicitly blocked), `Audit` (candidate requires licence check
and owner approval), `User` (user-defined). "Approved" here never means the
specific analytical record is already curated or approved; it means the raw
dataset is approved.

### 4.1 Common physical, instrument, and operator parameters

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| Fundamental constants | R, F, N_A, electron mass, isotopic masses | Existing approved IAEA CSV has atomic masses; `sim-core` already uses gas constant/N_A | Approved/curate; check existing implementations | E/G |
| Burette/pipette/volumetric-glass tolerances | capacity, resolution, maximum error, repeatability, temperature | Glassware calibration certificate/user measurement; manufacturer/ISO tolerance classes as candidate reference | User or Audit for cited record; do not copy standards tables | U/S |
| Balance parameters | resolution, repeatability, linearity, drift, calibration uncertainty | Instrument manual/calibration certificate | User or Audit | U |
| pH/ion-selective electrode parameters | slope, offset/E0, resolution, noise, drift, response time, selectivity | Calibration data/instrument manual; selectivity constants from literature | User for instrument; S/G for selectivity constants | U + G |
| Spectrometer parameters | wavelength range/accuracy, bandpass, stray-light fraction, photometric noise, linear/saturation range, path-length tolerance, blank | Instrument manual/calibration standards | User or Audit | U |
| Chromatography instrument parameters | flow/pressure accuracy, injection volume, column dimensions, dead time, detector response/noise, temperature stability | Column/instrument manuals, user calibration | User or Audit | U |
| Mass-spectrometer parameters | mass accuracy, resolution, detector saturation/linearity, calibration, isotope-ratio bias | Instrument manual/calibration | User or Audit | U |
| Thermal-analysis parameters | temperature/sample-mass calibration, heating-rate accuracy, baseline/buoyancy, pan type | Instrument manual/calibration | User or Audit | U |
| X-ray diffraction instrument parameters | wavelength, geometry, zero-point, broadening/profile, background, counting noise | Instrument manual/calibration | User or Audit | U |
| Operator errors | volume-reading error, drop size, transfer loss, timing, visual endpoint uncertainty | Declared protocol/operator model | User-defined/Estimated; no universal default | U |
| Seeded imperfection definitions | noise type/magnitude, drift, carryover, contamination, calibration error, matrix effect | Protocol/parameter records | User-defined/Estimated; synthetic tests use clearly marked values | U |

### 4.2 Wet analytical methods

| Method/parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| Acid–base titration (HCl/NaOH/acetic acid) | water autoprotolysis, HCl association, acetate/acetic acid pKa, activity parameters, enthalpies | Existing approved M3/M6 curated packs from PHREEQC/CHNOSZ | Approved for covered species at 298.15 K/1 bar | E |
| Additional acid/base analytes | pKa/logK, activity/complexation, temperature dependence | Phreeqc/WATEQ4F/Pitzer raw approved files or peer-reviewed single records | Approved raw files where present; otherwise Audit/S | E/S/G |
| Indicators (phenolphthalein, Eriochrome Black T, starch-triiodide, others) | acid dissociation constants/formation constants, colour/transition range, absorbance/colour data, temperature/ionic-strength conditions, purity/indicator concentration | IUPAC/peer-reviewed reviewed constants; monographs | Audit; none present in approved packs | S/G |
| Titrant composition/density | density, water mass fraction/solvent content, concentration standardization uncertainty | Certificate/user measurement; literature for standard solutions | User or Audit | U/S |
| CO2 absorption into NaOH | CO2 Henry/equilibrium constants, carbonate/bicarbonate/speciation, mass-transfer/kinetic parameters for open-air uptake | Existing approved CO2 pack for closed equilibrium; kinetics from literature/approved kinetics data | Approved equilibrium subset; Audit/S for uptake kinetics | E + S |
| Precipitation/qualitative tests | phase logK, aqueous complexes, activity model, phase/observation colours | Approved M4/M6 AgCl pack; raw approved PHREEQC for additional halides/solids after curation; colour records literature | Approved subset; Audit/S for colours and uncurated phases | E/S |
| Gravimetric analysis | solid solubility/logK, molar masses, co-precipitation/occlusion/wash/drying parameters, balance data | Equilibrium from approved packs; distribution/drying data from literature or user | Approved subset; Audit/S for co-precipitation/drying; User for balance | E/S/U |
| EDTA titration | EDTA acid constants, metal–EDTA formation constants (Ca, Mg, others), metal hydrolysis/complexes, conditional constants, EBT equilibria/colour, buffer constants | PHREEQC raw files appear to lack EDTA/EBT; peer-reviewed/IUPAC constants | Audit/S/G; no approved analytical records currently | S/G |
| Redox/iodometric/permanganate titration | redox potentials/logK, speciation, acid/complexation, starch indicator, reaction kinetics, electrode parameters | Approved raw PHREEQC redox records where present; literature for missing species/kinetics/indicators | Approved subset (e.g. I2/MnO4 raw); Audit/S for kinetics/indicator | E/S/G |
| Redox enabled/disabled metadata | couples, blocking/timing notes | Existing M4/M6 redox metadata pattern | Approved pattern; additional couples Audit | E/S |

### 4.3 Optical and electrochemical

| Method/parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| UV–Vis molar absorptivity | ε(λ) spectra or single-wavelength ε, wavelength grid, solvent/pH/temperature/ionic strength conditions, uncertainty/validity | Peer-reviewed spectral data/monographs; no approved spectral database | Audit; likely S for individual ε values or G for a small curated spectrum set | S/G |
| UV–Vis instrument model | path length/tolerance, wavelength accuracy/bandpass, stray light, noise, saturation, blank | Instrument calibration/user manual | User/Audit | U |
| ISE | standard potential/calibration, Nernst slope (computed from constants), selectivity coefficients K_ij, detection limit, drift, response time, pH/interference range | Calibration for E0/slope; selectivity/detection literature | User for calibration; Audit/S/G for selectivity records | U + S/G |
| Cyclic voltammetry | E°', D, n, electrode area, scan rates, α, k0, double-layer capacitance, resistance, temperature | Peer-reviewed electrochemical data/user-defined | Audit/S/G; no approved records currently | S/G + U |
| Flame tests/emission | emission wavelengths, relative intensities, transition data, flame/atomization model, color-matching data | Peer-reviewed atomic line data; NIST/other databases not approved; colorimetry data | Audit/S/G; NIST WebBook not approved | S/G |
| AAS/ICP-OES | absorption/emission lines and response, calibration standards, atomization/excitation, matrix/interference parameters, internal standards | Peer-reviewed data/user calibration; instrument manuals | Audit/S/G + U | S/G + U |

### 4.4 Separations and mass spectrometry

| Method/parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| Paper/TLC | Rf or partition coefficients by stationary/mobile phase/temperature, plate/band parameters, detection limit/colour reagent | Peer-reviewed method-specific data/user experiments | Audit/S/U; no generic predictive dataset | S/U |
| HPLC | retention factor/partition coefficients, column dimensions/porosity, dead volume, plate/van Deemter parameters, peak shape, detector response, gradient (if used) | Peer-reviewed method-specific data/user calibration/column manuals | Audit/S/U; method-specific | S/U |
| GC | retention times/indices (Kovats etc.), column/flow/temperature program, plate/van Deemter, detector (FID/MS) response | Peer-reviewed data/user calibration/column manuals | Audit/S/U | S/U |
| MS exact masses/isotopic abundances | nuclide masses, natural abundances, uncertainties, ion/electron/adduct conventions | Approved IAEA LiveChart ground-states CSV (`atomic_mass`, `abundance`, etc.) | Approved source; fields require curation; coverage check needed | E/G |
| MS instrument/ionization | resolution, mass-calibration accuracy/drift, detector linearity/saturation, isotope-ratio bias | Instrument manual/calibration | User/Audit | U |
| MS suppression/matrix | ion suppression/enhancement factors, matrix/co-elution, internal standards | Method-specific measurements/user | User-defined/Estimated; sourced record if available | U/S |
| MS fragmentation/transitions | precursor/product ions, collision energies, library spectra, response factors | Sourced spectral libraries (not approved); user method records | Do not import without dataset check; otherwise user-defined | U/G |
| Targeted LC-MS/MS calibration | standards, internal standards, calibration range, response | User method/standards | User | U |

### 4.5 Thermal and diffraction

| Method/parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| TGA decomposition reactions | balanced reactions, stoichiometric mass losses, temperatures, kinetics (A, Ea, model) | Approved NASA/PHREEQC data for some species; literature kinetics for specific materials | Approved thermodynamic subset; Audit/S/G for decomposition/kinetics | E + S/G |
| DSC/TGA heat capacity/enthalpy | Cp(T), reaction/transition enthalpy, phase-change data, temperature ranges | NASA CEA/approved PHREEQC enthalpies; literature for missing | Approved subset; Audit/S/G | E + S/G |
| Thermal instrument model | heating-rate calibration, baseline/buoyancy, pan/sample mass, purge gas | Instrument manual/calibration | User/Audit | U |
| XRD structure data | unit cell, space group, symmetry, atomic coordinates/occupancies/thermal parameters | Approved COD raw CIFs (3 structures); additional structures need owner-approved imports | Approved limited set; current catalog lacks coordinates | E/G |
| XRD scattering/instrument | X-ray wavelength, atomic scattering factors, instrument geometry/profile/background, preferred orientation, absorption | Peer-reviewed scattering tables/instrument calibration; no approved scattering-factor dataset | Audit/G for scattering tables; User for instrument | G + U |

### 4.6 Sample preparation and validation

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| SPE | sorbent capacity, partition/breakthrough isotherm, wash/elution volumes, recovery, contamination/carryover | Method-specific literature/user experiments | User or Audit/S | U/S |
| Digestion | reagent/temperature/time, recovery, kinetics/completeness, matrix conversion | Method-specific literature/user | User or Audit/S | U/S |
| Validation statistics | calibration/validation observations, blank replicates, spike levels, acceptance criteria, uncertainties | User/synthetic/reference method data | No external data needed for formulas; cite guideline (e.g. ICH Q2(R2)) without copying tables or claiming compliance | No data import |

## 5. Single cited record proposal format

A single record is proposed only after the source is inspected and the exact
value/location is confirmed. No numeric values are supplied in this template.

```toml
# PROPOSED RECORD — not imported, not approved. Replace angle-bracket fields
# from the approved source and obtain owner approval before use.
id = "phenolphthalein.<property>"
kind = "indicator_acid_dissociation"       # or indicator_colour_transition, spectral_epsilon, ...

value = "<exact source value>"             # numeric value only after verification
unit = "<source unit>"                     # validated by DamaLab units
conditions = {
  temperature_k = "<source T or not_stated>",
  pressure_pa = "<source P or not_stated>",
  ionic_strength_mol_per_kg = "<source I or not_stated>",
  medium = "<solvent/electrolyte>"
}
uncertainty = { value = "<source uncertainty or not_stated>", unit = "<unit>" }
validity = {
  minimum = "<source lower bound or not_stated>",
  maximum = "<source upper bound or not_stated>",
  basis = "source-declared range"
}
source_id = "literature-<short-id>"
reference = "<authors, year, title, journal/book, DOI/ISBN, page/table/equation>"
source_location = "<table/row/equation/line in the source>"
licence_or_terms = "<exact licence/terms statement or 'not stated; single fact citation'>"
attribution = "<required attribution if any>"
status = "proposed"                        # becomes "sourced" only after approval
accuracy = "unknown"                       # never promote without basis
notes = "Owner approval required before encoding."
```

For a full single-constant approval request, the proposal must also state:

- why the constant is needed and which model/equation uses it;
- whether it is a single fact/constant or an extract from a copyrighted
  database/table (database extraction requires a dataset check);
- whether alternatives exist and why this source was chosen;
- how uncertainty and validity range will be used in results;
- what the fallback is if the owner declines (`Unknown` or `user_defined`).

## 6. Priority data requests

First data requests are intentionally small:

1. **Phenolphthalein indicator record(s):** acid dissociation constant(s),
   colour-transition range/observation model, and if available the color/
   absorbance data needed to render species fractions. One property per
   proposal; source with conditions and uncertainty.
2. **Titrant/glassware/instrument defaults:** supplied as user-defined
   parameters first; no bundled defaults.
3. **EDTA and Eriochrome Black T constants:** only if an approved source is
   identified; otherwise user-defined records + synthetic tests.
4. **UV–Vis ε records:** start with one or two cited single-wavelength records
   for a demonstration; no bulk spectral database import.
5. **IAEA mass/abundance curation:** use only the already approved snapshot;
   produce a source-faithful extraction with coverage report before relying
   on it for exact mass/isotope patterns.
6. **COD structure extraction:** parse coordinates/symmetry from the already
   approved CIFs only after reviewing the approved import scope; scattering
   factors remain a separate audit item.

## 7. Summary

The design is implementable without new imports for the generic analytical
core, validation calculations, pH-probe acid/base titration with existing
M3/M6 data, AgCl precipitation, and method-validation statistics. Most other
methods need either user-defined records or owner-approved single constants;
several need larger curated datasets. No values in this audit are approved
or imported, and no source not already approved is treated as usable.
