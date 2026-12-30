# Licence alternatives and reference-dataset audit

Date: 2026-12-30. Owner subsequently instructed importing/using COD crystal
structures, the Open Reaction Database and NASA/JPL Evaluation 19 (JPL
Publication 19-5); those imports and their limits are recorded in
`docs/reference-datasets.md` and `DATA_LICENSES.md`. Every future import still
requires an exact dataset/file/version check, SHA-256 hashes, preserved
licence/notice files and explicit owner approval.

## Already-approved sources that can be extended only with approval

- **USGS PHREEQC 3.8.6-17100** (`usgs-phreeqc-3.8.6-17100`): the existing
  approved release contains additional databases beyond the three imported
  files (`phreeqc.dat`, `wateq4f.dat`, `pitzer.dat`). Any additional file (for
  example a SIT database if present in the exact release) requires its own
  file inspection, hash, import-record update and owner approval. Not imported.
- **CHNOSZ v2.3.0 OBIGT** (`chnosz-v2.3.0-obigt-organic-aq`): the approved
  repository version contains other OBIGT tables beyond `organic_aq.csv`.
  Additional files require exact file/hash/licence verification and owner
  approval. Not imported.
- **NASA CEA v3.3.4**: `thermo.inp` and `trans.inp` are already imported and
  converted. No kinetic rate laws are provided by NASA CEA.
- **CalebBell/thermo MIT table**: only the owner-directed Joback group table
  is approved; other tables in that package are not automatically covered.
- **IAEA LiveChart**: only the imported `ground_states` snapshot is approved;
  other endpoints remain on hold.

## Candidate alternatives requiring review before any import

| Candidate | Observed licence/terms | Scientific scope | Status |
| --- | --- | --- | --- |
| **NASA/JPL Chemical Kinetics and Photochemical Data for Use in Atmospheric Studies**, JPL Publication 19-5 / Evaluation 19 (`hdl:2014/49199`) | JPL Open Repository record lists **CC0 1.0**; PDF title page also carries a Copyright 2019 Caltech “All rights reserved” notice, preserved and flagged in NOTICE.txt. | Atmospheric gas-phase reaction rate recommendations, photochemical cross sections, heterogeneous and some thermochemical data. | **Imported 2026-12-30 under owner direction** (Table 1B HOx 13 rows parsed; PDF archived). Not a solution-phase kinetics database. |
| **Open Reaction Database (ORD) data** (`open-reaction-database/ord-data`) | Data: **CC-BY-SA-4.0**; scripts/tools: **Apache-2.0**. ShareAlike attribution obligations apply to adapted data. | Structured organic reaction records, conditions and outcomes; not a curated thermodynamic/kinetic parameter table. | **Imported 2026-12-30 under owner direction** (one 90-reaction shard; catalog retains CC-BY-SA-4.0 attribution/share-alike). Lookup/reference only, not solver parameters. |
| **GRI-Mech 3.0** (`combustion.berkeley.edu/gri-mech/version30`) | Release README carries a legal/disclaimer notice; no clear standard open-source/data licence was established in the reviewed page. Cantera documentation also warns example mechanism files are illustrative and original authors are not granting licences. | Natural-gas combustion elementary mechanism (53 species, 325 reactions). | **Hold / not approved.** Would require explicit permission or a clarified licence; not imported. |
| **IUPAC atmospheric kinetic evaluations** | Licence/redistribution terms were not established from a primary data record in this review. | Atmospheric kinetic data. | **Hold pending primary licence verification.** |
| **NIST Chemistry WebBook / NIST Chemical Kinetics Database** | Not approved in `DATA_LICENSES.md`; public web access is not redistribution permission. | Thermochemistry / kinetics. | **Not approved; do not import.** |
| **NIST/JANAF thermochemical tables** | Not separately approved; NIST redistribution terms require verification. | Thermochemistry. | **Hold pending licence verification.** |
| **Burcat thermochemical database** | Terms were not established from a primary licence record in this review. | Ideal-gas thermochemistry for combustion. | **Hold pending licence verification.** |

## Decision status

The owner directed COD, ORD and NASA/JPL Evaluation 19 imports on 2026-12-30;
see `docs/reference-datasets.md` for exact files, hashes, licences, uses and
limits. Production aqueous/general kinetics, SIT parameters, surface/exchange
data and other specialist datasets remain gated. The JPL atmospheric
evaluation is gas-phase only and the ORD shard is a literature-reported
reaction lookup, not validated solver parameters.

## Primary links reviewed

- NASA/JPL Open Repository record: <https://dataverse.jpl.nasa.gov/dataset.xhtml?persistentId=hdl%3A2014%2F49199>
- NASA/JPL Data Evaluation: <https://science.jpl.nasa.gov/projects/data-evaluation>
- Open Reaction Database data licence: <https://github.com/open-reaction-database/ord-data/blob/main/LICENSE>
- Open Reaction Database docs: <https://docs.open-reaction-database.org/en/latest/overview.html>
- GRI-Mech 3.0 release: <http://combustion.berkeley.edu/gri_mech/version30/text30.html>
- Cantera example-data licensing notice: <https://github.com/Cantera/cantera-example-data>
