//! M4 AgCl precipitation and CO2 fixed-volume gas comparisons against
//! recorded PHREEQC 3.8.6-17100 reference runs, plus property checks.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_cli::{
    EQUILIBRIUM_SCENARIO_SCHEMA_VERSION, EquilibriumScenario, GasPhaseScenario, HeatModeScenario,
    HeatScenario, InitialGas, InitialSolid, ReagentAddition, run_equilibrium_scenario,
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

// PHREEQC 3.8.6-17100 `phreeqc.dat` Fe/O2 redox reference (0.1 L fixed
// headspace, 1 kg water, Fe(2) 0.001 mol/kgw, Cl 0.002 mol/kgw, O2 gas initial
// 0.001 mol); see docs/reference/m4-phreeqc/fe_o2_redox.pqi and co2_heat.tsv.
const PHREEQC_REDOX_PH: f64 = 3.449_925_622_424;
const PHREEQC_REDOX_IONIC_STRENGTH: f64 = 2.718_513_017_410e-3;
const PHREEQC_REDOX_O2_GAS_MOL: f64 = 5.712_117_445_561e-4;
const PHREEQC_REDOX_O2_AQ_MOLALITY: f64 = 1.789_027_975_854e-4;
const PHREEQC_REDOX_MAJOR_SPECIES: [(&str, f64); 10] = [
    ("Fe+2", 2.202_895_340_097e-9),
    ("Fe+3", 3.691_626_002_420e-5),
    ("FeOH+2", 5.220_653_314_674e-4),
    ("Fe(OH)2+", 4.111_340_717_763e-4),
    ("Fe(OH)3", 1.410_161_907_047e-7),
    ("Fe2(OH)2+4", 1.167_450_045_640e-5),
    ("Fe3(OH)4+5", 1.587_145_120_448e-6),
    ("FeCl+2", 1.634_787_549_511e-6),
    ("FeCl2+", 1.163_081_145_382e-8),
    ("FeCl3", 2.072_422_891_190e-12),
];

// PHREEQC 3.8.6-17100 co2_heat reference: final total relative enthalpy minus
// initial gas enthalpy for the 1 L fixed-headspace run (initial gas
// 0.0100123838736 mol); see docs/reference/m4-phreeqc/co2_heat.pqi/tsv.
const PHREEQC_CO2_HEAT_DELTA_H_J: f64 = -90.889_525_181_939;

fn load_m4_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m4-agcl-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn load_m4_redox_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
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
        heat: None,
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
    // Tighter owner-requested gas-standard-state check (PHREEQC is atm-based;
    // DamaLab converts the curated gas logK to the 1 bar standard state).
    assert!(
        gas_relative <= 0.002,
        "CO2(g) {:.9e} mol vs PHREEQC {:.9e} mol (relative {gas_relative:.3e}, limit 0.2%)",
        co2_gas.final_amount_mol,
        PHREEQC_GAS_CO2_MOL
    );
    assert!(
        (ph - PHREEQC_GAS_PH).abs() <= 0.003,
        "CO2 gas pH {ph:.6} vs PHREEQC {PHREEQC_GAS_PH:.6} (limit 0.003)"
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
    let log10_k = -1.468_166_248_870_655_5 - 1.01325_f64.log10();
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

fn solution_species<'a>(
    solution: &'a sim_core::equilibrium::EquilibriumSolution,
    id: &str,
) -> &'a sim_core::equilibrium::SpeciesResult {
    solution
        .species
        .iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("species `{id}` not in solution"))
}

#[test]
fn m4_fe_o2_redox_matches_phreeqc_reference() {
    let pack = load_m4_redox_pack();
    let solution = run_equilibrium_scenario(
        &gas_scenario(vec![("FeCl2", 0.001)], 0.0001, vec![("o2_gas", 0.001)]),
        &pack,
    )
    .unwrap();
    assert!(solution.residuals.converged);
    assert!(
        solution.residuals.max_gas_equilibrium_log10_residual < 1.0e-8,
        "gas residual = {:e}",
        solution.residuals.max_gas_equilibrium_log10_residual
    );
    let ph = solution.ph.unwrap();
    assert!(
        (ph - PHREEQC_REDOX_PH).abs() <= 0.01,
        "Fe/O2 redox pH {ph:.6} vs PHREEQC {PHREEQC_REDOX_PH:.6}"
    );
    let ionic_relative = (solution.ionic_strength_mol_per_kg - PHREEQC_REDOX_IONIC_STRENGTH).abs()
        / PHREEQC_REDOX_IONIC_STRENGTH;
    assert!(
        ionic_relative <= 0.02,
        "ionic strength {:.6e} vs PHREEQC {:.6e} (relative {ionic_relative:.3e})",
        solution.ionic_strength_mol_per_kg,
        PHREEQC_REDOX_IONIC_STRENGTH
    );
    let gas_phase = solution.gas_phase.as_ref().unwrap();
    let o2_gas = &gas_phase.components[0];
    assert_eq!(o2_gas.id, "o2_gas");
    let gas_relative =
        (o2_gas.final_amount_mol - PHREEQC_REDOX_O2_GAS_MOL).abs() / PHREEQC_REDOX_O2_GAS_MOL;
    assert!(
        gas_relative <= 0.02,
        "O2(g) {:.9e} mol vs PHREEQC {:.9e} mol (relative {gas_relative:.3e})",
        o2_gas.final_amount_mol,
        PHREEQC_REDOX_O2_GAS_MOL
    );
    // Tighter owner-requested gas-standard-state checks.
    assert!(
        gas_relative <= 0.005,
        "O2(g) {:.9e} mol vs PHREEQC {:.9e} mol (relative {gas_relative:.3e}, limit 0.5%)",
        o2_gas.final_amount_mol,
        PHREEQC_REDOX_O2_GAS_MOL
    );
    let o2_aq = solution_species(&solution, "O2(aq)");
    let o2_aq_relative = (o2_aq.molality_mol_per_kg - PHREEQC_REDOX_O2_AQ_MOLALITY).abs()
        / PHREEQC_REDOX_O2_AQ_MOLALITY;
    assert!(
        o2_aq_relative <= 0.02,
        "O2(aq) {:.9e} mol/kg vs PHREEQC {:.9e} mol/kg (relative {o2_aq_relative:.3e})",
        o2_aq.molality_mol_per_kg,
        PHREEQC_REDOX_O2_AQ_MOLALITY
    );
    assert!(
        o2_aq_relative <= 0.005,
        "O2(aq) {:.9e} mol/kg vs PHREEQC {:.9e} mol/kg (relative {o2_aq_relative:.3e}, limit 0.5%)",
        o2_aq.molality_mol_per_kg,
        PHREEQC_REDOX_O2_AQ_MOLALITY
    );
    assert!(
        (ph - PHREEQC_REDOX_PH).abs() <= 0.003,
        "Fe/O2 redox pH {ph:.6} vs PHREEQC {PHREEQC_REDOX_PH:.6} (limit 0.003)"
    );
    for (id, expected) in PHREEQC_REDOX_MAJOR_SPECIES {
        let actual = solution_species(&solution, id).molality_mol_per_kg;
        let relative = (actual - expected).abs() / expected;
        assert!(
            relative <= 0.05,
            "{id}: DamaLab {actual:.9e} vs PHREEQC {expected:.9e} (relative {relative:.3e})"
        );
    }
    assert!(
        solution
            .residuals
            .element_balances
            .values()
            .all(|balance| balance.relative_residual < 1.0e-10)
    );
    assert!(
        solution.warnings.iter().any(|warning| {
            warning.contains("oxidation-state change")
                && warning.contains("Fe")
                && warning.contains("+2")
                && warning.contains("+3")
                && warning.contains("redox")
        }),
        "missing visible Fe oxidation-state warning: {:?}",
        solution.warnings
    );
    let fe = solution.residuals.element_balances.get("Fe").unwrap();
    assert!((fe.input_mol - 0.001).abs() < 1.0e-15);
    let cl = solution.residuals.element_balances.get("Cl").unwrap();
    assert!((cl.input_mol - 0.002).abs() < 1.0e-15);

    // Closed-system redox stoichiometry: 4 Fe(II) oxidized per O2 consumed.
    let fe3_species = [
        ("Fe+3", 1.0),
        ("FeOH+2", 1.0),
        ("Fe(OH)2+", 1.0),
        ("Fe(OH)3", 1.0),
        ("Fe(OH)4-", 1.0),
        ("Fe2(OH)2+4", 2.0),
        ("Fe3(OH)4+5", 3.0),
        ("FeCl+2", 1.0),
        ("FeCl2+", 1.0),
        ("FeCl3", 1.0),
    ];
    let fe3_mol: f64 = fe3_species
        .iter()
        .map(|(id, fe_atoms)| solution_species(&solution, id).amount_mol * fe_atoms)
        .sum();
    let o2_consumed_mol = 0.001 - o2_gas.final_amount_mol - o2_aq.amount_mol;
    let expected_o2 = fe3_mol / 4.0;
    let stoich_relative = (o2_consumed_mol - expected_o2).abs() / expected_o2;
    assert!(
        stoich_relative <= 1.0e-3,
        "O2 consumed {o2_consumed_mol:.9e} mol vs Fe(III)/4 {expected_o2:.9e} mol (relative {stoich_relative:.3e})"
    );

    // No disabled N/S/C redox species appear in this pack's model.
    for forbidden in ["NO3-", "NO2-", "N2", "NH4+", "SO4-2", "HS-", "CH4"] {
        assert!(
            solution.species.iter().all(|item| item.id != forbidden),
            "disabled redox species `{forbidden}` unexpectedly present"
        );
    }
}

#[test]
fn m4_co2_initial_gas_heat_matches_phreeqc_reference() {
    let pack = load_m4_gas_pack();
    let scenario = gas_scenario(Vec::new(), 0.001, vec![("co2_gas", 0.01)]);
    let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
    assert!(solution.residuals.converged);
    assert!(solution.heat_unavailable_reason.is_none());
    let heat = solution.heat.as_ref().unwrap();
    assert_eq!(heat.mode, sim_core::equilibrium::HeatMode::Isothermal);
    let relative =
        (heat.delta_h_j - PHREEQC_CO2_HEAT_DELTA_H_J).abs() / PHREEQC_CO2_HEAT_DELTA_H_J.abs();
    assert!(
        relative <= 0.02,
        "CO2 heat delta H {:.6} J vs PHREEQC {:.6} J (relative {relative:.3e})",
        heat.delta_h_j,
        PHREEQC_CO2_HEAT_DELTA_H_J
    );
    assert!(heat.delta_h_j < 0.0);
    assert!((heat.heat_released_isothermal_j + heat.delta_h_j).abs() < 1.0e-12);
    let expected_capacity = solution.solvent_amount_mol * 75.350_557_452_930_62;
    let capacity = heat.heat_capacity_j_per_k.unwrap();
    assert!((capacity - expected_capacity).abs() / expected_capacity < 1.0e-12);
    assert_eq!(heat.estimated_final_temperature_k, Some(298.15));
    assert_eq!(heat.accuracy, sim_core::AccuracyLabel::Estimated);

    // Independent enthalpy closure from the prepared model and reported amounts.
    let prepared = sim_data::prepare_equilibrium_pack(&pack).unwrap();
    let mut final_enthalpy = 0.0;
    for species in &prepared.model.species {
        let result = solution_species(&solution, &species.id);
        final_enthalpy += result.amount_mol * species.standard_enthalpy_j_per_mol.unwrap();
    }
    let gas_phase = solution.gas_phase.as_ref().unwrap();
    let gas = &gas_phase.components[0];
    let gas_enthalpy = prepared.model.gases[0].standard_enthalpy_j_per_mol.unwrap();
    final_enthalpy += gas.final_amount_mol * gas_enthalpy;
    let initial_enthalpy = gas.initial_amount_mol * gas_enthalpy;
    let independent_delta_h = final_enthalpy - initial_enthalpy;
    assert!(
        (independent_delta_h - heat.delta_h_j).abs() < 1.0e-8,
        "independent enthalpy {independent_delta_h} vs solver {}",
        heat.delta_h_j
    );
}

#[test]
fn m4_co2_adiabatic_and_heat_loss_modes_follow_formula() {
    let pack = load_m4_gas_pack();
    let mut scenario = gas_scenario(Vec::new(), 0.001, vec![("co2_gas", 0.01)]);
    scenario.heat = Some(HeatScenario {
        mode: HeatModeScenario::Adiabatic,
        room_temperature_k: None,
        heat_loss_coefficient_w_per_k: None,
        duration_s: None,
    });
    let adiabatic = run_equilibrium_scenario(&scenario, &pack).unwrap();
    let heat = adiabatic.heat.as_ref().unwrap();
    let capacity = heat.heat_capacity_j_per_k.unwrap();
    let expected_adiabatic = 298.15 - heat.delta_h_j / capacity;
    let actual_adiabatic = heat.estimated_final_temperature_k.unwrap();
    assert!(
        (actual_adiabatic - expected_adiabatic).abs() < 1.0e-12,
        "adiabatic T {actual_adiabatic} vs {expected_adiabatic}"
    );
    assert!(actual_adiabatic > 298.15);
    assert_eq!(heat.accuracy, sim_core::AccuracyLabel::Estimated);

    let room_temperature_k = 298.15;
    let coefficient = 10.0;
    let duration_s = 120.0;
    scenario.heat = Some(HeatScenario {
        mode: HeatModeScenario::Lossy,
        room_temperature_k: Some(room_temperature_k),
        heat_loss_coefficient_w_per_k: Some(coefficient),
        duration_s: Some(duration_s),
    });
    let lossy = run_equilibrium_scenario(&scenario, &pack).unwrap();
    let heat = lossy.heat.as_ref().unwrap();
    let expected_lossy = room_temperature_k
        + (expected_adiabatic - room_temperature_k) * (-coefficient * duration_s / capacity).exp();
    let actual_lossy = heat.estimated_final_temperature_k.unwrap();
    assert!(
        (actual_lossy - expected_lossy).abs() < 1.0e-12,
        "lossy T {actual_lossy} vs {expected_lossy}"
    );
    assert!(actual_lossy > room_temperature_k && actual_lossy < expected_adiabatic);

    // Heat is unavailable when initial additions are element totals only.
    let additions_only =
        run_equilibrium_scenario(&gas_scenario(vec![("CO2", 0.01)], 0.001, Vec::new()), &pack)
            .unwrap();
    assert!(additions_only.heat.is_none());
    let reason = additions_only.heat_unavailable_reason.unwrap();
    assert!(reason.contains("initial reagent additions"), "{reason}");
}

#[test]
fn m4_heat_scenario_options_are_validated() {
    let pack = load_m4_gas_pack();
    let mut scenario = gas_scenario(Vec::new(), 0.001, vec![("co2_gas", 0.01)]);
    scenario.heat = Some(HeatScenario {
        mode: HeatModeScenario::Lossy,
        room_temperature_k: None,
        heat_loss_coefficient_w_per_k: Some(1.0),
        duration_s: Some(1.0),
    });
    let error = run_equilibrium_scenario(&scenario, &pack).unwrap_err();
    assert!(error.contains("room_temperature_k is required"), "{error}");

    scenario.heat = Some(HeatScenario {
        mode: HeatModeScenario::Isothermal,
        room_temperature_k: Some(298.15),
        heat_loss_coefficient_w_per_k: None,
        duration_s: None,
    });
    let error = run_equilibrium_scenario(&scenario, &pack).unwrap_err();
    assert!(error.contains("require mode = \"lossy\""), "{error}");

    scenario.heat = Some(HeatScenario {
        mode: HeatModeScenario::Lossy,
        room_temperature_k: Some(298.15),
        heat_loss_coefficient_w_per_k: Some(-1.0),
        duration_s: Some(1.0),
    });
    let error = run_equilibrium_scenario(&scenario, &pack).unwrap_err();
    assert!(
        error.contains("heat-loss coefficient must be finite and non-negative"),
        "{error}"
    );
}

#[test]
fn m4_co2_heat_energy_balance_holds_over_initial_gas_amounts() {
    let pack = load_m4_gas_pack();
    let prepared = sim_data::prepare_equilibrium_pack(&pack).unwrap();
    for amount_mol in [0.002, 0.005, 0.01, 0.02] {
        let scenario = gas_scenario(Vec::new(), 0.001, vec![("co2_gas", amount_mol)]);
        let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
        assert!(solution.residuals.converged);
        let heat = solution.heat.as_ref().unwrap();
        let gas_phase = solution.gas_phase.as_ref().unwrap();
        let gas = &gas_phase.components[0];
        let gas_enthalpy = prepared.model.gases[0].standard_enthalpy_j_per_mol.unwrap();
        let mut final_enthalpy = gas.final_amount_mol * gas_enthalpy;
        for species in &prepared.model.species {
            let result = solution_species(&solution, &species.id);
            final_enthalpy += result.amount_mol * species.standard_enthalpy_j_per_mol.unwrap();
        }
        let initial_enthalpy = amount_mol * gas_enthalpy;
        let expected = final_enthalpy - initial_enthalpy;
        assert!(
            (heat.delta_h_j - expected).abs() < 1.0e-8,
            "initial {amount_mol} mol: delta H {} vs independent {expected}",
            heat.delta_h_j
        );
        assert!((heat.heat_released_isothermal_j + heat.delta_h_j).abs() < 1.0e-12);
        // Carbon mass balance closes across aqueous and gas phases.
        let carbon = solution.residuals.element_balances.get("C").unwrap();
        assert!((carbon.input_mol - amount_mol).abs() < 1.0e-15);
        assert!(carbon.relative_residual < 1.0e-10);
        let dissolved_c: f64 = solution
            .species
            .iter()
            .filter(|item| matches!(item.id.as_str(), "CO2(aq)" | "HCO3-" | "CO3-2"))
            .map(|item| item.amount_mol)
            .sum();
        let closure = (dissolved_c + gas.final_amount_mol - amount_mol).abs();
        assert!(
            closure < 1.0e-10,
            "initial {amount_mol} mol: C closure {closure:e}"
        );
    }
}
