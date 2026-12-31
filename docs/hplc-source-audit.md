# HPLC Parameter Inventory and Source Audit (H0 Companion)

Status: **design/audit only — no HPLC dataset imported or approved.**

Date: 2026-12-31

Companion to [`docs/hplc-design.md`](hplc-design.md).

This audit lists the parameter records required by the H0 HPLC design. No
values are encoded and no data is downloaded by this document. Existing
approved data may be reused only within its recorded scope; new sources
require owner approval and an import record before import.

## 1. Existing approved resources relevant to HPLC

| Resource | Relevant content | Limits for HPLC |
| --- | --- | --- |
| Approved PHREEQC/CHNOSZ aqueous packs | Aqueous acid/base species, pKa/activity data for covered species at 298.15 K/1 bar | No HPLC retention (`log10 k_w`, `S`), column, viscosity, or mixed-organic-solvent pKa records. Aqueous model is not automatically a mixed water–organic mobile-phase model. |
| Approved IAEA ground states | Nuclide data | Not relevant to HPLC retention/detection. |
| Approved COD crystal structures | Crystal structures | Not relevant to HPLC. |
| Approved XrayDB scattering file | X-ray scattering factors | Not relevant to HPLC. |
| Previously generated phenolphthalein indicator pack | Indicator pKa/transition record | Indicator chemistry is not an HPLC analyte/retention record; no automatic reuse. |
| Existing `sim-core::analytical` calibration/validation/rng | Generic processing/statistical formulas and seeded RNG | Reusable methods; does not supply compound/column parameters. |

No HPLC dataset is currently imported or approved.

## 2. Parameter inventory

Legend: **S** = single cited record, **G** = group/dataset needing a dataset
check, **U** = user-defined/instrument-certificate parameter, **E** = existing
approved source after curation.

### 2.1 Column and physical geometry

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| Column dimensions | length `L`, internal diameter `d_c`, particle diameter `d_p`, total/external porosity `ε_t`/`ε_e`, pressure rating, temperature range | Column certificate/manufacturer/user measurement; peer-reviewed method description for literature methods | User (preferred) or single cited record; no dataset assigned | U/S |
| Hold-up volume/marker | `V0` or porosity; marker identity/retention | User measurement/column certificate; literature method | User/S; no approved dataset | U/S |
| Dwell/extracolumn volume | dwell volume `V_D`, injection loop, tubing/detector extra-column variance | Instrument manual/user measurement/calibration | User; no default | U |
| Backpressure correlation | particle/porosity values and selected correlation (Kozeny–Carman); viscosity model | User column data + cited correlation (Carman 1937); no bundled parameter table | Correlation citation is literature; column data User | U + citation |

### 2.2 Mobile phase and flow

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| Flow/program | flow rate `F`, gradient segments/initial `φ0`, `t_G`, dwell time, temperature | User method/protocol | User | U |
| Solvent identity | water/organic modifier identity, volume fractions, mixing accuracy | User method | User | U |
| Viscosity | dynamic viscosity `η(T,φ)` across composition/temperature range | Peer-reviewed mixture viscosity data or measured lab data; handbook tables are candidates only | Audit/S/G/U; no approved dataset | S/G/U |
| Density | optional for mass/volume conversion | Peer-reviewed/handbook data or user | Audit/S/U | S/U |
| pH | mobile-phase pH, measurement conditions, mixed-solvent scale/calibration | User measurement/electrode calibration; peer-reviewed mixed-solvent pH studies | User/S; never assume aqueous pH in organic mixtures | U/S |
| Buffer/ionic strength | buffer species/constants and ionic strength | Approved aqueous packs for compatible species or cited/user record | Approved subset/E; Audit/S | E/S/U |

### 2.3 Analyte retention, shape and detection

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| LSS parameters | `log10 k_w`, `S`, modifier/column/temperature/φ validity interval, conditions | Peer-reviewed HPLC retention studies (for example Snyder–Dolan LSS method papers/books); no approved database | Audit/S per analyte/method; no bulk import without approval | S/G |
| Neutral/ion limiting retention | `k_neutral`, `k_ion` or limiting retention records | Same as LSS; or user-defined for a method | Audit/S/U | S/U |
| Ionisation constants | aqueous pKa for supported species; mixed-solvent pKa if used | Approved PHREEQC/CHNOSZ packs for aqueous covered species; literature for mixed solvent | Approved subset/E; Audit/S for mixed solvent | E/S |
| Spectral absorptivity | `ε(λ)` or single-wavelength ε, wavelength, solvent, pH, temperature, validity | Candidate open dataset: Beard et al. 2019 *Scientific Data* 6:307, DOI `10.1038/s41597-019-0306-0` (CC BY 4.0, extracted from literature); peer-reviewed single records | Audit; no import yet | S/G |
| Peak/efficiency | `A`,`B`,`C` or `N` vs flow; peak shape `σ`, `τ`; overload parameters | Column/method measurements; textbooks/peer-reviewed studies; van Deemter constants are method-specific | Audit/S/U; overload research-level | S/U |
| Detector response | response factor per analyte/λ, linearity range | User calibration/standards or cited record | User/S | U/S |

### 2.4 Instrument, integration and validation

| Parameter set | Needed quantities | Candidate source | Licence/status | Need |
| --- | --- | --- | --- | --- |
| UV detector | path length `b`, wavelength/bandpass, stray light, noise, drift, saturation/linearity, time constant `τ_det` | Instrument manual/calibration/user measurement | User/Audit | U |
| Injector/autosampler | injection volume and error, carryover, precision, sequence table | Instrument manual/user calibration | User | U |
| Pump/flow | flow accuracy/ripple/pulsation, pressure limit, blockage/bubble scenario parameters | User instrument + declared fault models | User | U |
| Column ageing/temperature | ageing rate/model, temperature coefficients/activation energy | User/method records; cited studies if available | Audit/S/U | S/U |
| Integration/validation | standards/QC/unknown samples, blank replicates, spike levels, baseline/drop-line rules, acceptance criteria | User method/synthetic fixtures/student runs | User; no external data needed for formulas | U |
| Synthetic test fixtures | Known `k`, `N`, `σ`, `τ`, concentrations, seeds | Created in tests only, explicitly marked synthetic | Test-only | Synthetic |

## 3. Candidate sources identified in the broader search

- **Beard, E. J. et al. (2019)** “Comparative dataset of experimental and
  computational attributes of UV/vis absorption spectra.” *Scientific Data*
  6, 307. DOI `10.1038/s41597-019-0306-0`. Licence: CC BY 4.0 (article/
  dataset record). Candidate only; records are extracted from literature and
  must be filtered/validated against original source DOIs.
- **Snyder, L. R. & Dolan, J. W. (2007)** *High-Performance Gradient Elution:
  The Practical Application of the Linear-Solvent-Strength Model*, Wiley,
  DOI `10.1002/0470055529`. Theory/method reference; not a data import.
  Individual retention values from tables/figures require per-record citation
  and owner approval, not bulk copying.
- **Snyder, L. R.; Kirkland, J. J.; Dolan, J. W. (2010)** *Introduction to
  Modern Liquid Chromatography*, 3rd ed., Wiley. Textbook theory/practice
  reference; no bundled parameter data.
- **van Deemter, J. J.; Zuiderweg, F. J.; Klinkenberg, A. (1956)** *Chem.
  Eng. Sci.* 5(6), 271–289. Correlation reference only.
- **Carman, P. C. (1937)** *Trans. Inst. Chem. Eng.* 15, 150–166.
  Backpressure correlation reference only.
- **Foley, J. P. & Dorsey, J. G. (1983/1984)** peak/EMG references; formulas
  only.
- **NIST Chemistry WebBook / NIST SRD data**: not approved (see
  `DATA_LICENSES.md`); do not import.
- **Manufacturer column/instrument certificates**: user supplies their own
  values; no wholesale table import.
- **Peer-reviewed journal articles/books**: single cited records proposed one
  by one with exact table/page/DOI, conditions, uncertainty and validity.

## 4. Single cited record template

Example shape (values intentionally omitted until owner approves an exact
source):

```json
{
  "id": "analyte.<name>.log10_kw.<modifier>.<column>.<temperature>",
  "kind": "hplc_lss_log10_kw",
  "value": "<approved source value>",
  "unit": "dimensionless",
  "conditions": {
    "temperature_k": "<or not_stated>",
    "mobile_phase": "<modifier/water composition>",
    "column": "<stationary phase/geometry>",
    "phi_range": "<source-tested range>",
    "ph": "<or not_stated>"
  },
  "uncertainty": { "value": "<source uncertainty or not_stated>", "unit": "dimensionless" },
  "validity": { "minimum": "<source lower bound>", "maximum": "<source upper bound>", "basis": "source-declared" },
  "source": "<authors, year, title, journal/book, DOI/ISBN, table/page>",
  "source_id": "literature-<short-id>",
  "licence_terms": "<exact statement or 'not stated; single fact citation'>",
  "status": "proposed",
  "accuracy": "unknown",
  "notes": "Owner approval required; not a bulk table extraction."
}
```

For every record proposal, state: why needed; exact citation/location;
conditions/validity range; uncertainty or `not_stated`; whether it is a single
fact or table/database extraction (the latter needs a dataset check); and the
fallback if declined (`Unknown` or user-defined).

## 5. Approval order for H1/H2 prerequisites

1. Confirm user-defined/synthetic fixtures are acceptable for H1 unit tests
   (no external data needed).
2. Approve or provide single cited records for one demonstration analyte/column
   method if a non-synthetic H1 scenario is wanted.
3. For H2 gradient tests, the independent Python mpmath/Decimal reference is
   derived analytically/synthetically; no data import is required.
4. For H3 pH retention tests, prefer already-approved aqueous pKa species or
   synthetic fixtures; mixed-solvent pKa needs separate approval.
5. Only after owner approval: import selected UV spectra/retention/viscosity
   datasets with full `ImportRecord` and retained licences/notices.
