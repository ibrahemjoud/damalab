# DamaLab data areas

Currently imported (owner-approved 2026-12-28, unmodified raw files):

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

Currently generated (schema v5, validated and derived from the imported files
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
  attribution), and a generated project-assumptions source for Davies A =
  0.509 and the 0.5 mol/kg warning threshold at 25 °C. Its PHREEQC- and
  CHNOSZ-derived records retain `accuracy = unknown` and source lines; the
  model is valid at 298.15 K and 1 bar only. The GPL-3 CHNOSZ licence/notice
  and original raw files remain under `data/imported/chnosz-v2.3.0-obigt-organic-aq/`.
- `data/generated/damalab-m4-agcl-davies-25c/pack.json` — curated M4
  precipitation-stage model selecting `wateq4f.dat` aqueous Ag/Na/Cl/NO3/OH
  species, AgCl/AgNO3/AgOH complexes, and the Cerargyrite (AgCl) pure solid
  phase (`AgCl = Ag+ + Cl-`, `log10 K = -9.75`, line 3046). Source `-gamma`
  parameters are not used; Davies is applied to all ions and recorded in the
  notes. It is valid at 298.15 K and 1 bar only; gases, redox and heat are not
  in this pack. Reproducible via `damalab-cli curate m4-agcl`.

- `data/generated/<pack-id>/` holds DamaLab-generated or calculated data,
  labelled with its method, accuracy, inputs, and transformation record. It is
  never mixed into or overwritten by imported originals. The IAEA ground-state
  pack is consumed by M2 decay scenarios/CLI and the GUI Decay Lab; the curated
  M3 aqueous acid/base pack is consumed by the equilibrium CLI and GUI
  Equilibrium Lab. All eight generated packs are embedded in the GUI Data
  Browser at compile time. The source-faithful PHREEQC/NASA packs are not
  directly consumed by solvers; the curated M3 pack is regenerated from the
  PHREEQC source pack plus verified CHNOSZ import file via
  `damalab-cli curate equilibrium-m3`, and the M4 Ag/AgCl pack is regenerated
  from the wateq4f source pack via `damalab-cli curate m4-agcl`.

Both areas are marked `-text` in `.gitattributes` to preserve exact bytes for
SHA-256 verification. Any import requires a completed dataset check and owner
approval; see `DATA_LICENSES.md`. The `sim-data` import-record schema and
`damalab-cli verify-import` command enforce and verify the manifest fields;
`damalab-cli convert` regenerates the source-model packs from the imported
files.
