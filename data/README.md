# DamaLab data areas

Currently imported (owner-approved 2026-12-28; additional owner-directed imports 2026-12-30, unmodified raw files):

- `data/imported/usgs-phreeqc-3.8.6-17100/` — USGS PHREEQC `phreeqc.dat`,
  `wateq4f.dat`, `pitzer.dat`, `NOTICE`, and `import-record.toml`.
- `data/imported/nasa-cea-v3.3.4/` — NASA CEA `thermo.inp`, `trans.inp`,
  `LICENSE.txt`, `NOTICE.txt`, and `import-record.toml`.
- `data/imported/iaea-livechart-ground-states-2023-10-18/` — IAEA LiveChart
  `ground_states.csv`, `IAEA-TERMS-OF-USE.html`,
  `IAEA-LiveChart-API-guide.html`, and `import-record.toml`.
- `data/imported/chnosz-v2.3.0-obigt-organic-aq/` — CHNOSZ v2.3.0
  `organic_aq.csv` (OBIGT aqueous organic species), `LICENSE` (GPL-3),
  `DESCRIPTION`, and `import-record.toml`.

- `data/imported/<dataset-id>/` holds unmodified upstream files, original
  licence/notice files, references, and a completed `import-record.toml`/`.json`.
  Imported files are read-only source records and must not be edited in place
  or mixed with generated data.

Currently generated (schema v13; legacy v11/v12 accepted, validated and derived from the imported files
with transformation records):

- `data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-pitzer-dat/pack.json`
- `data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json`
- `data/generated/nasa-cea-v3.3.4-trans-inp/pack.json`
- `data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`
- `data/generated/damalab-m3-aqueous-davies-25c/pack.json` — curated aqueous
  equilibrium model selecting specific `phreeqc.dat` records (water
  autoprotolysis, HCl association, Na+ spectator), CHNOSZ v2.3.0
  `organic_aq.csv` records (acetic acid and acetate, with the dissociation
  logK explicitly derived from their Gibbs energies and Shock 1995
  attribution), and a generated project-assumptions source for the 0.5 mol/kg
  ionic-strength warning threshold. Davies A(T) is derived from IAPWS
  SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static
  dielectric constant (schema v11; A(298.15 K) = 0.509776). Its PHREEQC- and
  CHNOSZ-derived records retain `accuracy = unknown` and source lines; this
  curated model declares 298.15 K and 1 bar only through its curated logK/
  phase/gas ranges. The GPL-3 CHNOSZ licence/notice
  and original raw files remain under `data/imported/chnosz-v2.3.0-obigt-organic-aq/`.
- `data/generated/damalab-m4-agcl-davies-25c/pack.json` — curated M4
  precipitation-stage model selecting `wateq4f.dat` aqueous Ag/Na/Cl/NO3/OH
  species, AgCl/AgNO3/AgOH complexes, and the Cerargyrite (AgCl) pure solid
  phase (`AgCl = Ag+ + Cl-`, `log10 K = -9.75`, line 3046). Source `-gamma`
  parameters are not used; Davies is applied to all ions and recorded in the
  notes. It is valid at 298.15 K and 1 bar only; gases, redox and heat are not
  in this pack. Reproducible via `damalab-cli curate m4-agcl`.
- `data/generated/damalab-m4-co2-gas-davies-25c/pack.json` — curated M4 gas
  model selecting `phreeqc.dat` carbonate species and `CO2(g)` (line 1204),
  PHREEQC `-delta_h` reaction enthalpies, water autoprotolysis enthalpy derived
  from the analytical logK, and solvent H2O(L) molar heat capacity from NASA CEA
  `thermo.inp` at 298.15 K (75.350557 J/(mol K), interval 273.15–373.15 K).
  Ideal gas at f = p/(1 bar); the PHREEQC atm-standard gas logK is converted
  to 1 bar (`log10 K_bar = log10 K_atm - log10(1.01325)`) with the conversion
  recorded in the gas note; no Peng-Robinson/water vapour; 298.15 K only.
  Reproducible via `damalab-cli curate m4-co2-gas <phreeqc-pack>
  <nasa-thermo-pack> <output>`.
- `data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json` — curated M4
  redox model selecting `phreeqc.dat` water, O2(aq), O2(g), chloride and
  20 aqueous Fe(II)/Fe(III) hydrolysis/chloride species, plus the derived
  balanced reaction `4Fe+2 + O2(aq) + 4H+ = 4Fe+3 + 2H2O` (log10 K = 34.0
  from lines 520 and 218), with O2(g) gas logK converted from PHREEQC's 1 atm
  standard state to 1 bar. No electron species is introduced. Metadata marks
  Fe/O2 enabled (equilibrium only; timing Unknown) and nitrogen, sulfur and
  carbon couples disabled with visible notes. Reproducible via `damalab-cli
  curate m4-fe-o2-redox <phreeqc-pack> <output>`. Approved `wateq4f.dat` also
  lacks `-delta_h` for FeCl+, FeCl2+ and FeCl3, so heat is unavailable for
  this pack rather than guessed.

- `data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json` — combined M6
  full virtual lab model built reproducibly by `damalab-cli curate m6-lab` from
  the approved curated M3 aqueous, M4 AgCl, M4 CO2 gas/heat and M4 Fe/O2 redox
  packs. Adds schema v11 `species_components` overrides mapping organic carbon
  in `CH3COOH`/`CH3COO-` to a separate `C_org` component so disabled carbon
  redox is respected while inorganic C(+4), CO2 gas, AgCl precipitation and
  Fe/O2 redox coexist; documents the canonical phreeqc.dat line 212 water
  autoprotolysis selection and retains all component source/licence/hash
  provenance. It also incorporates selected Ca/K/F aqueous species
  (`Ca+2`, `K+`, `F-`, `CaOH+`, `CaCO3`, `CaHCO3+`, `HF`, `HF2-`, `NaF`,
  `KHCO3`) and `calcite`/`fluorite` phases selected from the same already
  approved `phreeqc.dat` source pack. No new third-party data was added.

- Schema v11 activity records: generated Davies records reference
  `water_properties = iapws` with an explicit `temperature_range` and
  `accuracy`; generated Pitzer records reference the same IAPWS formulation,
  declare their temperature range, and retain source parameter values A0..A5
  (one coefficient = 298.15 K only; two to six = PHREEQC temperature
  expression). Automatic Davies models declare 273.15-372.7 K, capped below
  the 0.1 MPa boiling point because pressure/vapor-liquid phase handling is
  not modelled; automatic Pitzer models declare 273.15-372.7 K only when every
  active parameter has multiple coefficients, otherwise 298.15 K only.
- `data/generated/catalogs/` holds five schema-v1 per-source thermodynamic
  catalogs built mechanically by `damalab-cli catalog build` from the approved
  `phreeqc.dat`, `wateq4f.dat`, `pitzer.dat`, NASA CEA `thermo.inp` and CHNOSZ
  OBIGT sources (`catalog-phreeqc.json`, `catalog-wateq4f.json`,
  `catalog-pitzer.json`, `catalog-nasa-cea.json`, `catalog-chnosz.json`).
  Every catalog carries its conversion/exclusion report and is embedded in the
  GUI Universal Lab.
- `data/imported/calebbell-thermo-joback-2026-12-29/` holds the owner-directed
  MIT-licensed CalebBell/thermo `joback.py` source, MIT licence, and source
  note used only for explicitly estimated structure-based predictions; the 41
  group parameters are mechanically embedded in
  `crates/sim-data/src/joback_data.rs` with attribution.
- `data/imported/cod-crystal-structures-2026-12-30/` — three unmodified COD
  CIFs (calcite `9007689`, chlorargyrite `9008597`, fluorite `9009005`),
  CC0-1.0 legal text, COD attribution/citation source note and owner-approved
  import record. Generated catalog:
  `data/generated/cod-crystal-structures-2026-12-30/catalog.json` (structure
  references matched to solid phases; not thermodynamic data).
- `data/imported/open-reaction-database-2026-12-30/` — one unmodified ORD
  Parquet shard (90 reactions) from `ord-data` commit
  `5274485bd65df23794517aef6a3f6e0ac982a8ce`, CC-BY-SA-4.0 `LICENSE`,
  `CITATION.cff`, source note and owner-approved import record. Generated
  lookup catalog: `data/generated/open-reaction-database-2026-12-30/catalog.json`
  (literature-reported reaction records only; not solver-rate data).
- `data/imported/nasa-jpl-evaluation-19-2020/` — unmodified JPL Publication
  19-5 PDF (`CL20-2849.pdf`), dataset metadata, CC0 legal text, notice
  preserving the PDF copyright statement, source note and owner-approved
  import record. Generated catalog:
  `data/generated/nasa-jpl-evaluation-19-2020/catalog.json` (13 clean Table 1B
  HOx rows with raw printed values/page references).
  `scripts/extract_jpl_hox.py` reproduces the catalog using `pdftotext`; the
  ORD catalog is reproduced by `scripts/extract_ord_catalog.py` using optional
  `ord_schema`. COD is reproduced by `damalab-cli curate cod`.

- `data/generated/<pack-id>/` holds DamaLab-generated or calculated data,
  labelled with its method, accuracy, inputs, and transformation record. It is
  never mixed into or overwritten by imported originals. The IAEA ground-state
  pack is consumed by M2 decay scenarios/CLI and the GUI Decay Lab; the curated
  M3 aqueous acid/base pack is consumed by the equilibrium CLI and GUI
  Equilibrium Lab. All eleven generated packs are embedded in the GUI Data
  Browser at compile time. The source-faithful PHREEQC/NASA packs are not
  directly consumed by solvers; the curated M3 pack is regenerated from the
  PHREEQC source pack plus verified CHNOSZ import file via
  `damalab-cli curate equilibrium-m3`, the M4 Ag/AgCl pack from the wateq4f
  source pack via `damalab-cli curate m4-agcl`, the M4 CO2 gas pack from the
  phreeqc and NASA thermo source packs via `damalab-cli curate m4-co2-gas`,
  and the M4 Fe/O2 redox pack from the phreeqc source pack via
  `damalab-cli curate m4-fe-o2-redox`.

Schema v8 adds an optional kinetics block; M5 kinetics verification uses
synthetic fixtures in tests only. A gas-phase NASA/JPL atmospheric reference
catalog (Table 1B HOx only) is imported for evaluation/reference and is not
auto-inserted into aqueous kinetics; no PHREEQC `RATES` Basic script was
converted into kinetic parameters.

Schema v12 adds optional species structure references and optional reaction
metadata (reversibility, mechanism, catalysts, declared conditions and
pressure-dependence reference), absent by default in existing packs. Schema
v13 adds optional `KineticRateLawRecord::GeneralMassAction` with sourced
`KineticValue` fields for orders, pre-exponential factor, activation energy and
modified-Arrhenius temperature exponent (schema tests use explicitly synthetic
sourced fixtures only). Legacy v11/v12 packs remain valid and are upgraded in
memory by defaulting optional fields to absent. All generated packs were
regenerated at schema v13 with no new scientific values; raw imported files
and import records are unchanged. The licence-alternatives audit is in
`docs/licence-alternatives.md` (research only; no import approved).

Both areas are marked `-text` in `.gitattributes` to preserve exact bytes for
SHA-256 verification. Any import requires a completed dataset check and owner
approval; see `DATA_LICENSES.md`. The `sim-data` import-record schema and
`damalab-cli verify-import` command enforce and verify the manifest fields;
`damalab-cli convert` regenerates the source-model packs from the imported
files.
