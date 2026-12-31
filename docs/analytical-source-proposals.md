# Analytical Parameter Source Search — Proposals Only

Status: **search notes and owner-approval proposals only. No data imported,
no values encoded, no licence approved.**

Search date: 2026-12-31

Related documents:
[`docs/analytical-design.md`](analytical-design.md),
[`docs/analytical-data-audit.md`](analytical-data-audit.md), and
[`DATA_LICENSES.md`](../DATA_LICENSES.md).

This document records candidate source records found while searching for the
parameters identified in the audit. It does not select values on the owner's
behalf, import files, or change any data pack. Conflicting published values
are listed as a decision point rather than averaged or silently resolved.

## 1. Phenolphthalein

### Candidate source A — primary spectrophotometric study

Tamura, Z.; Abe, S.; Ito, K.; Maeda, M. “Spectrophotometric Analysis of the
Relationship between Dissociation and Coloration, and of the Structural
Formulas of Phenolphthalein in Aqueous Solution.” *Analytical Sciences* 1996,
12(6), 927–930. DOI: `10.2116/analsci.12.927`.

Reported in the freely accessible J-STAGE article/abstract:

- `H2PP`, `HPP-`, and `PP2-` forms, with `pK1 = 9.05`, `pK2 = 9.50`,
  `pK3 ≈ 12` for the slow hydroxide addition to `PP2-`;
- only `PP2-` is red in the visible region, with λmax ≈ 552.8 nm; `H2PP` and
  `HPP-` are colorless;
- conditions stated: phosphate buffers (0.2 M), 25 ± 2 °C, 10^-5 M
  phenolphthalein, 1 cm cells, measurements made promptly in alkaline region
  because slow fading occurs.

Licence/status: J-STAGE article; no open-redistribution licence was confirmed
from the search result. Proposed as **single cited scientific records**, not
as a dataset import. Each value would need explicit owner approval with the
article’s conditions and uncertainty (where stated) preserved.

### Candidate source B — transition-interval definition

IUPAC *Compendium of Chemical Terminology* (Gold Book), “transition interval”
(entry T06457), online version 5.0.0 (2025), DOI:
`10.1351/goldbook.T06457`. The entry page states CC BY-SA 4.0 for individual
terms. This supplies the definition, not a phenolphthalein-specific numeric
value.

IUPAC *Glossary of terms for mass and volume in analytical chemistry* (2024)
and the underlying IUPAC Technical Report (Camões, Christian & Hibbert,
*Pure Appl. Chem.* 2018, 90, 563–603, DOI `10.1515/pac-2017-0410`) describe
the phenolphthalein transition as pH 8.2–10.0. Licence/status of the full
report and glossary needs separate verification before copying values.

### Conflicting values found (do not mix sources)

- Merck Index / PubChem summary: pKa ≈ 9.7 at 25 °C and “colorless to pH 8.5;
  pink to deep-red above pH 9”; the underlying Merck Index text is a
  commercial publication.
- CRC Handbook / NIST-published indicator table summary: pH 8.2–10.0,
  pK 9.5 (Covington table; copyrighted handbook; no import approved).
- Supplier specifications: transition intervals reported as 8.0–10.0 or
  8.2–9.8 depending on product/grade; not primary scientific evidence.
- Tamura 1996: pK1 9.05, pK2 9.50, λmax 552.8 nm, with slow high-pH fading.

**Proposal for owner decision:** use one primary source for speciation
(Tamura 1996 is the most internally consistent and condition-documented
candidate) and a separately chosen transition-interval/colour source; do not
combine pKa values from one source with a colour interval from another
without recording the mixed-source model in the result metadata.

### Single-record proposals (pending approval, no values encoded)

1. `phenolphthalein.pka1` — source A, `H2PP ⇌ HPP- + H+`, value/conditions
   from Tamura 1996 table/text; uncertainty `not stated` unless the paper
   states one.
2. `phenolphthalein.pka2` — source A, `HPP- ⇌ PP2- + H+`.
3. `phenolphthalein.pka3_slow` — source A, `PP2- + OH-` slow addition,
   labelled kinetically limited/Estimated if used for time-dependent colour.
4. `phenolphthalein.lambda_max_red` — source A, 552.8 nm visible maximum of
   `PP2-`.
5. `phenolphthalein.transition_interval` — requires owner to choose source
   (Tamura/conditions vs IUPAC/CRC range); do not encode both as one record.

## 2. X-ray scattering factors (unblocks XRD intensities)

Candidate dataset: **XrayDB** (`xraypy/XrayDB`), X-ray reference data in
SQLite/ASCII, including Waasmaier–Kirfel elastic scattering-factor
coefficients (`f0(q)`), Elam tables, and Chantler data.

- Repository: `https://github.com/xraypy/XrayDB`
- Database version found in search: 10.0; Python package 4.6.2 (2026-11-27).
- Licence statement: data files, `data_sources/`, documentation and
  `xraydb.sqlite` are dedicated to the public domain under CC0 1.0; Python
  code is MIT. Original-source attribution/citations (Elam/Ravel/Sieber,
  Waasmaier/Kirfel, Chantler, etc.) should be retained.
- Use in DamaLab: candidate dataset import to generate per-element
  `ElementScattering` tables for `structure_factor`; not a single constant.
- Status: **candidate only; needs full owner-approved import record,
  version/hash, file selection, attribution preservation, and verification.**
  No file has been downloaded or added.

## 3. UV–Vis molar absorptivity data

Candidate dataset: Beard, E. J.; Sivaraman, G.; Vázquez-Mayagoitia, Á.;
Vishwanath, V.; Cole, J. M. “Comparative dataset of experimental and
computational attributes of UV/vis absorption spectra.” *Scientific Data*
2019, 6, 307. DOI: `10.1038/s41597-019-0306-0`. Dataset licence: CC BY 4.0
(article and data record note). Contains experimental λmax/ε records parsed
from literature, with source DOI tags, plus computational data.

- Status: candidate dataset only, not imported. Its extracted records vary in
  units/completeness and must be filtered/validated against original source
  DOIs before any use.
- For phenolphthalein specifically, Tamura 1996 is a more direct primary
  source; the general dataset could supply other compounds after approval.

Candidate open gas-phase atlas: MPI-Mainz UV/VIS Spectral Atlas (Zenodo,
CC BY 4.0) — gas-phase cross sections, not a substitute for solution molar
absorptivity; not imported.

## 4. Atomic emission/absorption lines

Candidate: NIST Atomic Spectra Database (ASD), SRD 78, version 5.12 (2024).
The NIST Standard Reference Data page states NIST reserves copyright on SRD
compilations and the database page states “All rights reserved.” It is not
on the approved list and should not be imported without a new owner dataset
decision. Single line records cited to NIST ASD could be proposed separately
if the owner approves, but the dataset itself is not approved.

No open alternative line dataset was confirmed in this search.

## 5. EDTA, Eriochrome Black T, and redox indicators

Candidate source: IUPAC *Pure Appl. Chem.* 1983, 55(7), 1137–1230,
“Compleximetric indicators: characteristics and applications” (Hulanicki,
Głąb, Ackermann), DOI `10.1351/pac198355071137`. The accessible PDF includes
protonation constants of Eriochrome Black T and metal–indicator stability
constants with conditions/references. Licence/redistribution terms need
verification; single constants can be proposed with exact table/page
citations, not bulk-imported.

EDTA acid dissociation constants and metal–EDTA formation constants appear
with differing values/conditions across teaching and reference sources found
in the search. No single approved primary source was selected; this remains
an owner/source decision rather than taking the most convenient number.

Candidate redox reference: Borsook, H.; Keighley, G. “Oxidation-Reduction
Potential of Ascorbic Acid (Vitamin C).” *Proc. Natl. Acad. Sci. USA* 1933,
19(9), 875–878. DOI `10.1073/pnas.19.9.875`; PMC1086204. Reports reversible
potentials at 35.5 °C, pK_R ≈ 4.17, pK_o ≈ 9.0, n = 2, and warns that the
oxidized form decomposes rapidly near neutrality. Licence not verified;
single cited values only, with the temperature/conditions caveat.

## 6. Still requiring source searches / owner decisions

The following audit parameter groups were not resolved to a specific
approvable source in this search pass:

- Starch–triiodide indicator transition/colour records.
- EDTA/EBT complete indicator colour spectra and metal indicator constants
  (only a candidate IUPAC review was located).
- General chromatography retention/Rf/response records (method-specific;
  no universal database).
- Thermal decomposition reactions/kinetics and DSC/TGA reference data.
- Cyclic-voltammetry formal potentials, diffusion coefficients and electron
  transfer rates for specific analytes (method-specific literature records).
- AAS/ICP-OES response factors and matrix-interference records.
- SPE/digestion recovery data (method-specific/user-defined by default).

## 7. Recommended approval order

1. Phenolphthalein source A single records (speciation/λmax), after owner
   confirms the source and conditions.
2. XrayDB CC0 dataset review/import, if XRD intensities are next.
3. IUPAC 1983 EBT/EDTA review with licence check and exact table citations.
4. UV–Vis dataset review only after deciding which compounds are needed.
5. NIST ASD: do not import without a new owner licence decision.
