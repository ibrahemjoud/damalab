# DamaLab data areas

Currently imported (owner-approved 2026-12-28, unmodified raw files):

- `data/imported/usgs-phreeqc-3.8.6-17100/` — USGS PHREEQC `phreeqc.dat`,
  `wateq4f.dat`, `pitzer.dat`, `NOTICE`, and `import-record.toml`.
- `data/imported/nasa-cea-v3.3.4/` — NASA CEA `thermo.inp`, `trans.inp`,
  `LICENSE.txt`, `NOTICE.txt`, and `import-record.toml`.
- `data/imported/iaea-livechart-ground-states-2023-10-18/` — IAEA LiveChart
  `ground_states.csv`, `IAEA-TERMS-OF-USE.html`,
  `IAEA-LiveChart-API-guide.html`, and `import-record.toml`.

- `data/imported/<dataset-id>/` holds unmodified upstream files, original
  licence/notice files, references, and a completed `import-record.toml`/`.json`.
  Imported files are read-only source records and must not be edited in place
  or mixed with generated data.
Currently generated (schema v3 source-faithful packs, validated and derived
from the imported files with transformation records):

- `data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json`
- `data/generated/usgs-phreeqc-3.8.6-17100-pitzer-dat/pack.json`
- `data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json`
- `data/generated/nasa-cea-v3.3.4-trans-inp/pack.json`
- `data/generated/iaea-livechart-ground-states-2023-10-18/pack.json`

- `data/generated/<pack-id>/` holds DamaLab-generated or calculated data,
  labelled with its method, accuracy, inputs, and transformation record. It is
  never mixed into or overwritten by imported originals. The IAEA ground-state
  pack is consumed by M2 decay scenarios/CLI and the GUI Decay Lab; all six
  packs are embedded in the GUI Data Browser at compile time. The
  PHREEQC/NASA packs are not yet consumed by chemistry solvers.

Both areas are marked `-text` in `.gitattributes` to preserve exact bytes for
SHA-256 verification. Any import requires a completed dataset check and owner
approval; see `DATA_LICENSES.md`. The `sim-data` import-record schema and
`damalab-cli verify-import` command enforce and verify the manifest fields;
`damalab-cli convert` regenerates the source-model packs from the imported
files.
