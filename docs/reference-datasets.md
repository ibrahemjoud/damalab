# Imported reference datasets (COD, ORD, NASA/JPL 19-5)

Owner instruction (2026-12-30): "COD (crystal structures), Open Reaction
Database,NASA/JPL atmospheric kinetics (JPL Publication 19-5) Pull it and use
this data". The raw files are preserved under `data/imported/` with
owner-approved import records and SHA-256 hashes; generated lookup catalogs
are under `data/generated/`. No values are used as unverified solver
parameters.

## 1. COD crystal structures

- Dataset: `data/imported/cod-crystal-structures-2026-12-30/`
- Raw files: `9007689.cif` (Calcite, C Ca O3, R -3 c :H),
  `9009005.cif` (Fluorite, Ca F2, F m -3 m), `9008597.cif` (Chlorargyrite,
  Ag Cl, F m -3 m); extracted 2026-12-30; original CIF revision/date headers
  and bibliographic tags retained.
- Licence: CC0-1.0; COD acknowledgement and author/journal citations preserved
  (see `SOURCE.md`, `LICENSE-CC0.txt`).
- Import record: SHA-256 hashes for all three CIFs and notice files are in
  `import-record.toml`; verified by `damalab-cli verify-import`.
- Generated catalog: `data/generated/cod-crystal-structures-2026-12-30/catalog.json`
  produced by `damalab-cli curate cod <import-record> <root> <output>` from
  `sim-data::cod::parse_cod_cif`.
- Use:
  - `damalab-cli crystal <catalog.json> [--pack <pack.json>] [--json]` lists
    entries and matches solid phases by parsed composition;
  - verified M6 matches: `calcite -> COD 9007689`,
    `fluorite -> COD 9009005`, `cerargyrite -> COD 9008597`;
  - Universal Lab displays the COD entries and matched solid phases.
- Limits: structure-reference metadata only (cell, space group, formula,
  citation); coordinates/symmetry operations remain in raw CIFs; no
  thermodynamic quantity is inferred from a crystal structure.

## 2. Open Reaction Database (ORD)

- Dataset: `data/imported/open-reaction-database-2026-12-30/`
- Raw shard: `ord_dataset-4d431564f3ef4e9c91d8da5836f4eae6.parquet`
  (19,395 bytes, 90 reactions; SHA-256
  `7795ec36ff17faee8a8664401eaf317a67f2912db30cedc629ef3b77f7aa77ff`),
  from `open-reaction-database/ord-data` commit
  `5274485bd65df23794517aef6a3f6e0ac982a8ce`, path
  `data/4d/ord_dataset-4d431564f3ef4e9c91d8da5836f4eae6.parquet`.
- Licence: CC-BY-SA-4.0 (raw `LICENSE` retained; attribution and citation in
  `CITATION.cff`/`SOURCE.md`). The derived catalog carries the same licence
  and attribution.
- Import record: `import-record.toml` with hashes and owner approval.
- Generated catalog: `data/generated/open-reaction-database-2026-12-30/catalog.json`
  produced by `scripts/extract_ord_catalog.py` (requires optional build-time
  `ord_schema`; raw Parquet is retained).
- Use:
  - `damalab-cli ord <catalog.json> [--query <text>] [--json]` searches and
    displays literature-reported reaction records (SMILES, roles, amounts,
    desired products, yields, temperature/time, source DOI);
  - Universal Lab shows the dataset summary and licence/attribution.
- Limits: reference/prediction-hypothesis data only; not validated
  thermodynamic or kinetic parameters and not used by equilibrium/kinetics
  solvers.

## 3. NASA/JPL Evaluation 19 (JPL Publication 19-5)

- Dataset: `data/imported/nasa-jpl-evaluation-19-2020/`
- Raw PDF: `CL20-2849.pdf` (19,794,761 bytes; SHA-256
  `ab2d93816a5f163dd9455e4aef8968e6337e9d902c003f06409b8a3e691315bd`),
  JPL Open Repository `hdl:2014/49199`, dataset id 54538, version 2.1
  (released 2024-05-09), data file id 54539, 1610 pages.
- Licence/notice: JPL Open Repository metadata declares CC0 1.0 (saved in
  `dataset-metadata.json`, legal text in `LICENSE-CC0.txt`). The PDF title page
  also carries "Copyright 2019, California Institute of Technology ... All
  rights reserved." This discrepancy is preserved in `NOTICE.txt` and
  `licence_note`; owner instructed use on 2026-12-30.
- Generated catalog: `data/generated/nasa-jpl-evaluation-19-2020/catalog.json`
  produced by `scripts/extract_jpl_hox.py` (requires `pdftotext`). It parses
  only the 13 clean single-line rows of **Table 1B: HOx Reactions**; raw
  printed values, note indices, PDF page numbers and source text are retained.
- Use:
  - `damalab-cli jpl <catalog.json> [--reaction <text>] [--temperature <K>] [--json]`
    lists sourced entries and evaluates `k(T) = A exp(-(E/R)/T)` and
    `f(T) = f(298) exp(g |1/T - 1/298.15|)`;
  - the SI conversion shown is `cm3 molecule-1 s-1 * 1e-6 * N_A` for an
    elementary bimolecular law;
  - Universal Lab displays the dataset summary and an example entry.
- Limits: only Table 1B HOx rows were parsed; the full 1610-page PDF is
  retained but other tables are not auto-extracted. The printed temperature
  range is the experimental data range, not an automatic validity claim;
  consult the corresponding publication note. These atmospheric gas-phase
  evaluations are not automatically inserted into aqueous equilibrium or
  M5 kinetics packs.

## Verification

- All three import records pass `damalab-cli verify-import` (5, 4 and 5 files).
- Tests: `crates/sim-data/tests/reference_datasets.rs` and
  `crates/sim-cli/tests/reference_data.rs`; Universal Lab headless tests assert
  embedded reference catalogs load and render.
- No other new dataset was imported.
