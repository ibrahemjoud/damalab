# DamaLab Data Licence Audit

Audit date: 2026-12-28. Scope: candidate scientific data sources named in the
build specification, plus the NIST Chemistry WebBook exclusion. This audit is
based on each source's own published terms; secondary summaries were not used
as the basis for a decision.

**No third-party scientific data is bundled in this repository at M1.** This
document records the audit findings and proposes a source list for the owner's
approval, as required by the M1 milestone. A source marked **EXCLUDE** or
**HOLD** must not be bundled. A source marked **RECOMMEND APPROVE** still needs
the owner's approval before data is added.

## Summary for owner approval

| Source | Audit finding | Proposed status |
| --- | --- | --- |
| USGS PHREEQC (USGS-authored databases inside the PHREEQC distribution) | USGS User Rights Notice permits use, copy, modification, and distribution, with notice/attribution and modification-marking conditions. | **RECOMMEND APPROVE**, with notice and attribution conditions. Per-database check required; see below. |
| NASA CEA (software repository and `data/thermo.inp`, `data/trans.inp`, `data/thermo.lib`, `data/trans.lib`) | Repository is Apache-2.0; `NOTICE.txt` lists the databases under the same repository and requires NOTICE attribution. | **RECOMMEND APPROVE**, with LICENSE and NOTICE retention. |
| CODATA Key Values for Thermodynamics | Web table encourages use but gives no redistribution licence and cites a copyrighted 1989 Hemisphere book. | **EXCLUDE** pending written permission. |
| CODATA fundamental constants (NIST/CODATA pages) | No clear redistribution grant for a bundled dataset; CODATA reports are separately published (e.g. Reviews of Modern Physics). | **HOLD / EXCLUDE** unless explicit permission or a clearly licensed source is selected. |
| PubChem | Data comes from hundreds of contributors with differing terms; bulk downloads may be blocked by contributor agreements; PubChem tells users to check each source's licence. | **EXCLUDE as a bulk source.** Individual records only after record/source-level audit. |
| IAEA Nuclear Data Section / LiveChart | IAEA terms allow use, reproduction, adaptation, and dissemination in products with acknowledgement and no implied endorsement, but specific materials can have additional restrictions and some data are third-party. | **HOLD** for dataset-level check; if used, acknowledgement and no-endorsement required. |
| ENSDF / NNDC | Only citation guidance was found; no explicit redistribution licence. Evaluations are published in Nuclear Data Sheets (Elsevier). | **EXCLUDE** without written permission. |
| Crystallography Open Database (COD) | All COD data and the database are dedicated to the public domain under CC0 1.0; acknowledgement is requested. | **RECOMMEND APPROVE** (CC0-1.0). |
| NIST Chemistry WebBook (SRD 69) | NIST Standard Reference Data is copyrighted under the Standard Reference Data Act; all rights reserved, no reproduction without prior permission. CAS Registry Numbers are reserved by ACS. | **EXCLUDE** (matches specification). |

## Evidence per source

### 1. USGS PHREEQC

- Primary terms: USGS PHREEQC **User Rights Notice**
  <https://water.usgs.gov/water-resources/software/PHREEQC/NOTICE.TXT>
  (also published as `Phreeqc_UserRightsNotice.txt`).
- Key terms: "You may, without any fee or cost, use, copy, modify, or
  distribute this software, and any derivative works thereof, and its
  supporting documentation, subject to the following restrictions..."; the
  notice requires recipients to receive the notice and original-distribution
  information, requires modified distributions to be clearly marked with the
  modifications, author, and date, and requires appropriate acknowledgement
  of the authors and USGS. It prohibits using the USGS name to endorse
  products without written permission and provides no warranty.
- USGS also states: "USGS-authored or produced data and information are
  considered to be in the U.S. Public Domain"
  (<https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits>).
  The PHREEQC notice is the more specific and controlling statement for the
  PHREEQC distribution.
- GPL-3.0-or-later assessment: the notice permits modification and
  distribution without a non-commercial or field-of-use restriction. GPL
  distributions can satisfy the notice, attribution, and modification-marking
  conditions. Store the USGS notice with the copied data and record
  modifications.

**Per-database check.** The PHREEQC `database/` directory is a distribution
collection, not a single data source. Files with third-party origins need
their own audit before use:

| PHREEQC database file | Origin noted in file / distribution | Proposed status |
| --- | --- | --- |
| `phreeqc.dat` | USGS PHREEQC distribution; references published data (Appelo, Parkhurst, Post; Laliberté; etc.) | Include under USGS notice, with citations |
| `wateq4f.dat` | USGS WATEQ4F/PHREEQC distribution; includes revised arsenic data (Archer & Nordstrom 2002) | Include under USGS notice, with citations |
| `pitzer.dat` | USGS PHREEQC distribution | Include under USGS notice, with citations |
| `llnl.dat` | Data from LLNL `thermo.com.V8.R6.230` (Jim Johnson, LLNL), converted by Greg Anderson/David Parkhurst; no separate licence found in header | **HOLD** pending LLNL/DOE terms confirmation |
| `minteq.v4.dat` | MINTEQA2/MINTEQ version 4 derived file; no separate licence found in header | **HOLD** pending EPA/source confirmation |
| `sit.dat` | ThermoChimie database v12a (Andra/NWS/ONDRAF), external database | **HOLD**; ThermoChimie terms not audited |
| Other files (`Amm.dat`, `ColdChem.dat`, `THEREDA_*`, `iso.dat`, `llnl-organics`, `Tipping_Hurley.dat`, etc.) | Mixed external origins | **HOLD**; audit individually before any use |

- Reference version used for this audit: PHREEQC 3 distribution page lists
  3.8.6-17100; database headers inspected from the USGS-coupled PHREEQC
  repository (<https://github.com/usgs-coupled/phreeqc3>) on 2026-12-28.
  Exact file versions/hashes must be recorded when data is imported.

### 2. NASA CEA

- Repository: <https://github.com/nasa/cea> (licensed Apache-2.0).
- `LICENSE.txt`: Apache License 2.0.
- `NOTICE.txt`:
  <https://github.com/nasa/cea/blob/main/NOTICE.txt>. It states "CEA –
  Chemical Equilibrium with Applications. Copyright (c) 2025, United States
  Government as represented by the Administrator of the National Aeronautics
  and Space Administration. Licensed under the Apache License, Version 2.0."
  Its "Data" section lists `data/thermo.inp`, `data/trans.inp`,
  `data/thermo.lib`, and `data/trans.lib`, citing NASA TP-2002-211556
  (<https://ntrs.nasa.gov/citations/20020085330>) for the thermodynamic and
  transport databases.
- GPL-3.0-or-later assessment: Apache-2.0 is compatible with
  GPL-3.0-or-later. Retain the Apache LICENSE and NOTICE attribution,
  including the NASA notice text, in distributions.

### 3. CODATA

- CODATA Key Values for Thermodynamics table:
  <https://www.codata.info/resources/databases/key1.html>. The page states
  only that "Use of these recommended, internally consistent values is
  encouraged..." and cites Cox, Wagman, and Medvedev, *CODATA Key Values for
  Thermodynamics*, Hemisphere Publishing Corp., New York, 1989. It does not
  grant redistribution rights.
- CODATA fundamental constants: NIST's Fundamental Physical Constants page
  (<https://www.nist.gov/pml/fundamental-physical-constants>) describes the
  2022 CODATA adjustment; that page does not itself grant a data
  redistribution licence. NIST's general site notice allows copying of
  unmarked information, but NIST Standard Reference Data is separately
  copyrighted (see NIST WebBook entry below), and CODATA reports are also
  published in scholarly journals.
- GPL-3.0-or-later assessment: no clear redistribution grant found for a
  bundled CODATA dataset. **EXCLUDE** Key Values and **HOLD** CODATA constants
  until explicit permission or a clearly licensed source is selected.

### 4. PubChem

- PubChem Downloads page:
  <https://pubchem.ncbi.nlm.nih.gov/docs/downloads>. It states PubChem is
  "free to use" but: "Exceptions may exist in cases where licensing
  agreements prevent our data contributors from allowing bulk downloads of
  some data sets"; PubChem data comes from hundreds of contributors; "A data
  source may provide explicit data license information. One should check
  with the PubChem data source for the most current data licensing
  information."
- PubChem Data Sources page: <https://pubchem.ncbi.nlm.nih.gov/sources/>.
  Licence text is shown per source; the public-domain statement is not a
  blanket licence over all aggregated PubChem content.
- GPL-3.0-or-later assessment: **EXCLUDE PubChem as a bulk source.** A
  specific record may be considered only after auditing the exact contributing
  source and its terms; do not assume all PubChem content is public domain.

### 5. IAEA Nuclear Data Section / LiveChart

- IAEA NUCLEUS Terms of Use (linked from NDS/LiveChart):
  <https://nucleus.iaea.org/Pages/Others/Terms-Of-Use.aspx>.
- Key terms: "IAEA content of this Site is protected by copyright... the
  IAEA is committed to making its content freely available and encourages
  the use, reproduction and dissemination of the text, multimedia and data
  presented. Content may be adapted, translated, copied, printed and
  downloaded for private study, research and teaching purposes, and for use
  in commercial and non-commercial products or services, provided that
  appropriate acknowledgement of the IAEA as the source is given and that the
  IAEA's endorsement of users' views, products or services is not stated or
  implied in any way. Specific restrictions and/or conditions may apply to
  specific Materials within this Site." The terms also state that the IAEA
  databases may contain third-party data for which the IAEA is not
  responsible for copyright infringement.
- LiveChart API documentation: <https://www-nds.iaea.org/relnsd/vcharthtml/api_v0_guide.html>.
- GPL-3.0-or-later assessment: the stated terms are broadly compatible if
  attribution and no-endorsement conditions are met, but the "specific
  restrictions" and third-party-data caveats mean a blanket approval would
  be unsafe. **HOLD** until a concrete dataset is checked; then record its
  exact attribution and any dataset-specific notice. Do not imply IAEA
  endorsement.

### 6. ENSDF / NNDC

- ENSDF portal: <https://www.nndc.bnl.gov/ensdf/>.
- ENSDF citation guidance: <https://www.nndc.bnl.gov/ensdf/citations.pdf>
  (dated examples use Nuclear Data Sheets citations, or "From ENSDF database
  as of Month day, Year"). This is citation guidance, not a redistribution
  licence.
- ENSDF information page:
  <https://www.nndc.bnl.gov/ensdf/ensdf/ensdf-info.jsp> notes recent
  evaluations are published in *Nuclear Data Sheets* (Elsevier).
- GPL-3.0-or-later assessment: no explicit redistribution grant found.
  **EXCLUDE** direct ENSDF/NNDC bundling without written permission.

### 7. Crystallography Open Database (COD)

- COD home page: <https://www.crystallography.net/cod/>.
- Terms shown on the site: "All data in the COD and the database itself are
  dedicated to the public domain and licensed under the CC0 License. Users
  of the data should acknowledge the COD." The site links to
  <https://creativecommons.org/publicdomain/zero/1.0/>.
- GPL-3.0-or-later assessment: CC0-1.0 places no restrictions on reuse and is
  compatible with GPL-3.0-or-later. Acknowledgement of COD and original
  authors is requested and must be preserved in provenance.

### 8. NIST Chemistry WebBook / NIST SRD

- NIST Standard Reference Data public-law page:
  <https://www.nist.gov/srd/public-law>: "Standard Reference Data (SRD) are
  copyrighted by the U.S. Secretary of Commerce on behalf of the United
  States of America. All rights reserved. None of our SRD may be reproduced,
  stored in a retrieval system or transmitted, in any form or by any means,
  electronic, mechanical, photocopying, recording or otherwise, without prior
  permission."
- NIST Chemistry WebBook download page:
  <https://webbook.nist.gov/chemistry/download> notes: "CAS registry numbers
  are copyrighted by the American Chemical Society. Redistribution rights for
  CAS registry numbers are reserved by the American Chemical Society."
- GPL-3.0-or-later assessment: **EXCLUDE**. Do not bundle NIST WebBook/SRD 69
  data. This matches the specification's instruction not to bundle NIST
  WebBook data unless its terms clearly allow it.

## Conditions to carry into data packs

When approved data is imported, every `Source` record must include at least:

- source title and version/release;
- the URL or citation used;
- the licence identifier (for example `Apache-2.0`, `CC0-1.0`, or the USGS
  notice reference);
- the date accessed;
- attribution/notice requirements and modification notes where applicable.

The validator in `sim-data` requires each quantity to reference a declared
source carrying version and licence, and requires units, uncertainty (or
`not_stated`), and a valid temperature range. The schema does not replace
this licence audit; no data file may add a source that is not approved here.

## Open items for the owner

1. Approve, amend, or reject the proposed source list above.
2. Decide whether to seek written permission for CODATA, ENSDF/NNDC, LLNL
   `llnl.dat`, and MINTEQ data, or proceed without them.
3. If IAEA data is needed for M2, identify the exact datasets/API endpoints so
   their dataset-level notices can be checked before import.
4. Confirm acceptable attribution text for USGS, NASA, COD, and (if used)
   IAEA in the app's About/Data browser screens.
