# Universal reaction foundation (schema v13)

Status: implemented and tested. This document records the Phase 0 audit
decision and the implemented universal reaction-network foundation.

## Scope implemented

- Unified solver-facing species representation in `sim-core::species`.
- Canonical reaction representation in `sim-core::reaction` with explicit
  metadata placeholders and one sign convention: products positive, reactants
  negative.
- Sparse stoichiometric matrix `S ∈ R^(N×M)` in `sim-core::stoichiometry`,
  stored by reaction column, with `dn/dt = S r`.
- Element/component and charge conservation checks.
- Exact rational reaction balancing for integer-composition species with a
  unique balance; ambiguous/infeasible/unknown requests fail explicitly.
- Validated `ReactionNetwork` assembly in `sim-core::network`.
- Data-pack adapter in `sim-data::reaction_network` using existing schema
  v11/v12/v13 packs without inventing missing data.
- Pure solid phases and gases are included in the network as phase-labelled
  `Species` (`(s)`, `(g)`, `(l)`, `(surface)`) with generated dissolution
  reactions (`phase_dissolution:<id>`, `gas_dissolution:<id>`), provenance
  links and reaction origins. Declared redox couples are exported with status,
  elements, linked reactions and visible notes.
- Headless CLI commands:
  - `damalab-cli network <pack.json|pack.toml> [--json]` includes phase labels,
    reaction origins, redox couples and sparse stoichiometric-matrix entries
    with species/reaction indices and orderings;
  - `damalab-cli balance --species ID=FORMULA:CHARGE ... --reactants ID,... --products ID,...`
    balances explicit species lists using exact rational arithmetic and refuses
    ambiguous/underdetermined redox systems instead of choosing coefficients.
- Universal Lab UI reaction-network diagnostics for automatically assembled
  models, including phase counts, phase-labelled species, dissolution
  reactions, redox-couple status and notes.
- Additive schema v12 metadata (retained in current schema v13):
  - optional `species[].structure` reference
    (`smiles`, `inchi`, `xyz_reference`, `external_reference`, optional source
    and note);
  - optional `reactions[].metadata` containing reversibility, mechanism id,
    catalyst species ids, temperature/pressure condition bounds, pressure
    dependence reference and note.
- Schema v13 adds optional `KineticRateLawRecord::GeneralMassAction` with
  sourced `KineticValue` records for orders, pre-exponential factor, activation
  energy and modified-Arrhenius temperature exponent. Schema serialization
  requires total order 1 or 2 for available units; tests use explicitly
  synthetic, sourced fixtures only and no production rate was invented.
- Legacy schema v11/v12 packs are accepted and upgraded in memory; generated
  packs are regenerated at schema v13.

## Sign convention

Every solver-facing term list, stoichiometric matrix column, catalog term and
kinetics balance uses:

- product coefficients positive;
- reactant coefficients negative.

`ReactionRecord.lhs/rhs` remains a data-file convenience representation; the
adapter combines sides exactly once into canonical signed terms and rejects
degenerate zero-net reactions.

## Reaction metadata policy

Missing metadata remains explicitly unset (`Unspecified`/`None`/empty), never
inferred from stoichiometry. Kinetic forward rate laws do not prove a reaction
is irreversible. Schema v13 metadata is descriptive/provenance data; existing
equilibrium and kinetics solvers keep their existing equations unless a later
model explicitly consumes the metadata.

## Balancing algorithm

Balancing builds the exact rational element/component + charge matrix for the
requested reactant/product species. A unique positive null vector is scaled to
minimal integer coefficients and divided by their gcd. The implementation
rejects:

- unknown, duplicate or both-sides species;
- underdetermined systems with multiple valid balances;
- no-balance systems;
- unique balances with mixed/zero signs;
- exact arithmetic overflow.

Nuclear transformations remain in `sim-core::decay` with their own atom
conservation rules; they are not balanced as chemical reactions.

## Kinetics network verification

The existing M5 TR-BDF2 solver was not rewritten. New analytic synthetic
fixtures verify network capabilities supported by its mass-action core:

- reversible first-order pair relaxation;
- parallel competing first-order pathways;
- catalytic rate-law order without catalyst consumption (catalyst in rate law
  orders but absent from net stoichiometry);
- generalized empirical-order mass action with modified Arrhenius
  `k(T) = A T^n exp(-Ea/(R T))` exposed through
  `KineticRateLaw::GeneralMassAction`.

All fixtures are clearly synthetic test data, not production kinetics. The
data-pack schema currently serializes the M5 mass-action record; production
kinetic data remain gated pending owner approval of a structured kinetic
dataset.

## Compatibility and schema migration

- Current schema: `SUPPORTED_SCHEMA_VERSION = 12`.
- Legacy schema v11: accepted and validated; missing v12 fields default to
  absent metadata.
- Pack generated files and `schema/data-pack.schema.json` regenerated.
- No third-party dataset was imported or altered.

## Known limitations / not yet implemented

- No general multiphase Gibbs minimizer combining aqueous, gas, pure liquid
  and surface phases.
- No pressure-dependent equilibrium model beyond existing fixed-volume ideal
  gas handling.
- No SIT/electrochemical/surface activity model.
- No production kinetics dataset; zero-order active-set events, general
  empirical total orders outside 1/2 schema units, enzyme/Michaelis-Menten,
  inhibition, variable-volume/non-isothermal kinetics and hybrid
  equilibrium-kinetics simulation remain future phases.
- No transport/spatial engine, photochemistry, polymer or reaction-prediction
  subsystem. Reaction prediction remains a separate future subsystem and must
  label predictions as hypotheses.
- Coverage is bounded by approved data and explicitly reported exclusions.
