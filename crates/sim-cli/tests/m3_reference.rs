//! M3 comparison against recorded PHREEQC 3.8.6-17100 reference runs.
//!
//! PHREEQC is a test tool, not an application dependency. The reference
//! values below were obtained by building PHREEQC 3.8.6-17100 from the USGS
//! source archive and running it with the approved `phreeqc.dat` database on
//! the input decks stored in `docs/reference/m3-phreeqc/` and documented in
//! `docs/m3-equilibrium-review.md`.
//!
//! Reference setup summary:
//! - 1 kg water, 25 C, `pH 7 charge`, `units mol/kgw`;
//! - pure water: no added elements;
//! - HCl: `Cl 0.001` mol/kgw; NaOH: `Na 0.001` mol/kgw;
//! - acetic acid: total `Acetate 0.1` mol/kgw with custom aqueous species
//!   `Acetate- = Acetate-` (log_k 0) and
//!   `H+ + Acetate- = HAcetate` (log_k 4.757203012352951, the inverse of the
//!   CHNOSZ-derived dissociation constant in our curated pack).
//!
//! PHREEQC's stock `phreeqc.dat` uses its own extended Debye-Huckel parameters
//! for several inorganic ions while our model applies Davies to all ions.
//! Agreement within 0.01 pH units is therefore a supporting cross-check at
//! these low ionic strengths, not an identity-of-model claim.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_cli::{
    EQUILIBRIUM_SCENARIO_SCHEMA_VERSION, EquilibriumScenario, ReagentAddition,
    run_equilibrium_scenario,
};
use sim_data::DataPack;

struct ReferenceCase {
    name: &'static str,
    additions: &'static [(&'static str, f64)],
    phreeqc_ph: f64,
    phreeqc_ionic_strength: f64,
}

// Selected-output values from PHREEQC 3.8.6-17100 runs on 2026-12-28.
const CASES: [ReferenceCase; 4] = [
    ReferenceCase {
        name: "pure water",
        additions: &[],
        phreeqc_ph: 6.997_375_725_538,
        phreeqc_ionic_strength: 1.006_435_448_423e-7,
    },
    ReferenceCase {
        name: "0.001 mol/kg HCl",
        additions: &[("HCl", 0.001)],
        phreeqc_ph: 3.014_886_634_173,
        phreeqc_ionic_strength: 9.996_792_396_631e-4,
    },
    ReferenceCase {
        name: "0.001 mol/kg NaOH",
        additions: &[("NaOH", 0.001)],
        phreeqc_ph: 10.979_203_726_01,
        phreeqc_ionic_strength: 1.000_000_010_853e-3,
    },
    ReferenceCase {
        name: "0.1 mol/kg acetic acid",
        additions: &[("CH3COOH", 0.1)],
        phreeqc_ph: 2.881_034_870_813,
        phreeqc_ionic_strength: 1.367_626_955_956e-3,
    },
];

fn load_m3_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

#[test]
fn m3_matches_recorded_phreeqc_reference_ph_and_ionic_strength() {
    let pack = load_m3_pack();
    for case in &CASES {
        let additions: Vec<ReagentAddition> = case
            .additions
            .iter()
            .map(|(formula, amount)| ReagentAddition {
                formula: (*formula).to_owned(),
                amount_mol: *amount,
            })
            .collect();
        let scenario = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions,
        };
        let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
        assert!(solution.residuals.converged);
        let ph = solution.ph.unwrap();
        assert!(
            (ph - case.phreeqc_ph).abs() <= 0.01,
            "{}: DamaLab pH {ph:.6} vs PHREEQC {:.6}",
            case.name,
            case.phreeqc_ph
        );
        let ionic_relative = (solution.ionic_strength_mol_per_kg - case.phreeqc_ionic_strength)
            .abs()
            / case.phreeqc_ionic_strength;
        assert!(
            ionic_relative <= 0.01,
            "{}: DamaLab I {:.6e} vs PHREEQC {:.6e} (relative {ionic_relative:.3e})",
            case.name,
            solution.ionic_strength_mol_per_kg,
            case.phreeqc_ionic_strength
        );
        // Keep element totals visibly conserved for each reference case.
        assert!(
            solution
                .residuals
                .element_balances
                .values()
                .all(|balance| balance.relative_residual < 1.0e-10)
        );
    }

    // Explicitly ensure the reference scenarios cover the three M3 acid/base
    // additions plus pure water without duplicate names.
    let names: BTreeMap<&str, usize> = CASES.iter().fold(BTreeMap::new(), |mut map, case| {
        *map.entry(case.name).or_insert(0) += 1;
        map
    });
    assert!(names.values().all(|count| *count == 1));
}
