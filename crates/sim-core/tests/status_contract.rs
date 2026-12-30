#![allow(clippy::unwrap_used)]

use sim_core::equilibrium::EquilibriumError;
use sim_core::gas_equilibrium::GasEquilibriumError;
use sim_core::kinetics::{
    KineticRateLaw, KineticReaction, KineticSpecies, KineticsError, KineticsInput, KineticsModel,
    KineticsOptions, solve_kinetics,
};
use sim_core::network::{NetworkDiagnostic, NetworkError};
use sim_core::status::{SimulationOutcome, SimulationStatus};
use std::collections::BTreeMap;

#[test]
fn status_names_and_success_predicate_are_stable() {
    assert_eq!(SimulationStatus::Success.as_str(), "success");
    assert_eq!(
        SimulationStatus::SuccessWithWarnings.as_str(),
        "success_with_warnings"
    );
    assert_eq!(
        SimulationStatus::UnsupportedModel.as_str(),
        "unsupported_model"
    );
    assert_eq!(SimulationStatus::MissingData.as_str(), "missing_data");
    assert_eq!(
        SimulationStatus::OutOfValidityRange.as_str(),
        "out_of_validity_range"
    );
    assert_eq!(SimulationStatus::NonConvergence.as_str(), "non_convergence");
    assert_eq!(
        SimulationStatus::NumericalFailure.as_str(),
        "numerical_failure"
    );
    assert_eq!(
        SimulationStatus::InvalidChemicalSystem.as_str(),
        "invalid_chemical_system"
    );
    assert!(SimulationStatus::Success.is_success());
    assert!(SimulationStatus::SuccessWithWarnings.is_success());
    assert!(!SimulationStatus::NonConvergence.is_success());
    assert!(!SimulationStatus::MissingData.is_success());
}

#[test]
fn solver_errors_map_to_common_status() {
    assert_eq!(
        EquilibriumError::UnsupportedPressure(2.0e5).simulation_status(),
        SimulationStatus::OutOfValidityRange
    );
    assert_eq!(
        EquilibriumError::InvalidModel("bad".to_owned()).simulation_status(),
        SimulationStatus::InvalidChemicalSystem
    );
    assert_eq!(
        EquilibriumError::NonConvergence {
            iterations: 3,
            max_mass_action_log10_residual: 1.0,
            max_balance_relative_residual: 1.0,
            message: "x".to_owned()
        }
        .simulation_status(),
        SimulationStatus::NonConvergence
    );
    assert_eq!(
        KineticsError::TemperatureOutOfRange {
            component: "rate law".to_owned(),
            temperature_k: 100.0,
            min_k: 273.15,
            max_k: 373.15
        }
        .simulation_status(),
        SimulationStatus::OutOfValidityRange
    );
    assert_eq!(
        KineticsError::Conservation("bad".to_owned()).simulation_status(),
        SimulationStatus::NumericalFailure
    );
    assert_eq!(
        GasEquilibriumError::Thermo("missing interval".to_owned()).simulation_status(),
        SimulationStatus::MissingData
    );
    assert_eq!(
        GasEquilibriumError::InvalidModel("bad".to_owned()).simulation_status(),
        SimulationStatus::InvalidChemicalSystem
    );
    let network_error = NetworkError {
        diagnostics: vec![NetworkDiagnostic::EmptySpecies],
    };
    assert_eq!(
        network_error.simulation_status(),
        SimulationStatus::InvalidChemicalSystem
    );
}

#[test]
fn kinetic_solution_exposes_common_outcome_interface() {
    let species = |id: &str| KineticSpecies {
        id: id.to_owned(),
        name: id.to_owned(),
        charge: 0,
        composition: BTreeMap::from([("C".to_owned(), 1)]),
    };
    let model = KineticsModel {
        id: "status-test".to_owned(),
        name: "Status test".to_owned(),
        species: vec![species("A"), species("B")],
        reactions: vec![KineticReaction {
            id: "a_to_b".to_owned(),
            reaction_id: "r_a_to_b".to_owned(),
            terms: vec![(0, -1.0), (1, 1.0)],
            rate_law: KineticRateLaw::MassAction {
                orders: vec![(0, 1.0)],
                pre_exponential_si: 1.0,
                activation_energy_j_per_mol: 0.0,
                total_order: 1,
                temperature_range: (273.15, 373.15),
            },
            source: "synthetic-status-fixture".to_owned(),
            accuracy: sim_core::AccuracyLabel::Unknown,
        }],
        accuracy: sim_core::AccuracyLabel::Unknown,
        note: Some("Synthetic status test fixture; not scientific data.".to_owned()),
    };
    let solution = solve_kinetics(
        &model,
        &KineticsInput {
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial_amounts_mol: BTreeMap::from([("A".to_owned(), 1.0)]),
        },
        &[1.0],
        &KineticsOptions::default(),
    )
    .unwrap();
    assert_eq!(solution.simulation_status(), SimulationStatus::Success);
    assert!(solution.diagnostic_warnings().is_empty());
    assert_eq!(solution.accuracy_label(), sim_core::AccuracyLabel::Unknown);
    assert!(solution.method_name().contains("TR-BDF2"));
}
