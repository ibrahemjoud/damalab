//! M4 AgCl precipitation comparison against a recorded PHREEQC 3.8.6-17100
//! reference run and precipitation/dissolution property checks.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_cli::{
    EQUILIBRIUM_SCENARIO_SCHEMA_VERSION, EquilibriumScenario, InitialSolid, ReagentAddition,
    run_equilibrium_scenario,
};
use sim_data::DataPack;

const PHREEQC_CERARGYRITE_MOL: f64 = 9.858_414_022_274e-4;
const PHREEQC_PH: f64 = 7.018_304_070_382;

fn load_m4_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m4-agcl-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn scenario(additions: Vec<(&str, f64)>, initial_solids: Vec<(&str, f64)>) -> EquilibriumScenario {
    EquilibriumScenario {
        schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
        temperature_k: 298.15,
        pressure_pa: 100_000.0,
        water_mass_kg: 1.0,
        additions: additions
            .into_iter()
            .map(|(formula, amount)| ReagentAddition {
                formula: formula.to_owned(),
                amount_mol: amount,
            })
            .collect(),
        initial_solids: initial_solids
            .into_iter()
            .map(|(phase, amount)| InitialSolid {
                phase: phase.to_owned(),
                amount_mol: amount,
            })
            .collect(),
    }
}

#[test]
fn m4_agcl_precipitation_matches_phreeqc_reference_amount() {
    let pack = load_m4_pack();
    let solution = run_equilibrium_scenario(
        &scenario(vec![("AgNO3", 0.001), ("NaCl", 0.001)], Vec::new()),
        &pack,
    )
    .unwrap();
    assert!(solution.residuals.converged);
    assert_eq!(solution.phases.len(), 1);
    let phase = &solution.phases[0];
    assert_eq!(phase.id, "cerargyrite");
    assert_eq!(phase.initial_amount_mol, 0.0);
    assert!(phase.final_amount_mol > 0.0);
    assert!((phase.change_mol - phase.final_amount_mol).abs() < 1.0e-15);
    let relative_difference =
        (phase.final_amount_mol - PHREEQC_CERARGYRITE_MOL).abs() / PHREEQC_CERARGYRITE_MOL;
    assert!(
        relative_difference <= 0.02,
        "AgCl amount {:.12e} mol vs PHREEQC {:.12e} mol (relative {:.3e})",
        phase.final_amount_mol,
        PHREEQC_CERARGYRITE_MOL,
        relative_difference
    );
    let saturation_index = phase.saturation_index.unwrap();
    assert!(
        saturation_index.abs() < 1.0e-6,
        "present phase SI = {saturation_index}"
    );
    let ph = solution.ph.unwrap();
    assert!(
        (ph - PHREEQC_PH).abs() <= 0.05,
        "pH {ph} vs PHREEQC {PHREEQC_PH}"
    );

    // Element and charge conservation with a solid phase present.
    assert!(
        solution
            .residuals
            .element_balances
            .values()
            .all(|balance| balance.relative_residual < 1.0e-10)
    );
    assert!(solution.residuals.charge_balance_mol.abs() < 1.0e-10);
    let ag = solution.residuals.element_balances.get("Ag").unwrap();
    let cl = solution.residuals.element_balances.get("Cl").unwrap();
    assert!((ag.input_mol - 0.001).abs() < 1.0e-15);
    assert!((cl.input_mol - 0.001).abs() < 1.0e-15);
    assert!(solution.phases[0].final_amount_mol < 0.001);
}

#[test]
fn m4_initial_solid_dissolution_conserves_elements_and_saturation() {
    let pack = load_m4_pack();
    let solution =
        run_equilibrium_scenario(&scenario(Vec::new(), vec![("cerargyrite", 0.001)]), &pack)
            .unwrap();
    assert!(solution.residuals.converged);
    let phase = &solution.phases[0];
    assert_eq!(phase.initial_amount_mol, 0.001);
    assert!(phase.final_amount_mol > 0.0 && phase.final_amount_mol < phase.initial_amount_mol);
    assert!(phase.change_mol < 0.0);
    assert!(
        (phase.change_mol - (phase.final_amount_mol - phase.initial_amount_mol)).abs() < 1.0e-15
    );
    assert!(phase.saturation_index.unwrap().abs() < 1.0e-6);
    for element in ["Ag", "Cl"] {
        let balance = solution.residuals.element_balances.get(element).unwrap();
        assert!(balance.relative_residual < 1.0e-10);
        assert!((balance.input_mol - 0.001).abs() < 1.0e-15);
    }
    assert!(solution.residuals.charge_balance_mol.abs() < 1.0e-10);
    // Some solid must have dissolved into Ag+ / Cl- species.
    let dissolved_silver = solution
        .species
        .iter()
        .filter(|item| item.id.starts_with("Ag"))
        .map(|item| item.amount_mol)
        .sum::<f64>();
    assert!(dissolved_silver > 1.0e-5);
    assert!(
        (dissolved_silver - (-phase.change_mol)).abs() / dissolved_silver.max(1.0e-30) < 1.0e-6,
        "dissolved Ag {dissolved_silver} vs solid mass loss {}",
        -phase.change_mol
    );
}

#[test]
fn m4_phase_absent_in_pure_water_is_reported_without_precipitation() {
    let pack = load_m4_pack();
    let solution = run_equilibrium_scenario(&scenario(Vec::new(), Vec::new()), &pack).unwrap();
    assert!(solution.residuals.converged);
    let phase = &solution.phases[0];
    assert_eq!(phase.final_amount_mol, 0.0);
    assert_eq!(phase.saturation_index, None);
    let names: BTreeMap<&str, usize> =
        solution
            .excluded_species
            .iter()
            .fold(BTreeMap::new(), |mut map, name| {
                *map.entry(name.as_str()).or_insert(0) += 1;
                map
            });
    assert!(names.contains_key("Ag+"));
    assert!(names.contains_key("Cl-"));
}

#[test]
fn m4_undersaturated_initial_solid_dissolves_completely() {
    let pack = load_m4_pack();
    let solution =
        run_equilibrium_scenario(&scenario(Vec::new(), vec![("cerargyrite", 1.0e-9)]), &pack)
            .unwrap();
    assert!(solution.residuals.converged);
    let phase = &solution.phases[0];
    assert_eq!(phase.initial_amount_mol, 1.0e-9);
    assert_eq!(phase.final_amount_mol, 0.0);
    assert!((phase.change_mol + 1.0e-9).abs() < 1.0e-18);
    assert!(phase.saturation_index.unwrap() < 0.0);
    for element in ["Ag", "Cl"] {
        assert!(
            solution
                .residuals
                .element_balances
                .get(element)
                .unwrap()
                .relative_residual
                < 1.0e-10
        );
    }
}
