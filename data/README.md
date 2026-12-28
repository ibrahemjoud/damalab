# DamaLab data areas

Currently imported (owner-approved 2026-12-28, unmodified raw files):

- `data/imported/usgs-phreeqc-3.8.6-17100/` — USGS PHREEQC `phreeqc.dat`,
  `wateq4f.dat`, `pitzer.dat`, `NOTICE`, and `import-record.toml`.
- `data/imported/nasa-cea-v3.3.4/` — NASA CEA `thermo.inp`, `trans.inp`,
  `LICENSE.txt`, `NOTICE.txt`, and `import-record.toml`.

- `data/imported/<dataset-id>/` holds unmodified upstream files, original
  licence/notice files, references, and a completed `import-record.toml`/`.json`.
  Imported files are read-only source records and must not be edited in place
  or mixed with generated data.
- `data/generated/<pack-id>/` is reserved for DamaLab-generated or calculated
  data, which must be labelled with its method, accuracy label, and inputs.
  Nothing has been generated there yet, and the raw imported files are not yet
  parsed into DamaLab data packs.

Both areas are marked `-text` in `.gitattributes` to preserve exact bytes for
SHA-256 verification. Any import requires a completed dataset check and owner
approval; see `DATA_LICENSES.md`. The `sim-data` import-record schema and
`damalab-cli verify-import` command enforce and verify the manifest fields.
