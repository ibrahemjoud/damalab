# M5 kinetics review

## Scope

M5 adds time-dependent isothermal constant-volume kinetics for explicit
mass-action reaction networks with Arrhenius temperature dependence.

The solver integrates

```text
dn_i/dt = V * sum_r nu_ir * r_r
r_r = k_r(T) * product_j (n_j / V)^(order_rj)
k_r(T) = A_r * exp(-Ea_r / (R T))
```

where:

- `n_i` is the amount of species `i` in moles;
- `V` is the constant solution volume in cubic metres;
- `r_r` is the reaction extent rate per solution volume in
  mol/(m^3 s);
- `nu_ir` is the net stoichiometric coefficient (products positive,
  reactants negative) from a balanced `ReactionRecord`;
- mass-action orders are explicit data (M5 supports integer orders 1 or 2
  with total order 1 or 2);
- `A_r` uses `1/s` for first-order rate laws and `m3/(mol*s)` for
  second-order rate laws in SI units;
- `Ea_r` is an activation energy in J/mol (or an equivalent stored unit such
  as kJ/mol or kcal/mol);
- `R = 8.314462618 J/(mol*K)`.

The time-dependent species amounts are not assumed to remain in equilibrium.
Equilibrium-only data packs still report timing `Unknown`; only scenarios
using a kinetics model simulate time.

## Data model (added in schema v8; current packs use schema v13, legacy v11/v12/v12 accepted)

The optional top-level `kinetics` block contains:

- `id`, `name`, optional `note`;
- `species`: unique aqueous species identifiers from the pack species list;
- `reactions`: kinetic reactions, each referencing a balanced reaction in
  `DataPack::reactions`, with:
  - explicit `orders` terms (`species`, integer order 1 or 2);
  - Arrhenius `pre_exponential` `KineticValue` with unit matching total
    order (`1/s` or `m3/(mol*s)`);
  - Arrhenius `activation_energy` `KineticValue` with energy-per-amount
    dimension and non-negative value;
  - declared source, accuracy label and optional note.

Each parameter carries value, unit, uncertainty (or `not_stated`), valid
temperature range, source reference and accuracy label. The validator rejects
wrong units, missing sources, unsupported orders, unknown species/reactions,
duplicate rate laws, non-aqueous species, negative activation energy and
non-positive pre-exponential factors, as well as imported packs containing a
curated kinetics model. Reaction element and charge balance are validated by
the existing reaction validator.

## Numerical method

`sim-core::kinetics` uses:

- **TR-BDF2** (L-stable, second-order one-step method) with stage Newton
  iterations and an analytic Jacobian derived from the mass-action rate laws;
- step-doubling with Richardson extrapolation for an order estimate and
  acceptance control;
- default tolerances: relative `1e-8`, absolute `1e-12 mol`; max 200,000
  accepted+rejected steps; max 30 Newton iterations per stage;
- explicit failure when Newton fails and step size falls below the minimum or
  the step limit is reached (no plausible-looking result returned);
- post-solve element and charge conservation checks:
  - max relative element residual `<= 1e-8`;
  - absolute charge residual `<= 1e-9 mol e`;
  returning an explicit `Conservation` error if either fails.

The report exposes accepted/rejected steps, maximum Newton iterations,
maximum scaled error estimate, final element totals and conservation residuals.
The solver is isothermal and constant-volume; heat/energy balance and
equilibrium coupling are not included in M5.

## Data and provenance status

No new third-party dataset was imported. Approved raw files under
`data/imported/` were checked:

- `phreeqc.dat` and `wateq4f.dat` contain PHREEQC `RATES` entries (Quartz,
  K-feldspar, Albite, Calcite, Pyrite, Organic_C, Pyrolusite), but they are
  executable PHREEQC Basic scripts with free-form comments, not structured
  first/second-order rate-law records. They were not reinterpreted or
  converted into declarative kinetic parameters in M5.
- No rate constants or activation energies in M5 tests are production data.
  Every kinetics fixture is explicitly labelled
  `synthetic-fixture` / "Synthetic test fixture; not scientific data" in its
  source, pack, species, reactions and parameter notes.

The data-licence gate for new kinetic datasets remains open. A future
production kinetic pack requires owner approval of an exact source/dataset and
licence conditions.

## Verification

Synthetic analytic tests cover:

1. **First-order** `A -> B`: `A(t) = A0 exp(-k t)`, `B = A0 - A`; checked at
   five times within `2e-5 * A0`.
2. **Second-order** `A + B -> C`:
   - equal initial concentrations via
     `A(t) = A0 / (1 + k (A0/V) t)`;
   - unequal initial concentrations via the closed-form integrated rate law;
   - checked within `5e-5 * max(A0, B0, 1)`.
3. **Arrhenius temperature scaling**: `k(T2)/k(T1)` checked against
   `exp(-Ea/R (1/T2 - 1/T1))`, solution checked at 298.15 K and 323.15 K, and
   out-of-range temperature rejected.
4. **Stiff first-order chain** `A -> B -> C` with `k1 = 1e6 s^-1`,
   `k2 = 1 s^-1`: checked against the Bateman analytic solution at `t = 1 s`
   within `5e-5`.
5. **Charged reaction** `H+ + Cl- -> HCl`: charge and element conservation.
6. Validation failures: wrong units/orders, undeclared sources, negative
   activation energy, unknown reaction/species, imported kinetics packs.
7. CLI report and `kinetics` scenario parsing/error paths.

All tests run offline without reference binaries; exact commands and results
are reported in the milestone report.

## Network extensions (synthetic analytic verification)

The M5 core also exposes `KineticRateLaw::GeneralMassAction` for positive
empirical orders with modified Arrhenius
`k(T) = A T^n exp(-Ea/(R T))`; tests in
`crates/sim-core/tests/kinetics_networks.rs` verify reversible first-order
relaxation, parallel competing pathways, catalytic rate-law order without
catalyst consumption, and fractional-order general mass action against
analytic solutions. All are synthetic fixtures; no production kinetic dataset
was imported. Schema v13 serializes `GeneralMassAction` with sourced
`KineticValue` records for orders, pre-exponential, activation energy and
temperature exponent; schema validation requires total order 1 or 2 matching
the available rate-constant units, and the schema test fixture is explicitly
synthetic/provenance-stamped.

## Known gaps and questions for owner review

- Real sourced kinetics data are not yet available in a structured approved
  form. Should a specific published kinetic dataset be approved, or should a
  specific PHREEQC `RATES` program (for example Quartz) be curated with an
  explicit, reviewed interpretation?
- M5 is limited to isothermal constant-volume mass-action networks with
  integer orders 1/2. Activity corrections, variable volume, equilibrium
  coupling, non-mass-action rate laws, photochemistry and temperature coupling
  are deferred.
- Energy/heat evolution during kinetic runs is not coupled; M4 heat is a
  separate isothermal equilibrium/enthalpy feature.
- The GUI has no Kinetics Lab yet; M6 bench work will add controls/plots for
  time-dependent scenarios.
