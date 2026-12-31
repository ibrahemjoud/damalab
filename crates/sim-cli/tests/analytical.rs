//! Headless analytical-titration tests.
//!
//! PHREEQC comparison points are the recorded M3 reference values from
//! `docs/reference/m3-phreeqc/` (PHREEQC 3.8.6-17100, `phreeqc.dat`). The
//! strong/weak-acid curve tests also use independent analytic/charge-balance
//! checks. Synthetic noise/uncertainty settings are test fixtures.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use sim_cli::{
    ANALYTICAL_SCENARIO_SCHEMA_VERSION, AnalyticalTitrationScenario, GravimetryReagent,
    GravimetryScenario, HiddenTrueSample, TitrantSpec, format_gravimetry_report,
    format_isotope_report, format_titration_report, parse_analytical_scenario_toml,
    run_gravimetry_scenario, run_titration_scenario,
};
use sim_core::analytical::IndicatorState;
use sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K;
use sim_data::DataPack;

fn load_m3_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn load_m6_pack() -> DataPack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    let text = fs::read_to_string(path).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn strong_acid_scenario(
    noise: f64,
    seed: u64,
    indicator: Option<&str>,
) -> AnalyticalTitrationScenario {
    AnalyticalTitrationScenario {
        schema_version: ANALYTICAL_SCENARIO_SCHEMA_VERSION,
        temperature_k: 298.15,
        pressure_pa: 100_000.0,
        initial_water_mass_kg: 1.0,
        sample_volume_ml: 1000.0,
        sample_volume_uncertainty_ml: Some(0.1),
        hidden_true: HiddenTrueSample {
            analyte_formula: "HCl".to_owned(),
            concentration_mol_per_l: 0.001,
            analyte_mol_per_titrant_mol: 1.0,
        },
        titrant: TitrantSpec {
            formula: "NaOH".to_owned(),
            concentration_mol_per_l: 0.1,
            solvent_water_kg_per_l: Some(0.0),
            concentration_uncertainty_mol_per_l: Some(0.0001),
        },
        max_volume_ml: 12.0,
        step_volume_ml: 0.1,
        ph_noise_sigma: noise,
        seed,
        indicator: indicator.map(str::to_owned),
    }
}

fn weak_acid_scenario() -> AnalyticalTitrationScenario {
    AnalyticalTitrationScenario {
        schema_version: ANALYTICAL_SCENARIO_SCHEMA_VERSION,
        temperature_k: 298.15,
        pressure_pa: 100_000.0,
        initial_water_mass_kg: 1.0,
        sample_volume_ml: 1000.0,
        sample_volume_uncertainty_ml: None,
        hidden_true: HiddenTrueSample {
            analyte_formula: "CH3COOH".to_owned(),
            concentration_mol_per_l: 0.1,
            analyte_mol_per_titrant_mol: 1.0,
        },
        titrant: TitrantSpec {
            formula: "NaOH".to_owned(),
            concentration_mol_per_l: 0.1,
            solvent_water_kg_per_l: Some(0.0),
            concentration_uncertainty_mol_per_l: None,
        },
        max_volume_ml: 1100.0,
        step_volume_ml: 20.0,
        ph_noise_sigma: 0.0,
        seed: 0,
        indicator: None,
    }
}

#[test]
fn strong_acid_strong_base_curve_matches_phreeqc_and_analytic_checks() {
    let pack = load_m3_pack();
    let scenario = strong_acid_scenario(0.0, 7, None);
    let report = run_titration_scenario(&scenario, &pack).unwrap();
    assert!(report.curve.all_converged);
    assert!(report.curve.max_element_relative_residual < 1.0e-10);
    assert!(report.curve.max_charge_balance_mol < 1.0e-9);
    let initial = &report.curve.points[0];
    assert_eq!(initial.volume_ml, 0.0);
    // Recorded PHREEQC 3.8.6-17100 M3 reference for 0.001 mol/kg HCl.
    assert!(
        (initial.true_ph - 3.014_886_634_173).abs() <= 0.01,
        "initial pH {:.9}",
        initial.true_ph
    );
    // Independent analytic check: 0.1 M NaOH addition at 5 mL is half the
    // 10 mL equivalence volume, leaving 5e-4 mol HCl in about 1 kg water;
    // strong-acid pH is approximately -log10(5e-4) = 3.301.
    let half = report
        .curve
        .points
        .iter()
        .find(|point| (point.volume_ml - 5.0).abs() < 1.0e-9)
        .unwrap();
    assert!(half.true_ph > initial.true_ph);
    assert!(
        (half.true_ph - 3.301).abs() < 0.08,
        "half pH {:.6}",
        half.true_ph
    );
    // Equivalence is near 10 mL; pH should be near neutral water.
    let eq = report
        .curve
        .points
        .iter()
        .find(|point| (point.volume_ml - 10.0).abs() < 1.0e-9)
        .unwrap();
    assert!(
        (eq.true_ph - 7.0).abs() < 0.3,
        "equivalence pH {:.6}",
        eq.true_ph
    );
    let endpoint = report.endpoint.as_ref().unwrap();
    let equivalence = report.equivalence_volume_ml.unwrap();
    assert!((equivalence - 10.0).abs() < 1.0e-9);
    assert!(endpoint.endpoint_volume_ml > 0.0);
    assert!(
        (endpoint.endpoint_volume_ml - equivalence).abs() <= 0.2,
        "endpoint {:.6} vs equivalence {:.6}",
        endpoint.endpoint_volume_ml,
        equivalence
    );
}

#[test]
fn weak_acid_strong_base_curve_matches_phreeqc_and_analytic_checks() {
    let pack = load_m3_pack();
    let scenario = weak_acid_scenario();
    let report = run_titration_scenario(&scenario, &pack).unwrap();
    assert!(report.curve.all_converged);
    assert!(report.curve.max_element_relative_residual < 1.0e-10);
    assert!(report.curve.max_charge_balance_mol < 1.0e-9);
    let initial = &report.curve.points[0];
    // Recorded PHREEQC 3.8.6-17100 M3 reference for 0.1 mol/kg acetic acid.
    assert!(
        (initial.true_ph - 2.881_034_870_813).abs() <= 0.01,
        "initial pH {:.9}",
        initial.true_ph
    );
    let equivalence = report.equivalence_volume_ml.unwrap();
    assert!((equivalence - 1000.0).abs() < 1.0e-6);
    // At half-equivalence the buffer pH is near the acid pKa (4.757...).
    let half = report
        .curve
        .points
        .iter()
        .find(|point| (point.volume_ml - 500.0).abs() < 1.0e-6)
        .unwrap();
    assert!(
        (half.true_ph - 4.757).abs() < 0.15,
        "half pH {:.6}",
        half.true_ph
    );
    // Near equivalence pH is basic because acetate is a weak base; it must
    // rise well above the initial acid pH and remain solved.
    let eq = report
        .curve
        .points
        .iter()
        .find(|point| (point.volume_ml - 1000.0).abs() < 1.0e-6)
        .unwrap();
    assert!(
        eq.true_ph > 8.0,
        "weak-acid equivalence pH {:.6}",
        eq.true_ph
    );
    let endpoint = report.endpoint.as_ref().unwrap();
    assert!(
        (endpoint.endpoint_volume_ml - equivalence).abs() <= 20.0,
        "endpoint {:.6} vs equivalence {:.6}",
        endpoint.endpoint_volume_ml,
        equivalence
    );
    // The weak-acid curve is not a strong-acid curve.
    let strong = run_titration_scenario(&strong_acid_scenario(0.0, 7, None), &pack).unwrap();
    assert!(
        strong
            .curve
            .points
            .iter()
            .any(|point| (point.volume_ml - 5.0).abs() < 1.0e-9 && point.true_ph < 4.0)
    );
}

#[test]
fn recovery_of_known_concentration_is_within_stated_uncertainty() {
    let pack = load_m3_pack();
    let scenario = strong_acid_scenario(0.01, 123, None);
    let report = run_titration_scenario(&scenario, &pack).unwrap();
    let inferred = report.inferred.as_ref().unwrap();
    let value = inferred.value.unwrap();
    let uncertainty = inferred.uncertainty.unwrap();
    assert!(uncertainty > 0.0);
    let truth = report.hidden_true_concentration_mol_per_l;
    let error = (value - truth).abs();
    assert!(
        error <= 3.0 * uncertainty,
        "inferred {value:.9} ± {uncertainty:.9} vs hidden truth {truth:.9}; error {error:.9}"
    );
    assert_ne!(*report.equivalence_volume_ml.as_ref().unwrap(), 0.0);
    // The report keeps hidden truth separate and states it was not used in inference.
    let text = format_titration_report(&pack, "synthetic.toml", &scenario, &report);
    assert!(text.contains("inferred concentration (from endpoint only)"));
    assert!(text.contains("hidden true concentration"));
    assert!(text.contains("not used in inference"));
    assert!(!inferred.assumptions.is_empty());
}

#[test]
fn titrant_noise_is_seeded_and_reproducible() {
    let pack = load_m3_pack();
    let scenario = strong_acid_scenario(0.02, 99, None);
    let first = run_titration_scenario(&scenario, &pack).unwrap();
    let second = run_titration_scenario(&scenario, &pack).unwrap();
    assert_eq!(first.curve.points.len(), second.curve.points.len());
    for (a, b) in first.curve.points.iter().zip(&second.curve.points) {
        assert_eq!(a.true_ph.to_bits(), b.true_ph.to_bits());
        assert_eq!(a.observed_ph.to_bits(), b.observed_ph.to_bits());
    }
    let mut different_seed = scenario.clone();
    different_seed.seed = 100;
    let third = run_titration_scenario(&different_seed, &pack).unwrap();
    assert!(
        first
            .curve
            .points
            .iter()
            .zip(&third.curve.points)
            .any(|(a, b)| (a.observed_ph - b.observed_ph).abs() > 0.0)
    );
}

#[test]
fn unsourced_indicator_returns_unknown() {
    let pack = load_m3_pack();
    let scenario = strong_acid_scenario(0.0, 1, Some("phenolphthalein"));
    let report = run_titration_scenario(&scenario, &pack).unwrap();
    match report.indicator.as_ref() {
        Some(IndicatorState::Unknown {
            indicator_id,
            reason,
        }) => {
            assert_eq!(indicator_id, "phenolphthalein");
            assert!(reason.contains("no approved"));
        }
        other => panic!("expected Unknown indicator, got {other:?}"),
    }
    let text = format_titration_report(&pack, "synthetic.toml", &scenario, &report);
    assert!(text.contains("indicator phenolphthalein: Unknown"));
}

#[test]
fn agcl_gravimetry_matches_phreeqc_precipitate_and_ideal_mass() {
    let pack = load_m6_pack();
    // Molar mass AgCl = Ag(107.868) + Cl(35.453) g/mol from the approved
    // phreeqc.dat/wateq4f.dat gfw records = 0.143321 kg/mol.
    let molar_mass_kg_per_mol = 0.143_321;
    let scenario = GravimetryScenario {
        schema_version: ANALYTICAL_SCENARIO_SCHEMA_VERSION,
        temperature_k: 298.15,
        pressure_pa: 100_000.0,
        water_mass_kg: 1.0,
        additions: vec![
            GravimetryReagent {
                formula: "AgNO3".to_owned(),
                amount_mol: 0.001,
            },
            GravimetryReagent {
                formula: "NaCl".to_owned(),
                amount_mol: 0.001,
            },
        ],
        phase_id: "cerargyrite".to_owned(),
        molar_mass_kg_per_mol,
        molar_mass_uncertainty_kg_per_mol: Some(1.0e-6), // synthetic instrument/record uncertainty
        soluble_loss_mol: 0.0,
        transfer_recovery_fraction: 1.0,
        coprecipitated_mass_kg: 0.0,
        residual_moisture_mass_kg: 0.0,
        drying_decomposition_fraction: 0.0,
        balance_resolution_kg: Some(1.0e-7), // synthetic balance fixture
        balance_uncertainty_kg: Some(5.0e-8), // synthetic balance fixture
    };
    let report = run_gravimetry_scenario(&scenario, &pack).unwrap();
    assert!(report.converged);
    assert!(report.max_element_relative_residual < 1.0e-10);
    assert!(report.charge_balance_mol.abs() < 1.0e-9);
    // Recorded M4 PHREEQC reference AgCl amount for this mixture.
    let phreeqc_agcl_mol = 9.858_414e-4;
    let relative = (report.precipitate_mol - phreeqc_agcl_mol).abs() / phreeqc_agcl_mol;
    assert!(
        relative <= 0.02,
        "AgCl mol {:.9e} vs PHREEQC {:.9e} (relative {:.3e})",
        report.precipitate_mol,
        phreeqc_agcl_mol,
        relative
    );
    assert!((report.precipitate_mol - 9.858_434e-4).abs() < 1.0e-8);
    let expected_ideal = report.precipitate_mol * molar_mass_kg_per_mol;
    assert!((report.gravimetric.ideal_mass_kg - expected_ideal).abs() < 1.0e-15);
    assert!(report.gravimetric.uncertainty_kg.unwrap() > 0.0);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("ideal estimate"))
    );
    let text = format_gravimetry_report(&pack, "synthetic.toml", &scenario, &report);
    assert!(text.contains("final dry mass"));
    assert!(text.contains("accuracy: estimated"));
    assert!(text.contains("no soluble loss"));
}

#[test]
fn approved_iaea_csv_generates_agcl_isotope_report() {
    let csv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/imported/iaea-livechart-ground-states-2023-10-18/ground_states.csv");
    let bytes = fs::read(csv_path).unwrap();
    let report = format_isotope_report(&bytes, "AgCl", 0, Some(50_000.0)).unwrap();
    assert!(report.contains("monoisotopic mass"));
    assert!(report.contains("AgCl"));
    // Ag has two abundant isotopes and Cl has two, giving at least four
    // resolved isotope-envelope peaks for the combined neutral formula.
    let peaks_line = report
        .lines()
        .find(|line| line.starts_with("peaks:"))
        .unwrap();
    let peak_count: usize = peaks_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(peak_count >= 4, "peak count {peak_count}");
    assert!(report.contains("resolved_from_previous=true"));
    assert!(report.contains("assumption:"));
    assert!(report.contains("warning:"));
}

#[test]
fn scenario_parses_and_planck_constants_are_available() {
    let text = r#"
schema_version = 1
temperature_k = 298.15
pressure_pa = 100000.0
initial_water_mass_kg = 1.0
sample_volume_ml = 1000.0
max_volume_ml = 12.0
step_volume_ml = 1.0

[hidden_true]
analyte_formula = "HCl"
concentration_mol_per_l = 0.001
analyte_mol_per_titrant_mol = 1.0

[titrant]
formula = "NaOH"
concentration_mol_per_l = 0.1
"#;
    let scenario = parse_analytical_scenario_toml(text).unwrap();
    assert_eq!(scenario.titrant.formula, "NaOH");
    assert_eq!(scenario.max_volume_ml, 12.0);
    // Basic physical constant sanity for the Nernst/calibration formulas.
    assert!((GAS_CONSTANT_J_PER_MOL_K - 8.314_462_618).abs() < 1.0e-12);
}
