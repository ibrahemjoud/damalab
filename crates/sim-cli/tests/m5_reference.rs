//! M5 analytic kinetics verification.
//!
//! All rate constants and species here are synthetic test fixtures, not
//! scientific data. Expected values come from closed-form first-order,
//! second-order and sequential first-order analytic solutions and the
//! Arrhenius equation.

#![allow(clippy::unwrap_used)]

mod support;

use sim_cli::{
    InitialKineticsSpecies, KINETICS_SCENARIO_SCHEMA_VERSION, KineticsScenario, KineticsTime,
    run_kinetics_scenario,
};
use sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K;
use sim_data::Unit;

fn amount_map(items: &[(&str, f64)]) -> Vec<InitialKineticsSpecies> {
    items
        .iter()
        .map(|(species, amount)| InitialKineticsSpecies {
            species: (*species).to_owned(),
            amount_mol: *amount,
        })
        .collect()
}

fn time_seconds(values: &[f64]) -> Vec<KineticsTime> {
    values
        .iter()
        .map(|value| KineticsTime {
            value: *value,
            unit: Unit::Second,
        })
        .collect()
}

fn arrhenius_k(pre_exponential: f64, activation_energy: f64, temperature_k: f64) -> f64 {
    pre_exponential * (-activation_energy / (GAS_CONSTANT_J_PER_MOL_K * temperature_k)).exp()
}

#[test]
fn m5_first_order_matches_analytic_solution() {
    let pack = support::first_order_pack(2.5, 5_000.0);
    let temperature_k = 298.15;
    let k = arrhenius_k(2.5, 5_000.0, temperature_k);
    let initial = 1.5;
    let times = [0.0, 0.5 / k, 1.0 / k, 3.0 / k, 7.0 / k];
    let scenario = KineticsScenario {
        schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
        temperature_k,
        volume_m3: 0.001,
        initial: amount_map(&[("A", initial)]),
        times: time_seconds(&times),
    };
    let solution = run_kinetics_scenario(&scenario, &pack).unwrap();
    assert_eq!(solution.species_ids, vec!["A".to_owned(), "B".to_owned()]);
    for (state, &time) in solution.states.iter().zip(times.iter()) {
        let expected_a = initial * (-k * time).exp();
        let expected_b = initial - expected_a;
        assert!(
            (state.amounts_mol[0] - expected_a).abs() <= 2.0e-5 * initial,
            "t={time}: A {} vs {expected_a}",
            state.amounts_mol[0]
        );
        assert!(
            (state.amounts_mol[1] - expected_b).abs() <= 2.0e-5 * initial,
            "t={time}: B {} vs {expected_b}",
            state.amounts_mol[1]
        );
    }
    assert!(solution.max_element_relative_residual < 1.0e-10);
    assert!(solution.charge_balance_mol.abs() < 1.0e-12);
    assert_eq!(solution.accuracy, sim_core::AccuracyLabel::Unknown);
    assert!(solution.accepted_steps > 0);
}

#[test]
fn m5_arrhenius_temperature_dependence_matches_analytic_solution() {
    let pack = support::first_order_pack(1.0e4, 42_000.0);
    let t1 = 298.15_f64;
    let t2 = 323.15_f64;
    let k1 = arrhenius_k(1.0e4, 42_000.0, t1);
    let k2 = arrhenius_k(1.0e4, 42_000.0, t2);
    let expected_ratio = (-42_000.0 / GAS_CONSTANT_J_PER_MOL_K * (1.0 / t2 - 1.0 / t1)).exp();
    assert!((k2 / k1 - expected_ratio).abs() / expected_ratio < 1.0e-12);
    for temperature in [t1, t2] {
        let k = arrhenius_k(1.0e4, 42_000.0, temperature);
        let time = 2.0 / k;
        let scenario = KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: temperature,
            volume_m3: 0.001,
            initial: amount_map(&[("A", 1.0)]),
            times: time_seconds(&[time]),
        };
        let solution = run_kinetics_scenario(&scenario, &pack).unwrap();
        let expected = (-2.0_f64).exp();
        let actual = solution.states[0].amounts_mol[0];
        assert!(
            (actual - expected).abs() <= 2.0e-5,
            "T={temperature}: A={actual} expected={expected}"
        );
    }
    let out_of_range = run_kinetics_scenario(
        &KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: 200.0,
            volume_m3: 0.001,
            initial: amount_map(&[("A", 1.0)]),
            times: time_seconds(&[1.0]),
        },
        &pack,
    )
    .unwrap_err();
    assert!(
        out_of_range.contains("valid range is [273.15, 373.15] K"),
        "{out_of_range}"
    );
}

#[test]
fn m5_second_order_matches_analytic_solution() {
    let pack = support::second_order_pack(1.0e-3, 2_000.0);
    let temperature_k = 298.15;
    let k = arrhenius_k(1.0e-3, 2_000.0, temperature_k);
    let initial = 1.2_f64;
    let volume = 0.002_f64;
    let times = [0.0, 10.0, 100.0, 500.0];
    let scenario = KineticsScenario {
        schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
        temperature_k,
        volume_m3: volume,
        initial: amount_map(&[("A", initial), ("B", initial)]),
        times: time_seconds(&times),
    };
    let solution = run_kinetics_scenario(&scenario, &pack).unwrap();
    for (state, &time) in solution.states.iter().zip(times.iter()) {
        let concentration0 = initial / volume;
        let expected_a = initial / (1.0 + k * concentration0 * time);
        let expected_c = initial - expected_a;
        for (actual, expected, name) in [
            (state.amounts_mol[0], expected_a, "A"),
            (state.amounts_mol[1], expected_a, "B"),
            (state.amounts_mol[2], expected_c, "C"),
        ] {
            assert!(
                (actual - expected).abs() <= 2.0e-5 * initial,
                "t={time} {name}: {actual} vs {expected}"
            );
        }
    }
    assert!(solution.max_element_relative_residual < 1.0e-10);
    assert!(solution.charge_balance_mol.abs() < 1.0e-12);
}

#[test]
fn m5_second_order_unequal_initial_matches_analytic_solution() {
    let pack = support::second_order_pack(2.0e-4, 1_500.0);
    let temperature_k = 310.15;
    let k = arrhenius_k(2.0e-4, 1_500.0, temperature_k);
    let volume = 0.001_f64;
    for (a0, b0, time) in [(1.0_f64, 0.4_f64, 200.0_f64), (0.3_f64, 1.0_f64, 50.0_f64)] {
        let scenario = KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k,
            volume_m3: volume,
            initial: amount_map(&[("A", a0), ("B", b0)]),
            times: time_seconds(&[time]),
        };
        let solution = run_kinetics_scenario(&scenario, &pack).unwrap();
        let c_a0 = a0 / volume;
        let c_b0 = b0 / volume;
        let d = c_a0 - c_b0;
        let (c_a, c_b) = if d.abs() < 1.0e-14 {
            let value = c_a0 / (1.0 + k * c_a0 * time);
            (value, value)
        } else {
            let value = d / (1.0 - (c_b0 / c_a0) * (-k * d * time).exp());
            (value, value - d)
        };
        let expected_a = (c_a * volume).clamp(0.0, a0);
        let expected_b = (c_b * volume).clamp(0.0, b0);
        let expected_c = a0 - expected_a;
        let state = &solution.states[0];
        let scale = a0.max(b0).max(1.0);
        assert!((state.amounts_mol[0] - expected_a).abs() <= 5.0e-5 * scale);
        assert!((state.amounts_mol[1] - expected_b).abs() <= 5.0e-5 * scale);
        assert!((state.amounts_mol[2] - expected_c).abs() <= 5.0e-5 * scale);
        assert!(solution.max_element_relative_residual < 1.0e-10);
    }
}

#[test]
fn m5_stiff_first_order_chain_matches_analytic_solution() {
    let k1 = 1.0e6_f64;
    let k2 = 1.0_f64;
    let pack = support::stiff_first_order_pack(k1, k2);
    let time = 1.0;
    let scenario = KineticsScenario {
        schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
        temperature_k: 298.15,
        volume_m3: 0.001,
        initial: amount_map(&[("A", 1.0)]),
        times: time_seconds(&[0.0, time]),
    };
    let solution = run_kinetics_scenario(&scenario, &pack).unwrap();
    let state = solution.states.last().unwrap();
    let e1 = (-k1 * time).exp();
    let e2 = (-k2 * time).exp();
    let expected_a = e1;
    let expected_b = k1 / (k2 - k1) * (e1 - e2);
    let expected_c = 1.0 - expected_a - expected_b;
    assert!(state.amounts_mol[0].abs() <= 1.0e-12);
    assert!((state.amounts_mol[1] - expected_b).abs() <= 5.0e-5);
    assert!((state.amounts_mol[2] - expected_c).abs() <= 5.0e-5);
    assert!(solution.max_element_relative_residual < 1.0e-10);
    assert!(solution.rejected_steps < solution.accepted_steps.max(1) * 100);
}

#[test]
fn m5_scenario_validation_reports_bad_inputs_clearly() {
    let pack = support::first_order_pack(1.0, 0.0);
    let duplicate = run_kinetics_scenario(
        &KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial: amount_map(&[("A", 1.0), ("A", 2.0)]),
            times: time_seconds(&[1.0]),
        },
        &pack,
    )
    .unwrap_err();
    assert!(
        duplicate.contains("duplicate initial species"),
        "{duplicate}"
    );

    let bad_unit = run_kinetics_scenario(
        &KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial: amount_map(&[("A", 1.0)]),
            times: vec![KineticsTime {
                value: 1.0,
                unit: Unit::Joule,
            }],
        },
        &pack,
    )
    .unwrap_err();
    assert!(bad_unit.contains("is not a time unit"), "{bad_unit}");

    let negative = run_kinetics_scenario(
        &KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial: amount_map(&[("A", -1.0)]),
            times: time_seconds(&[1.0]),
        },
        &pack,
    )
    .unwrap_err();
    assert!(negative.contains("finite and non-negative"), "{negative}");

    let unsorted = run_kinetics_scenario(
        &KineticsScenario {
            schema_version: KINETICS_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial: amount_map(&[("A", 1.0)]),
            times: time_seconds(&[2.0, 1.0]),
        },
        &pack,
    )
    .unwrap_err();
    assert!(unsorted.contains("non-decreasing"), "{unsorted}");
}
