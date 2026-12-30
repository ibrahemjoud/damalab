# DamaLab Data Licence Policy and Audit

Audit date: 2026-12-28
Owner licensing decision recorded: 2026-12-28
M1.5 data-foundation implementation authorized: 2026-12-28

**Status: Approved raw datasets imported.** This repository contains the
owner-approved, unmodified USGS PHREEQC 3.8.6-17100 files (`phreeqc.dat`,
`wateq4f.dat`, `pitzer.dat`, `NOTICE`), NASA CEA v3.3.4 files (`thermo.inp`,
`trans.inp`, `LICENSE.txt`, `NOTICE.txt`), the IAEA LiveChart
`ground_states` snapshot (`ground_states.csv`, `IAEA-TERMS-OF-USE.html`,
`IAEA-LiveChart-API-guide.html`), CHNOSZ v2.3.0 OBIGT organic aqueous
species (`organic_aq.csv`, `LICENSE`, `DESCRIPTION`), and the owner-directed
MIT-licensed CalebBell/thermo Joback parameter table (`joback.py`,
`LICENSE.txt`, `SOURCE.md`, used only for explicitly estimated structure-based
predictions) under `data/imported/`, each with a completed, owner-approved
`import-record.toml`. On 2026-12-30 the owner additionally directed pulling
and using three sources, now imported with their own owner-approved import
records: COD selected crystal-structure CIFs (CC0-1.0), one ORD Parquet shard
(CC-BY-SA-4.0), and NASA/JPL Evaluation 19 / JPL Publication 19-5 PDF (JPL
Open Repository metadata declares CC0-1.0; the PDF copyright notice is
preserved in NOTICE.txt). DamaLab-generated source-model/curated packs,
reference catalogs and per-source thermodynamic catalogs derived from those
files are stored separately under `data/generated/` with transformation
records. No other third-party scientific data is bundled. Other IAEA datasets
remain on hold pending dataset-specific review; not-approved sources are not
present. Any additional dataset requires a completed dataset check approved
by the owner before import. Licence-alternative research notes are recorded in
`docs/licence-alternatives.md`, and implementation limits are in
`docs/reference-datasets.md`.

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
4. **CHNOSZ v2.3.0 OBIGT organic aqueous species** — `organic_aq.csv` from
   tag `v2.3.0` (commit `e2c771e62c479196325b2f79c4e1ef609995b1fc`), approved
   by the owner on 2026-12-28 ("ok go with CHNOSZ v2.3.0") under the package's
   GPL-3.0-only terms, retaining the unmodified `LICENSE` and `DESCRIPTION`
   and attributing the source with Shock (1995) and CHNOSZ (Dick, 2019).

### Not approved

- LLNL databases
- MINTEQ databases
- ThermoChimie
- PubChem bulk datasets
- ENSDF / NNDC
- NIST Chemistry WebBook
- CODATA datasets without explicit redistribution permission

### Owner-directed additional imports (2026-12-30)

Owner instruction: "COD (crystal structures), Open Reaction Database,NASA/JPL
atmospheric kinetics (JPL Publication 19-5) Pull it and use this data".

- `cod-crystal-structures-2026-12-30` — three unmodified COD CIFs
  (`9007689` calcite, `9009005` fluorite, `9008597` chlorargyrite) retrieved
  2026-12-30; COD licence CC0-1.0 with required COD acknowledgement and
  author/journal citations preserved in each CIF and `SOURCE.md`.
- `open-reaction-database-2026-12-30` — one 90-reaction Parquet shard from
  `open-reaction-database/ord-data` commit
  `5274485bd65df23794517aef6a3f6e0ac982a8ce`; data licence CC-BY-SA-4.0;
  generated lookup catalog retains the licence/attribution and is not used as
  validated thermodynamic/kinetic solver parameters.
- `nasa-jpl-evaluation-19-2020` — unmodified JPL Publication 19-5 PDF
  (CL20-2849.pdf) from JPL Open Repository `hdl:2014/49199` version 2.1.
  Repository metadata declares CC0 1.0; the PDF title page also carries
  "Copyright 2019, California Institute of Technology ... All rights
  reserved." Both notices are preserved in NOTICE.txt for owner review.
  Only 13 clean Table 1B HOx rows were extracted; all retain raw printed
  values and PDF page numbers.

### IAEA update (2026-12-28)

- **IAEA nuclear datasets**: the owner approved IAEA data and instructed
  acquisition and use. A dataset-specific review was completed for the
  LiveChart `ground_states` API snapshot (retrieved 2026-12-28,
  extraction_date 2023-10-18), which is imported and used for M2. Other IAEA
  datasets (levels, gammas, decay_rads, beta spectra, fission yields, etc.)
  remain on hold and require their own dataset-specific review and owner
  approval before import.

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

Dataset checks for `usgs-phreeqc-3.8.6-17100`, `nasa-cea-v3.3.4`,
`iaea-livechart-ground-states-2023-10-18`, and `chnosz-v2.3.0-obigt-organic-aq`
are complete and owner-approved (2026-12-28). On 2026-12-30 the owner directed
COD crystal structures, the Open Reaction Database, and NASA/JPL Evaluation 19
(JPL Publication 19-5) to be pulled and used; their completed import records
are under `data/imported/` and verified by `damalab-cli verify-import`. Any
future import requires a completed `ImportRecord` approved by the owner.

M1.5 implements the machine-readable form of this template as
`sim_data::ImportRecord` (schema version 1, JSON Schema at
`schema/import-record.schema.json`). It validates dataset id, maintainer,
upstream location/version, accessed date, licence, references, attribution,
file paths/roles, lowercase 64-character SHA-256 hashes, explicit modification
status (`none` or documented records with original/derived values, method,
reason), explicit imported origin, reviewer/date, and owner approval fields.
`damalab-cli verify-import <record> --root <dir>` validates the record and
verifies every listed file's existence, path containment, and SHA-256 digest
offline and read-only. Five completed, owner-approved import records exist
under `data/imported/`; all pass `verify-import`.

## Imported datasets (completed checks, owner-approved 2026-12-28)

### `usgs-phreeqc-3.8.6-17100`

- Upstream: `https://water.usgs.gov/water-resources/software/PHREEQC/phreeqc-3.8.6-17100.tar.gz`
- Archive SHA-256: `b5c4a6dfea1a6bb6a3436857a50346bb943904a49582714494b4f1b1e54e64e1`
- Licence: USGS User Rights Notice; stored verbatim as `NOTICE`.
- Modifications: none (unmodified archive members).
- Import record: `data/imported/usgs-phreeqc-3.8.6-17100/import-record.toml`

| File | SHA-256 | Role |
| --- | --- | --- |
| `phreeqc.dat` | `59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10` | data |
| `wateq4f.dat` | `7816c92eadd28f7e4703efa467a038a197748cd38f410d81aa7909fde1c8912f` | data |
| `pitzer.dat` | `06ab2debc0cdb333598118df953165499c2f762a79de5f2df55dec6b78b02589` | data |
| `NOTICE` | `f5c97c1c0fea8c27096d3e7b298a627264a71683dc2debb374d07baaea168b34` | notice |

### `nasa-cea-v3.3.4`

- Upstream: `https://github.com/nasa/cea`, tag `v3.3.4`, commit `4c5c612efa2002a94e3a5a1f33b1674d55c65340`
- Licence: Apache-2.0; `LICENSE.txt` and `NOTICE.txt` stored verbatim.
- Modifications: none (unmodified tag-archive members). `thermo.lib` and
  `trans.lib` listed in `NOTICE.txt` are build-generated and are not present
  in the v3.3.4 source tree, so they were not imported.
- Import record: `data/imported/nasa-cea-v3.3.4/import-record.toml`

| File | SHA-256 | Role |
| --- | --- | --- |
| `thermo.inp` | `fa7746572952d74e249e818a82a35c113829742fb421a308e167185528884363` | data |
| `trans.inp` | `379c514a7f7638371d8d9254a1d653cd078084a9371061aa0b45c5a5c3334d41` | data |
| `LICENSE.txt` | `a60026be9384468d074c19425e552f1bb4a6f507f805e55a96fad586716168ed` | licence |
| `NOTICE.txt` | `03b64364559d540d97615c31675a69e8eb1965e30de8859a2f8c5c9a38ecb55e` | notice |

### `iaea-livechart-ground-states-2023-10-18`

- Upstream: `https://nds.iaea.org/relnsd/v1/data?fields=ground_states&nuclides=all`
- Upstream version: IAEA LiveChart Data Download API (v1), extraction_date 2023-10-18, retrieved 2026-12-28.
- Licence: IAEA Terms of Use (NUCLEUS); terms stored verbatim as
  `IAEA-TERMS-OF-USE.html`; API guide stored as `IAEA-LiveChart-API-guide.html`.
- Attribution: IAEA Nuclear Data Section, LiveChart of Nuclides; no IAEA
  endorsement implied. API guide lists third-party/source data (ENSDF April
  2022 snapshot, NUBASE2020, AME2020, RIPL, Betashape 2.2, JEFF 3.1.1).
- Modifications: none (unmodified CSV snapshot; 3,386 nuclide rows, 55 columns).
- Import record: `data/imported/iaea-livechart-ground-states-2023-10-18/import-record.toml`

| File | SHA-256 | Role |
| --- | --- | --- |
| `ground_states.csv` | `8aee5dc431af1e35fcb49746387b83e927b3c300e7787defbda621a08212c795` | data |
| `IAEA-TERMS-OF-USE.html` | `448b68d527e601ce8933724d81b4b027b7994300e55faa72accede86d9d3fac1` | licence |
| `IAEA-LiveChart-API-guide.html` | `06ee6d272445353816ff112845d348382fd8a9566db2fd82abe1e2bb020a46c6` | reference |

### `chnosz-v2.3.0-obigt-organic-aq`

- Upstream: `https://github.com/jedick/CHNOSZ/tree/v2.3.0/inst/extdata/OBIGT`
- Upstream version: CHNOSZ v2.3.0, tag `v2.3.0`, commit `e2c771e62c479196325b2f79c4e1ef609995b1fc`, retrieved 2026-12-28.
- Licence: GPL-3.0-only (CHNOSZ `DESCRIPTION` declares `GPL-3`; unmodified
  GPLv3 `LICENSE` retained). DamaLab code remains GPL-3.0-or-later; this
  imported dataset retains its own GPL-3.0-only licence and notices.
- Attribution: CHNOSZ copyright Jeffrey Dick and contributors. Retain
  `LICENSE` and `DESCRIPTION`; acknowledge CHNOSZ and cite Shock (1995) in
  products using these values.
- Source references: Shock, E.L., 1995, Organic acids in hydrothermal
  solutions: standard molal thermodynamic properties of carboxylic acids and
  estimates of dissociation constants at high temperatures and pressures:
  American Journal of Science, v. 295, no. 5, p. 496–580,
  doi:10.2475/ajs.295.5.496; Dick, J.M., 2019, CHNOSZ: Thermodynamic
  calculations and diagrams for geochemistry: Frontiers in Earth Science,
  v. 7, article 180, doi:10.3389/feart.2019.00180.
- Modifications: none. The unmodified CSV has 640 aqueous organic species
  with 22 columns including Gibbs energy, enthalpy, entropy, heat capacity,
  molar volume, HKF parameters and charge in calorie units. M3 curation
  selects `acetic acid` (line 63) and `acetate` (line 88) and derives the
  acetic-acid dissociation `log10 K` from their source Gibbs energies in the
  generated curated pack; the raw file is retained.
- Import record: `data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml`

| File | SHA-256 | Role |
| --- | --- | --- |
| `organic_aq.csv` | `a35443760846d1fdba5c95857467b7fb7dc23c357b9d75ab6dd5a1f70464e8a8` | data |
| `LICENSE` | `3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986` | licence |
| `DESCRIPTION` | `40cc092175341578f9394afa6e9cbfef569d203a1f7c6e8e12bc742a5d3daae0` | reference |

### Generated source-model packs (derived, 2026-12-28)

These are DamaLab-generated packs under `data/generated/` (currently schema
v12; legacy v11/v12 accepted). They
carry `origin = generated`, a `Source` with `origin = imported` preserving the
original licence/attribution, and a `transformations` record containing the
input file name, SHA-256, parser method, reason, and `original_retained =
true`. Every model record carries a `source_line` pointing into the unmodified
raw file.

- `data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-pitzer-dat/pack.json`
- `data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json`
- `data/generated/nasa-cea-v3.3.4-trans-inp/pack.json`
- `data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`

M4 adds one curated precipitation-stage generated pack derived from the
approved `wateq4f.dat` file:

- `data/generated/damalab-m4-agcl-davies-25c/pack.json` — selects
  `wateq4f.dat` aqueous Ag+/Na+/Cl-/NO3-/OH- and silver-chloride/nitrate/
  hydroxide complex records plus the Cerargyrite (AgCl) phase (`AgCl = Ag+ +
  Cl-`, log_k -9.75, line 3046), retaining the USGS source/licence and original
  `wateq4f.dat` hash. Source `-gamma` parameters are retained in raw data but
  not used; DamaLab applies Davies to all ions. PHREEQC-derived records retain
  `accuracy = unknown`; only 298.15 K and 1 bar are enabled. Redox and heat
  are not in this stage. No new third-party data was added.

M4 adds one curated fixed-volume gas-stage generated pack derived from the
approved `phreeqc.dat` file:

- `data/generated/damalab-m4-co2-gas-davies-25c/pack.json` — selects
  `phreeqc.dat` water autoprotolysis (line 212), carbonate species HCO3- and
  CO2(aq) (lines 233 and 240) and the `CO2(g)` gas component (`CO2(g) = CO2`,
  line 1204, analytical logK retained), with H+/OH-/CO3-2 basis records and
  H2O molar mass from PHREEQC gfw lines 13/17. Source `-delta_h` values
  (lines 233, 240, 1204) are retained as reaction enthalpies; water
  autoprotolysis enthalpy is derived from the PHREEQC analytical logK
  expression at 298.15 K (derivation documented in the generated pack). The
  solvent H2O(L) molar heat capacity (`75.350557 J/(mol K)`) is evaluated at
  298.15 K from the approved NASA CEA `thermo.inp` H2O(L) polynomial interval
  (species line 12481 / interval line 12483, 273.15–373.15 K), retaining the
  NASA source (Apache-2.0, notice/licence in `data/imported/nasa-cea-v3.3.4/`)
  and transformation hash. Source Peng-Robinson parameters (t_c, p_c, omega)
  are retained in raw data but not used: the curated model treats CO2(g) as
  an ideal gas in a fixed-volume headspace with f = p/(1 bar) and applies
  Davies to all ions. Source `accuracy = unknown`; only 298.15 K and 1 bar
  are enabled. No new third-party data was added.

M4 adds one curated redox-stage generated pack derived from the approved
`phreeqc.dat` file:

- `data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json` — selects
  `phreeqc.dat` water, O2(aq) (from O(0) master species and redox reaction
  line 218), O2(g) (line 1217), Cl- and 20 aqueous Fe(II)/Fe(III) species
  (master species lines 24/26; hydrolysis/chloride species lines 489–555),
  plus a derived balanced reaction `4Fe+2 + O2(aq) + 4H+ = 4Fe+3 + 2H2O`
  with `log10 K = 4*(-13.02) - (-86.08) = 34.0` from source log_k lines 520
  and 218 (derivation documented in the pack; no electron species is added).
  Redox metadata marks Fe/O2 enabled for equilibrium only (timing Unknown) and
  explicitly disables nitrogen, sulfur and carbon couples with visible notes
  because no sourced kinetic rate law is available. The disabled-couple policy
  is attributed to the generated project source `damalab-m4-redox-policy`
  (GPL-3.0-or-later; not imported data). Source `-gamma` parameters are not
  used (Davies for all ions); only 298.15 K and 1 bar are enabled. Approved
  `wateq4f.dat` was also checked for missing Fe-chloride enthalpies and also
  lacks `-delta_h` for FeCl+, FeCl2+ and FeCl3, so no further source was used
  and Fe/O2 heat remains unavailable. No new third-party data was added.

M3 adds one curated generated pack derived from the approved PHREEQC and
CHNOSZ files and explicit project model assumptions:

- `data/generated/damalab-m3-aqueous-davies-25c/pack.json` — selects
  `phreeqc.dat` water autoprotolysis (line 212), HCl association (line 228),
  and Na+ spectator (line 90) records and CHNOSZ `organic_aq.csv` acetic acid
  (line 63) and acetate (line 88) records, retaining the USGS and CHNOSZ
  source/licences and original file hashes. The acetic-acid dissociation
  `log10 K` is explicitly derived from the CHNOSZ Gibbs energies with
  `G(H+,aq)=0` standard-state convention and documented in the record note;
  original values remain unchanged in the raw file. It adds a generated
  `damalab-m3-model-assumptions` source for Davies A = 0.509 and the
  0.5 mol/kg warning threshold at 25 °C (estimated project assumptions, not
  imported data). PHREEQC- and CHNOSZ-derived records retain
  `accuracy = unknown` because the upstream files supply no per-record accuracy
  labels; only 298.15 K and 1 bar are enabled. The dataset includes no
  unapproved third-party data.

M5 added schema v9's optional kinetics block but no new generated or imported
dataset. Approved PHREEQC `RATES` programs remain source-faithful Basic-script
records; they were not reinterpreted as production rate laws, and M5 solver
verification uses clearly marked synthetic fixtures only.

### `calebbell-thermo-joback-2026-12-29` (owner-directed estimation parameters)

- Upstream: `https://raw.githubusercontent.com/CalebBell/thermo/master/thermo/group_contribution/joback.py`, retrieved 2026-12-29 (master branch snapshot of the `JOBACK_GROUPS` table).
- Licence: MIT (Caleb Bell); `LICENSE.txt` retained verbatim; see `SOURCE.md`.
- Files: `joback.py` (SHA-256 `3e844f8bf69a324bfb49461575ce9c59393b2c746cd85ba98c794e0b1857089d`), `LICENSE.txt`, `SOURCE.md`.
- Modifications to raw file: none. The 41 group parameter rows are mechanically extracted into `crates/sim-data/src/joback_data.rs` with attribution; values are used only for explicitly `estimated` Joback predictions, never presented as measured data. Underlying method: Joback & Reid (1987) doi:10.1080/00986448708960487.
- Approval: owner message `4-ok` approving the universal-chemistry design including pure-Rust estimation using the MIT `thermo` parameter table (2026-12-29); import record completed and owner-approved 2026-12-29.

M6 adds one combined generated lab pack derived solely from those approved
curated packs:

- `data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json` — merged M3
  aqueous acid/base, M4 AgCl precipitation, M4 CO2 gas/heat and M4 Fe/O2
  redox models for the free-form virtual bench, reproducible via
  `damalab-cli curate m6-lab`. It adds conservation-component metadata
  (`C_org` for acetic acid/acetate) so the disabled carbon redox couple stays
  disabled while organic acid and inorganic carbon/CO2 coexist; all original
  sources, licences, notices, transformation hashes and attributions are
  retained. It also includes selected Ca/K/F species and calcite/fluorite
  phases from the same approved `phreeqc.dat` source pack. No new
  third-party data was added.

The universal-chemistry layer adds five generated per-source catalogs under
`data/generated/catalogs/` (full approved `phreeqc.dat`, `wateq4f.dat`,
`pitzer.dat`, NASA CEA `thermo.inp`, and CHNOSZ OBIGT) plus schema v13
generated model slices (legacy v11/v12 accepted). These are mechanical conversions of the already
approved imported datasets and retain all original sources, licences,
attribution, line numbers and transformation records; no new third-party
scientific dataset was added beyond the MIT Joback table documented above.

The six source-converted packs preserve source-faithful model records (PHREEQC species,
phases, Pitzer/gas/mean-gamma parameters and RATES programs; NASA CEA thermo
and transport records; IAEA ground-state nuclide records with half-lives,
decay modes/percentages and Q-values), not all solver-curated scalar
quantities. All eleven generated packs are embedded in the GUI for offline
browsing; the IAEA pack powers the Decay Lab and the curated M3 pack powers
the Equilibrium Lab. Original licence/notice files remain in
`data/imported/` for distribution. They inherit
no new third-party rights; the underlying imported files remain under their
original licences. Values are unchanged from the source text (for example,
NASA's unusual non-monotonic thermo interval bounds are preserved, and the
duplicate transport species entries are preserved in order); record accuracy
is `unknown` because the source files do not state per-record accuracy labels.

## Approved-in-principle sources

| Source | Owner decision | Current status |
| --- | --- | --- |
| Crystallography Open Database (COD) | Approved in principle; owner-directed import 2026-12-30 | Imported selected CIFs as `cod-crystal-structures-2026-12-30` (CC0-1.0; acknowledgement and citations preserved) |
| NASA CEA datasets | Approved in principle | Imported 2026-12-28 as `nasa-cea-v3.3.4` (Apache-2.0; `LICENSE.txt`/`NOTICE.txt` retained; hashes and references in import record) |
| USGS PHREEQC: `phreeqc.dat`, `wateq4f.dat`, `pitzer.dat` | Approved in principle | Imported 2026-12-28 as `usgs-phreeqc-3.8.6-17100` (USGS User Rights Notice retained; hashes and references in import record) |
| CHNOSZ v2.3.0 OBIGT (`organic_aq.csv`) | Owner approved 2026-12-28 | Imported as `chnosz-v2.3.0-obigt-organic-aq` under GPL-3.0-only with `LICENSE`/`DESCRIPTION` retained, Shock (1995) attribution, and hashes in the import record |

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
| IAEA nuclear datasets | LiveChart `ground_states` snapshot approved and imported 2026-12-28; other IAEA datasets on hold | Only the checked `ground_states` endpoint snapshot may be used; other IAEA datasets require dataset-specific review and owner approval |

## Separation of imported and generated data

- Imported scientific data is kept under a dedicated imported-data area
  (`data/imported/<dataset-id>/`) with its original files, original
  licence/notice, references, and import record (including SHA-256 hashes and
  upstream version). Imported files are treated as read-only source records.
  `.gitattributes` marks the area `-text` so exact bytes and hashes remain
  stable across platforms. Only the four owner-approved imported datasets
  listed above are present; generated packs derived from them are kept
  separately under `data/generated/` with transformation records.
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

### 5. IAEA Nuclear Data Section / LiveChart — approved for imported `ground_states` snapshot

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
- Decision: originally **on hold**. On 2026-12-28 the owner approved IAEA data
  and instructed acquisition and use. Dataset-specific check completed for the
  exact `fields=ground_states&nuclides=all` CSV snapshot (extraction_date
  2023-10-18, retrieved 2026-12-28; URL, hashes, terms, API guide, references,
  and attribution recorded in its `ImportRecord`). The terms require
  acknowledgement of the IAEA and prohibit stating or implying IAEA
  endorsement; the API guide notes ENSDF/NUBASE/AME/RIPL/Betashape/JEFF data
  sources and IAEA terms note databases may contain third-party data. Only
  this ground-state snapshot is approved/imported; other IAEA datasets remain
  on hold pending their own review.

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
- Decision: **approved in principle** under CC0-1.0. On 2026-12-30 the owner
  directed pulling and using COD; three selected CIFs (9007689, 9008597,
  9009005) were imported with completed owner-approved record
  `data/imported/cod-crystal-structures-2026-12-30/import-record.toml`.
  COD acknowledgement and author/journal citations are preserved; exact hashes
  are in the import record.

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

1. The raw USGS, NASA and IAEA `ground_states` datasets are imported and
   hash-verified, and source-faithful generated packs now exist under
   `data/generated/` with transformation records and tests. The IAEA
   ground-state pack is used by the M2 decay engine/CLI. Before broader
   solver use, full mechanical catalogs now convert approved PHREEQC/NASA/
   CHNOSZ records into normalized solver records with explicit provenance,
   and schema v13 supports NASA polynomial/Gibbs models, Pitzer parameters,
   optional species structure references and optional reaction metadata
   (legacy v11/v12 accepted).
   Unsupported records (pseudo-elements, unsupported hydrate formulas,
   exchange/surface/RATES, charged CEA gas species in the neutral gas slice)
   are documented in catalog exclusion reports. Additional datasets
   (including other IAEA endpoints or other PHREEQC/NASA files) require a
   completed `ImportRecord` approved by the owner before import.
2. Confirm the final attribution text shown in the app's About/Data browser
   screens for USGS PHREEQC, NASA CEA, IAEA LiveChart, COD, ORD and NASA/JPL;
   attribution wording in the current import records is preserved but final UI
   display wording remains subject to owner review. The JPL PDF copyright
   notice conflicts with the repository CC0 metadata and is explicitly flagged
   for owner review.
3. Crystallography Open Database: selected solid-phase CIFs imported
   2026-12-30 under owner direction; used only as crystal-structure references
   matched to existing solid phases, not as thermodynamic data.
4. The IAEA LiveChart `ground_states` snapshot is imported and used by M2;
   it contains ground states only (no isomers/excited levels), and other IAEA
   endpoints (levels, gammas, decay_rads, beta spectra, fission yields) remain
   on hold. Direct ENSDF/NNDC acquisition is still not approved. Additional
   IAEA datasets require exact endpoint, version, hashes, terms review, and
   owner approval.
5. Reconcile the untracked `AGENTS.md`/agent-pack status wording with this
   recorded decision (owner approval required before editing/committing them).

**No additional scientific dataset may be imported until its individual
dataset check is completed and approved by the owner.**

## Game-bench sound assets (non-scientific, CC0-1.0)

The optional cosmetic sound cues under `crates/sim-view/assets/sounds/` are
original WAV files generated for DamaLab by the project author on 2026-12-30
(simple synthesized tones/noise; no third-party recordings or samples were
used). They are dedicated to the public domain under **CC0-1.0**
(<https://creativecommons.org/publicdomain/zero/1.0/>), which is compatible
with the project's GPL-3.0-or-later code licence. Files:

- `clink.wav` — short glass/jar clink cue (9,746 bytes)
- `fizz.wav` — short bubbly fizz cue (24,298 bytes)
- `hiss.wav` — short pouring hiss cue (21,212 bytes)
- `*.wav.b64` — base64 copies of the same files for the offline web build

These assets are game cosmetics, not scientific data, and are off by default.
