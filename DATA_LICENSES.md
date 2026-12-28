# DamaLab Data Licence Policy and Audit

Audit date: 2026-12-28
Owner licensing decision recorded: 2026-12-28
M1.5 data-foundation implementation authorized: 2026-12-28

**Status: No third-party scientific data is bundled in this repository.**
This revision records the owner's licensing decision, the mandatory data
handling rules, and the owner's authorization of M1.5 (scientific data
foundation). The owner authorized implementing this policy, the dataset-check
record format, and the imported-vs-generated separation. Approval in principle
and M1.5 authorization are **not** import permission: no individual dataset
check has been completed, so the import gate remains **CLOSED**. No dataset
may be imported until its completed dataset check is approved by the owner.

The audit is based on each source's own published terms; secondary summaries
were not used as the basis for a decision.

## Owner licensing decision (2026-12-28)

### Approved in principle

1. **Crystallography Open Database (COD)** — CC0-1.0.
2. **NASA CEA datasets** — retaining Apache-2.0 licensing and the required
   `LICENSE` and `NOTICE` files.
3. **USGS-authored PHREEQC databases** — `phreeqc.dat`, `wateq4f.dat`, and
   `pitzer.dat`, subject to recording exact versions, SHA-256 hashes, original
   references, and required notices.

### Not approved

- LLNL databases
- MINTEQ databases
- ThermoChimie
- PubChem bulk datasets
- ENSDF / NNDC
- NIST Chemistry WebBook
- CODATA datasets without explicit redistribution permission

### On hold

- **IAEA nuclear datasets** remain on hold pending dataset-specific licensing
  review.

## Mandatory requirements

These requirements apply to every dataset even where the source is approved
in principle:

1. **Preserve original dataset licences independently of DamaLab's GPL
   licence.** DamaLab code is GPL-3.0-or-later. Imported datasets remain under
   their original licences; they are not relicensed as GPL. Original licence
   and notice files must accompany the imported data and be retained in
   distributions.
2. **Record SHA-256 hashes and upstream versions.** Every imported file must
   have its SHA-256 hash and upstream release/tag/commit recorded in the
   import record. Hashes must be of the unmodified source file as obtained.
3. **Preserve scientific references and attribution.** Record the original
   publication/reference, authors, title, DOI/URL where available, and any
   attribution text required by the source.
4. **Never silently modify imported scientific values.** Imported values must
   be preserved as supplied. If any transformation or normalization is
   required, it must be explicit and documented (original value, derived
   value, method, and reason), with the original retained. No silent
   corrections, edits, or roundings are permitted.
5. **Separate imported data from DamaLab-generated or calculated data.**
   Imported datasets must be kept in a distinct, read-only import area with
   their original files, licences, notices, references, and import manifest.
   Data generated or calculated by DamaLab must live in a separate area and be
   labelled as generated/calculated; it must never be mixed into or overwrite
   imported datasets.
6. **No scientific data import until individual dataset checks are complete.**
   Each dataset must have a completed dataset check record (template below)
   before it is imported.

## Import gate and dataset check template

A dataset is eligible for import only after all of the following are recorded
and reviewed:

| Field | Required content |
| --- | --- |
| Dataset ID | Stable identifier for the dataset and pack |
| Source / maintainer | Originating organisation and authors |
| Upstream location | Repository URL, release page, or dataset URL |
| Upstream version | Release/tag/commit (or exact snapshot date if no version) |
| Files | Every imported file with SHA-256 hash |
| Original licence | Licence identifier and stored copy of the original licence/notice |
| References / attribution | Scientific citation and required acknowledgement text |
| Access date | Date obtained |
| Modifications | `none`, or a complete documented list of transformations with original and derived values; silent changes prohibited |
| Origin | Marked as imported data |
| Check completed | Reviewer/date confirming this dataset check |

Individual dataset checks for the approved-in-principle sources are **not yet
complete**. No data may be imported until those checks are recorded in a
completed `ImportRecord` and approved by the owner.

M1.5 implements the machine-readable form of this template as
`sim_data::ImportRecord` (schema version 1, JSON Schema at
`schema/import-record.schema.json`). It validates dataset id, maintainer,
upstream location/version, accessed date, licence, references, attribution,
file paths/roles, lowercase 64-character SHA-256 hashes, explicit modification
status (`none` or documented records with original/derived values, method,
reason), explicit imported origin, reviewer/date, and owner approval fields.
`damalab-cli verify-import <record> --root <dir>` validates the record and
verifies every listed file's existence, path containment, and SHA-256 digest
offline and read-only. **No real import record or completed dataset check has
been created.**

## Approved-in-principle sources

| Source | Owner decision | Conditions before import |
| --- | --- | --- |
| Crystallography Open Database (COD) | Approved in principle | CC0-1.0; preserve COD/authors acknowledgement; complete dataset check with SHA-256, upstream version, and references |
| NASA CEA datasets | Approved in principle | Retain Apache-2.0 licence and required NASA `NOTICE`; record exact upstream release/commit, file hashes, and NASA TP-2002-211556 attribution |
| USGS PHREEQC: `phreeqc.dat`, `wateq4f.dat`, `pitzer.dat` | Approved in principle | Retain USGS User Rights Notice; record exact file versions, SHA-256 hashes, original references, modification notices where applicable, and attribution; complete dataset check |

### Not approved

| Source | Owner decision | Effect |
| --- | --- | --- |
| LLNL databases (`llnl.dat`, LLNL data) | Not approved | Must not be imported or bundled |
| MINTEQ databases (`minteq*.dat`, MINTEQ data) | Not approved | Must not be imported or bundled |
| ThermoChimie (`sit.dat`, ThermoChimie data) | Not approved | Must not be imported or bundled |
| PubChem bulk datasets | Not approved | Must not be imported or bundled |
| ENSDF / NNDC | Not approved | Must not be imported or bundled |
| NIST Chemistry WebBook (SRD 69) | Not approved | Must not be imported or bundled |
| CODATA datasets | Not approved without explicit redistribution permission | Must not be imported unless explicit permission is obtained and recorded |

### On hold

| Source | Owner decision | Effect |
| --- | --- | --- |
| IAEA nuclear datasets | On hold | Must not be imported until dataset-specific licensing review is completed and recorded |

## Separation of imported and generated data

- Imported scientific data is kept under a dedicated imported-data area
  (`data/imported/<dataset-id>/`) with its original files, original
  licence/notice, references, and import record (including SHA-256 hashes and
  upstream version). Imported files are treated as read-only source records.
  `.gitattributes` marks the area `-text` so exact bytes and hashes remain
  stable across platforms. No imported data exists yet.
- DamaLab-generated or calculated results are stored separately
  (`data/generated/<pack-id>/`) and marked as generated/calculated with their
  method, accuracy label, and inputs. They are never stored in, or presented
  as, imported source data.
- M1.5 schema v2 enforces the structural separation: `PackMetadata.origin` and
  `Source.origin` distinguish `synthetic_fixture`, `imported`, and `generated`;
  imported packs contain exactly one imported source and must match its
  licence (never relabelled GPL), imported values cannot carry derivations,
  generated-pack values require derivation records (method, reason, declared
  inputs, and weakest-label accuracy propagation), and derivations of imported
  source values must retain the original value. Synthetic fixtures must not
  claim `Measured` accuracy. The validator cannot make legal judgements or
  verify scientific correctness; human dataset checks and owner approval
  remain mandatory.
- No provider allow-list is hardcoded in code (it would go stale); the
  approved/not-approved/on-hold disposition remains in this document, and
  imported sources must be linked to a completed `ImportRecord` identified by
  `dataset_id`. The track record of which records have been approved is owned
  by the owner.

## Audit evidence per source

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
  conditions. Store the USGS notice with the copied data and record any
  modifications.

**Approved databases.** Only the following USGS-authored PHREEQC databases
are approved in principle: `phreeqc.dat`, `wateq4f.dat`, and `pitzer.dat`.
The rest of the PHREEQC `database/` collection is not approved:

| PHREEQC database file | Origin noted in file / distribution | Owner decision |
| --- | --- | --- |
| `phreeqc.dat` | USGS PHREEQC distribution; references published data (Appelo, Parkhurst, Post; Laliberté; etc.) | Approved in principle; dataset check required |
| `wateq4f.dat` | USGS WATEQ4F/PHREEQC distribution; includes revised arsenic data (Archer & Nordstrom 2002) | Approved in principle; dataset check required |
| `pitzer.dat` | USGS PHREEQC distribution | Approved in principle; dataset check required |
| `llnl.dat` | Data from LLNL `thermo.com.V8.R6.230` (Jim Johnson, LLNL), converted by Greg Anderson/David Parkhurst | **Not approved** |
| `minteq.v4.dat` | MINTEQA2/MINTEQ version 4 derived file | **Not approved** |
| `sit.dat` | ThermoChimie database v12a (Andra/NWS/ONDRAF), external database | **Not approved** |
| Other files (`Amm.dat`, `ColdChem.dat`, `THEREDA_*`, `iso.dat`, `llnl-organics`, `Tipping_Hurley.dat`, etc.) | Mixed external origins | **Not approved** |

- Reference version noted during this audit: the PHREEQC 3 distribution page
  lists 3.8.6-17100; database headers were inspected from the USGS-coupled
  PHREEQC repository (<https://github.com/usgs-coupled/phreeqc3>) on
  2026-12-28. The exact file versions and SHA-256 hashes must be recorded in
  the dataset check before import.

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
  including the NASA notice text, in distributions. Imported NASA datasets
  retain Apache-2.0; DamaLab's GPL licence does not replace it.

### 3. CODATA — not approved without explicit permission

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
- Decision: **not approved** without explicit redistribution permission.
  Do not import or bundle CODATA datasets.

### 4. PubChem — not approved for bulk datasets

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
- Decision: **PubChem bulk datasets are not approved.** Do not import or
  bundle PubChem bulk data.

### 5. IAEA Nuclear Data Section / LiveChart — on hold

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
- LiveChart API documentation:
  <https://www-nds.iaea.org/relnsd/vcharthtml/api_v0_guide.html>.
- Decision: **on hold.** Do not import any IAEA dataset until a
  dataset-specific licensing review is completed. If approved later, record
  exact datasets/API endpoints, attribution, any dataset-specific notices,
  and ensure no implication of IAEA endorsement.

### 6. ENSDF / NNDC — not approved

- ENSDF portal: <https://www.nndc.bnl.gov/ensdf/>.
- ENSDF citation guidance: <https://www.nndc.bnl.gov/ensdf/citations.pdf>
  (dated examples use Nuclear Data Sheets citations, or "From ENSDF database
  as of Month day, Year"). This is citation guidance, not a redistribution
  licence.
- ENSDF information page:
  <https://www.nndc.bnl.gov/ensdf/ensdf/ensdf-info.jsp> notes recent
  evaluations are published in *Nuclear Data Sheets* (Elsevier).
- Decision: **not approved.** Do not import or bundle ENSDF/NNDC data
  without written permission.

### 7. Crystallography Open Database (COD) — approved in principle

- COD home page: <https://www.crystallography.net/cod/>.
- Terms shown on the site: "All data in the COD and the database itself are
  dedicated to the public domain and licensed under the CC0 License. Users
  of the data should acknowledge the COD." The site links to
  <https://creativecommons.org/publicdomain/zero/1.0/>.
- Decision: **approved in principle** under CC0-1.0. Preserve COD and
  author acknowledgement, record upstream versions and SHA-256 hashes, and
  complete the dataset check before import.

### 8. NIST Chemistry WebBook / NIST SRD — not approved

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
- Decision: **not approved.** Do not bundle NIST WebBook/SRD 69 data.

## Relationship of DamaLab's GPL licence to data

DamaLab source code and original DamaLab-generated material are licensed
GPL-3.0-or-later. Imported datasets are separate works under their own
licences (for example, NASA CEA data remains Apache-2.0 and COD data remains
CC0-1.0). Distributions must retain the original licence and notice files for
imported data alongside the DamaLab GPL licence. Imported values must never be
relabelled as GPL-licensed DamaLab-generated data.

## Open items

1. Complete individual dataset checks (in `ImportRecord` form) for the
   approved-in-principle files: exact upstream release/tag/commit, per-file
   SHA-256 hashes of unmodified files, verbatim licence/notice copies,
   scientific references, attribution, modification status, and third-party
   content review. Priority: USGS `phreeqc.dat`, `wateq4f.dat`, `pitzer.dat`;
   then NASA CEA data files. Owner approval of each exact dataset/version is
   still required before any import.
2. Confirm the final attribution text shown in the app's About/Data browser
   screens for USGS PHREEQC, NASA CEA, and (if used) COD.
3. Crystallography Open Database: approved in principle (CC0-1.0), but not
   needed for v1 water-chemistry/decay acceptance tests; defer its dataset
   check until crystallographic data is required, unless the owner directs
   otherwise.
4. IAEA nuclear datasets remain on hold; identify exact datasets/API
   endpoints if dataset-specific licensing review is wanted. ENSDF/NNDC is not
   approved. M2 production nuclear data is blocked; M2 may use clearly marked
   synthetic fixtures only unless an exact nuclear dataset is reviewed and
   approved.
5. Reconcile the untracked `AGENTS.md`/agent-pack status wording with this
   recorded decision (owner approval required before editing/committing them).

**Until each individual dataset check is completed and approved by the owner,
no scientific data will be imported.**
