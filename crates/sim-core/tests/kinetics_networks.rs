#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use sim_core::kinetics::{
    KineticRateLaw, KineticReaction, KineticSpecies, KineticsError, KineticsInput, KineticsModel,
    KineticsOptions, solve_kinetics,
};

fn species(id: &str, composition: &[(&str, u32)]) -> KineticSpecies {
    KineticSpecies {
        id: id.to_owned(),
        name: id.to_owned(),
        charge: 0,
        composition: composition
            .iter()
            .map(|(element, count)| ((*element).to_owned(), *count))
            .collect(),
    }
}

fn first_order_reaction(
    id: &str,
    terms: Vec<(usize, f64)>,
    order_species: usize,
    pre_exponential_si: f64,
) -> KineticReaction {
    KineticReaction {
        id: id.to_owned(),
        reaction_id: format!("stoich_{id}"),
        terms,
        rate_law: KineticRateLaw::MassAction {
            orders: vec![(order_species, 1.0)],
            pre_exponential_si,
            activation_energy_j_per_mol: 0.0,
            total_order: 1,
            temperature_range: (273.15, 373.15),
        },
        source: "synthetic-test-fixture".to_owned(),
        accuracy: sim_core::AccuracyLabel::Unknown,
    }
}

fn model(species: Vec<KineticSpecies>, reactions: Vec<KineticReaction>) -> KineticsModel {
    KineticsModel {
        id: "synthetic-network".to_owned(),
        name: "Synthetic reaction network test fixture".to_owned(),
        species,
        reactions,
        accuracy: sim_core::AccuracyLabel::Unknown,
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    }
}

fn input(initial: &[(&str, f64)], volume_m3: f64) -> KineticsInput {
    KineticsInput {
        temperature_k: 298.15,
        volume_m3,
        initial_amounts_mol: initial
            .iter()
            .map(|(id, amount)| ((*id).to_owned(), *amount))
            .collect::<BTreeMap<_, _>>(),
    }
}

#[test]
fn reversible_first_order_pair_matches_analytic_relaxation() {
    let kf = 0.4_f64;
    let kb = 0.1_f64;
    let a = species("A", &[("C", 1)]);
    let b = species("B", &[("C", 1)]);
    let network = model(
        vec![a, b],
        vec![
            first_order_reaction("forward", vec![(0, -1.0), (1, 1.0)], 0, kf),
            first_order_reaction("reverse", vec![(1, -1.0), (0, 1.0)], 1, kb),
        ],
    );
    let times = [0.0, 0.5, 1.5, 4.0, 8.0];
    let solution = solve_kinetics(
        &network,
        &input(&[("A", 1.0)], 0.001),
        &times,
        &KineticsOptions::default(),
    )
    .unwrap();
    let equilibrium_a = kb / (kf + kb);
    for (time, state) in times.iter().zip(solution.states.iter()) {
        let expected_a = equilibrium_a + (1.0 - equilibrium_a) * (-(kf + kb) * time).exp();
        let expected_b = 1.0 - expected_a;
        assert!(
            (state.amounts_mol[0] - expected_a).abs() < 1.0e-5,
            "t={time}: A {} vs {expected_a}",
            state.amounts_mol[0]
        );
        assert!(
            (state.amounts_mol[1] - expected_b).abs() < 1.0e-5,
            "t={time}: B {} vs {expected_b}",
            state.amounts_mol[1]
        );
    }
    assert!(solution.max_element_relative_residual < 1.0e-10);
    assert!(solution.charge_balance_mol.abs() < 1.0e-12);
}

#[test]
fn parallel_first_order_pathways_match_analytic_branching() {
    let k1 = 0.3_f64;
    let k2 = 0.7_f64;
    let total = k1 + k2;
    let network = model(
        vec![
            species("A", &[("C", 1)]),
            species("B", &[("C", 1)]),
            species("C", &[("C", 1)]),
        ],
        vec![
            first_order_reaction("to_b", vec![(0, -1.0), (1, 1.0)], 0, k1),
            first_order_reaction("to_c", vec![(0, -1.0), (2, 1.0)], 0, k2),
        ],
    );
    let times = [0.0, 0.25, 1.0, 3.0];
    let solution = solve_kinetics(
        &network,
        &input(&[("A", 1.0)], 0.001),
        &times,
        &KineticsOptions::default(),
    )
    .unwrap();
    for (time, state) in times.iter().zip(solution.states.iter()) {
        let remaining = (-total * time).exp();
        let expected_b = k1 / total * (1.0 - remaining);
        let expected_c = k2 / total * (1.0 - remaining);
        assert!((state.amounts_mol[0] - remaining).abs() < 1.0e-5);
        assert!((state.amounts_mol[1] - expected_b).abs() < 1.0e-5);
        assert!((state.amounts_mol[2] - expected_c).abs() < 1.0e-5);
    }
    assert!(solution.max_element_relative_residual < 1.0e-10);
}

#[test]
fn catalytic_rate_law_uses_catalyst_order_without_consuming_catalyst() {
    // Synthetic catalysed A -> C with inert B in the rate law only.
    let network = model(
        vec![
            species("A", &[("X", 1)]),
            species("B", &[("Y", 1)]),
            species("C", &[("X", 1)]),
        ],
        vec![KineticReaction {
            id: "catalysed_a_to_c".to_owned(),
            reaction_id: "stoich_a_to_c".to_owned(),
            terms: vec![(0, -1.0), (2, 1.0)],
            rate_law: KineticRateLaw::MassAction {
                orders: vec![(0, 1.0), (1, 1.0)],
                pre_exponential_si: 1.0e-3,
                activation_energy_j_per_mol: 0.0,
                total_order: 2,
                temperature_range: (273.15, 373.15),
            },
            source: "synthetic-test-fixture".to_owned(),
            accuracy: sim_core::AccuracyLabel::Unknown,
        }],
    );
    let volume = 0.001_f64;
    let catalyst_amount = 0.5_f64;
    let effective_k = 1.0e-3 * (catalyst_amount / volume);
    let times = [0.0, 0.5, 1.5];
    let solution = solve_kinetics(
        &network,
        &input(&[("A", 1.0), ("B", catalyst_amount)], volume),
        &times,
        &KineticsOptions::default(),
    )
    .unwrap();
    for (time, state) in times.iter().zip(solution.states.iter()) {
        let expected_a = (-effective_k * time).exp();
        assert!((state.amounts_mol[0] - expected_a).abs() < 1.0e-5);
        assert!((state.amounts_mol[2] - (1.0 - expected_a)).abs() < 1.0e-5);
        assert!((state.amounts_mol[1] - catalyst_amount).abs() < 1.0e-12);
    }
    assert!(solution.max_element_relative_residual < 1.0e-10);
}

#[test]
fn general_mass_action_fractional_order_and_modified_arrhenius_match_analytic() {
    let pre_exponential = 1.0e-4_f64;
    let activation_energy = 10_000.0_f64;
    let temperature_exponent = 0.5_f64;
    let order = 0.75_f64;
    let rate_law = KineticRateLaw::GeneralMassAction {
        orders: vec![(0, order)],
        pre_exponential_si: pre_exponential,
        activation_energy_j_per_mol: activation_energy,
        temperature_exponent,
        temperature_range: (273.15, 373.15),
    };
    let t1 = 298.15_f64;
    let t2 = 323.15_f64;
    let k1 = rate_law.rate_constant(t1).unwrap();
    let expected_k1 = pre_exponential
        * t1.powf(temperature_exponent)
        * (-activation_energy / (sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K * t1)).exp();
    assert!((k1 - expected_k1).abs() / expected_k1 < 1.0e-12);
    let k2 = rate_law.rate_constant(t2).unwrap();
    let expected_k2 = pre_exponential
        * t2.powf(temperature_exponent)
        * (-activation_energy / (sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K * t2)).exp();
    assert!((k2 - expected_k2).abs() / expected_k2 < 1.0e-12);

    let network = model(
        vec![species("A", &[("C", 1)]), species("B", &[("C", 1)])],
        vec![KineticReaction {
            id: "fractional_a_to_b".to_owned(),
            reaction_id: "stoich_a_to_b".to_owned(),
            terms: vec![(0, -1.0), (1, 1.0)],
            rate_law,
            source: "synthetic-test-fixture".to_owned(),
            accuracy: sim_core::AccuracyLabel::Unknown,
        }],
    );
    let time = 500.0;
    let solution = solve_kinetics(
        &network,
        &input(&[("A", 1.0)], 1.0),
        &[time],
        &KineticsOptions::default(),
    )
    .unwrap();
    let scale = 1.0 - (1.0 - order) * k1 * time;
    let expected_a = scale.powf(1.0 / (1.0 - order));
    let actual_a = solution.states[0].amounts_mol[0];
    assert!(
        (actual_a - expected_a).abs() < 1.0e-4,
        "A {actual_a} vs {expected_a}"
    );
    assert!((solution.states[0].amounts_mol[1] - (1.0 - expected_a)).abs() < 1.0e-4);
    assert!(solution.max_element_relative_residual < 1.0e-10);
}

#[test]
fn invalid_general_rate_law_parameters_are_rejected() {
    let rate_law = KineticRateLaw::GeneralMassAction {
        orders: vec![(0, 0.0)],
        pre_exponential_si: 1.0,
        activation_energy_j_per_mol: 0.0,
        temperature_exponent: 0.0,
        temperature_range: (273.15, 373.15),
    };
    let network = model(
        vec![species("A", &[("C", 1)]), species("B", &[("C", 1)])],
        vec![KineticReaction {
            id: "bad_general".to_owned(),
            reaction_id: "stoich".to_owned(),
            terms: vec![(0, -1.0), (1, 1.0)],
            rate_law,
            source: "synthetic-test-fixture".to_owned(),
            accuracy: sim_core::AccuracyLabel::Unknown,
        }],
    );
    let error = solve_kinetics(
        &network,
        &input(&[("A", 1.0)], 1.0),
        &[1.0],
        &KineticsOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, KineticsError::InvalidModel(_)), "{error}");
}
