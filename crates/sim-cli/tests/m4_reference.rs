//! M4 AgCl precipitation and CO2 fixed-volume gas comparisons against
//! recorded PHREEQC 3.8.6-17100 reference runs, plus property checks.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_cli::{
    EQUILIBRIUM_SCENARIO_SCHEMA_VERSION, EquilibriumScenario, GasPhaseScenario, InitialGas,
    InitialSolid, ReagentAddition, run_equilibrium_scenario,
};
use sim_data::DataPack;

const PHREEQC_CERARGYRITE_MOL: f64 = 9.858_414_022_274e-4;
const PHREEQC_PH: f64 = 7.018_304_070_382;

// PHREEQC 3.8.6-17100 `phreeqc.dat` fixed-volume (1 L) CO2 gas reference at
// 25 C with 1 kg water and 0.01 mol/kgw total C(4); see
// docs/reference/m4-phreeqc/co2_gas.pqi and co2_gas.tsv.
const PHREEQC_GAS_PH: f64 = 4.348_433_762_687;
const PHREEQC_GAS_IONIC_STRENGTH: f64 = 4.517_812_123_296e-5;
const PHREEQC_GAS_DISSOLVED_C_MOLALITY: f64 = 4.564_467_550_996e-3;
const PHREEQC_GAS_CO2_MOL: f64 = 5.435_530_647_990e-3;
const PHREEQC_GAS_PRESSURE_PA: f64 = 13_464.913_215_369_42;

fn load_m4_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m4-agcl-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn load_m4_gas_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn gas_scenario(
    additions: Vec<(&str, f64)>,
    volume_m3: f64,
    initial_gases: Vec<(&str, f64)>,
) -> EquilibriumScenario {
    let mut scenario = scenario(additions, Vec::new());
    scenario.gas_phase = Some(GasPhaseScenario {
        volume_m3,
        initial: initial_gases
            .into_iter()
            .map(|(gas, amount_mol)| InitialGas {
                gas: gas.to_owned(),
                amount_mol,
            })
            .collect(),
    });
    scenario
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
        gas_phase: None,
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

fn carbon_molality(solution: &sim_core::equilibrium::EquilibriumSolution) -> f64 {
    solution
        .species
        .iter()
        .filter(|item| matches!(item.id.as_str(), "CO2(aq)" | "HCO3-" | "CO3-2"))
        .map(|item| item.molality_mol_per_kg)
        .sum()
}

#[test]
fn m4_co2_fixed_volume_gas_matches_phreeqc_reference() {
    let pack = load_m4_gas_pack();
    let solution =
        run_equilibrium_scenario(&gas_scenario(vec![("CO2", 0.01)], 0.001, Vec::new()), &pack)
            .unwrap();
    assert!(solution.residuals.converged);
    assert!(
        solution.residuals.max_gas_equilibrium_log10_residual < 1.0e-8,
        "gas residual = {:e}",
        solution.residuals.max_gas_equilibrium_log10_residual
    );

    let ph = solution.ph.unwrap();
    assert!(
        (ph - PHREEQC_GAS_PH).abs() <= 0.01,
        "CO2 gas pH {ph:.6} vs PHREEQC {PHREEQC_GAS_PH:.6}"
    );
    let ionic_relative = (solution.ionic_strength_mol_per_kg - PHREEQC_GAS_IONIC_STRENGTH).abs()
        / PHREEQC_GAS_IONIC_STRENGTH;
    assert!(
        ionic_relative <= 0.02,
        "ionic strength {:.6e} vs PHREEQC {PHREEQC_GAS_IONIC_STRENGTH:.6e} (relative {ionic_relative:.3e})",
        solution.ionic_strength_mol_per_kg
    );

    let gas_phase = solution.gas_phase.as_ref().unwrap();
    assert!((gas_phase.volume_m3 - 0.001).abs() < 1.0e-15);
    assert_eq!(gas_phase.components.len(), 1);
    let co2_gas = &gas_phase.components[0];
    assert_eq!(co2_gas.id, "co2_gas");
    assert_eq!(co2_gas.initial_amount_mol, 0.0);
    assert!(co2_gas.final_amount_mol > 0.0);
    let gas_relative = (co2_gas.final_amount_mol - PHREEQC_GAS_CO2_MOL).abs() / PHREEQC_GAS_CO2_MOL;
    assert!(
        gas_relative <= 0.02,
        "CO2(g) {:.9e} mol vs PHREEQC {:.9e} mol (relative {gas_relative:.3e})",
        co2_gas.final_amount_mol,
        PHREEQC_GAS_CO2_MOL
    );
    let pressure_relative =
        (gas_phase.total_pressure_pa - PHREEQC_GAS_PRESSURE_PA).abs() / PHREEQC_GAS_PRESSURE_PA;
    assert!(
        pressure_relative <= 0.02,
        "total pressure {:.6e} Pa vs PHREEQC {PHREEQC_GAS_PRESSURE_PA:.6e} Pa (relative {pressure_relative:.3e})",
        gas_phase.total_pressure_pa
    );

    let dissolved_c = carbon_molality(&solution);
    let dissolved_relative =
        (dissolved_c - PHREEQC_GAS_DISSOLVED_C_MOLALITY).abs() / PHREEQC_GAS_DISSOLVED_C_MOLALITY;
    assert!(
        dissolved_relative <= 0.02,
        "dissolved C {:.9e} mol/kg vs PHREEQC {:.9e} mol/kg (relative {dissolved_relative:.3e})",
        dissolved_c,
        PHREEQC_GAS_DISSOLVED_C_MOLALITY
    );

    // Ideal gas law and mass-action self-consistency in the solver result.
    let gas_constant = 8.314_462_618;
    let expected_partial = co2_gas.final_amount_mol * gas_constant * 298.15 / gas_phase.volume_m3;
    assert!((co2_gas.partial_pressure_pa - expected_partial).abs() / expected_partial < 1.0e-12);
    assert!(
        (co2_gas.fugacity_bar - expected_partial / 100_000.0).abs() / co2_gas.fugacity_bar
            < 1.0e-12
    );
    let dissolved_co2 = solution
        .species
        .iter()
        .find(|item| item.id == "CO2(aq)")
        .unwrap();
    let log10_k = -1.468_166_248_870_655_5;
    let k = 10_f64.powf(log10_k);
    let quotient = dissolved_co2.activity / co2_gas.fugacity_bar;
    assert!(
        (quotient - k).abs() / k < 1.0e-6,
        "a_CO2/f_CO2 = {quotient:.12e} vs K = {k:.12e}"
    );

    // Total carbon conservation across aqueous and gas phases.
    let carbon = solution.residuals.element_balances.get("C").unwrap();
    assert!((carbon.input_mol - 0.01).abs() < 1.0e-15);
    assert!(carbon.relative_residual < 1.0e-10);
    let carbon_residual = (carbon.input_mol
        - gas_phase
            .components
            .iter()
            .map(|component| component.final_amount_mol)
            .sum::<f64>()
        - solution
            .species
            .iter()
            .filter(|item| matches!(item.id.as_str(), "CO2(aq)" | "HCO3-" | "CO3-2"))
            .map(|item| item.amount_mol)
            .sum::<f64>())
    .abs();
    assert!(
        carbon_residual < 1.0e-12,
        "carbon closure = {carbon_residual:e}"
    );
}

#[test]
fn m4_initial_gas_in_headspace_equilibrates_and_conserves_carbon() {
    let pack = load_m4_gas_pack();
    let solution = run_equilibrium_scenario(
        &gas_scenario(Vec::new(), 0.001, vec![("co2_gas", 0.005)]),
        &pack,
    )
    .unwrap();
    assert!(solution.residuals.converged);
    let gas_phase = solution.gas_phase.as_ref().unwrap();
    let co2_gas = &gas_phase.components[0];
    assert_eq!(co2_gas.initial_amount_mol, 0.005);
    assert!(co2_gas.final_amount_mol > 0.0 && co2_gas.final_amount_mol < 0.005);
    assert!(gas_phase.total_pressure_pa > 0.0);
    let ph = solution.ph.unwrap();
    assert!((3.0..5.0).contains(&ph), "CO2 headspace pH = {ph}");
    let carbon = solution.residuals.element_balances.get("C").unwrap();
    assert!((carbon.input_mol - 0.005).abs() < 1.0e-15);
    assert!(carbon.relative_residual < 1.0e-10);
    assert!(solution.residuals.max_gas_equilibrium_log10_residual < 1.0e-8);
    let dissolved_c = carbon_molality(&solution);
    assert!(dissolved_c > 0.0);
    let dissolved_amount: f64 = solution
        .species
        .iter()
        .filter(|item| matches!(item.id.as_str(), "CO2(aq)" | "HCO3-" | "CO3-2"))
        .map(|item| item.amount_mol)
        .sum();
    let total = co2_gas.final_amount_mol + dissolved_amount;
    assert!(
        (total - 0.005).abs() < 1.0e-10,
        "gas + dissolved C = {total:.12e} mol"
    );
}

#[test]
fn m4_gas_input_validation_reports_bad_volume_and_unknown_gas() {
    let pack = load_m4_gas_pack();
    let error = run_equilibrium_scenario(
        &gas_scenario(vec![("CO2", 0.01)], -0.001, Vec::new()),
        &pack,
    )
    .unwrap_err();
    assert!(
        error.contains("gas volume must be finite and non-negative"),
        "{error}"
    );

    let error = run_equilibrium_scenario(
        &gas_scenario(Vec::new(), 0.001, vec![("methane", 0.001)]),
        &pack,
    )
    .unwrap_err();
    assert!(error.contains("unknown initial gas `methane`"), "{error}");
}
