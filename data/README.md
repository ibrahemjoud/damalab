# DamaLab data areas

No third-party scientific dataset is bundled yet.

- `data/imported/<dataset-id>/` is reserved for unmodified upstream files,
  original licence/notice files, references, and a completed
  `import-record.toml`/`.json`. Imported files are read-only source records and
  must not be edited in place or mixed with generated data.
- `data/generated/<pack-id>/` is reserved for DamaLab-generated or calculated
  data, which must be labelled with its method, accuracy label, and inputs.

Both areas are marked `-text` in `.gitattributes` to preserve exact bytes for
SHA-256 verification. Any import requires a completed dataset check and owner
approval; see `DATA_LICENSES.md`. The `sim-data` import-record schema and
`damalab-cli verify-import` command enforce and verify the manifest fields.
