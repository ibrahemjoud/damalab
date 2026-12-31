//! H1 HPLC isocratic scenario/CLI tests. All parameter values are synthetic
//! fixture values, not scientific data.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sim_cli::{
    format_hplc_gradient_json, format_hplc_json, parse_hplc_gradient_scenario_toml,
    parse_hplc_scenario_toml, run_hplc_gradient_scenario, run_hplc_isocratic_scenario,
};
use sim_core::analytical::hplc::{
    IonisableRetention, IonisationType, observed_retention_from_equilibrium,
};

const SYNTHETIC_SCENARIO: &str = r#"
schema_version = 1
description = "Synthetic H1 isocratic two-peak fixture (not scientific data)"
provenance = "synthetic_fixture"

[column]
id = "synthetic-column"
length_mm = 100.0
internal_diameter_mm = 4.6
particle_diameter_um = 5.0
porosity_total = 0.65
external_porosity = 0.40
flow_ml_per_min = 1.0
temperature_k = 298.15
valid_temperature_range_k = [288.15, 308.15]
max_pressure_pa = 40000000.0
efficiency = { kind = "plate_count", n = 8000.0 }

[run]
mobile_phase_organic_fraction = 0.4
duration_s = 500.0
sampling_interval_s = 0.05

[imperfections]
baseline_offset = 0.0
drift_per_s = 0.0
noise_sigma = 0.0
seed = 42

[[analytes]]
id = "synthetic-A"
log10_kw = 1.0
s = 2.0
phi_min = 0.1
phi_max = 0.8
injected_amount_mol = 2.0e-9
response_factor_area_per_mol = 100.0
peak_shape = "gaussian"
extra_column_variance_s2 = 0.0

[[analytes]]
id = "synthetic-B"
log10_kw = 1.0
s = 1.0
phi_min = 0.1
phi_max = 0.8
injected_amount_mol = 2.0e-9
response_factor_area_per_mol = 100.0
peak_shape = "gaussian"
extra_column_variance_s2 = 0.0
"#;

#[test]
fn isocratic_scenario_emits_json_with_peaks_figures_and_labels() {
    let scenario = parse_hplc_scenario_toml(SYNTHETIC_SCENARIO).unwrap();
    let report = run_hplc_isocratic_scenario(&scenario).unwrap();
    assert_eq!(
        report.disclaimer,
        sim_core::analytical::hplc::simulation_disclaimer()
    );
    assert_eq!(report.accuracy, "estimated");
    assert!(report.accuracy != "measured");
    assert!(report.warnings.iter().any(|w| w.contains("synthetic")));
    assert!(report.time_series.len() > 1000);
    assert_eq!(report.peaks.len(), 2);
    for peak in &report.peaks {
        assert!(peak.retention_time_s > 0.0);
        let measured = peak.measured.as_ref().unwrap();
        assert!(
            ((measured.plate_number - 8000.0) / 8000.0).abs() < 0.03,
            "{} measured N {}",
            peak.id,
            measured.plate_number
        );
        assert!(
            (measured.tailing_factor - 1.0).abs() < 0.05,
            "{} tailing {}",
            peak.id,
            measured.tailing_factor
        );
        assert!(measured.integrated_area > 0.0);
        assert!(peak.warnings.is_empty());
    }
    let second = &report.peaks[1];
    let measured = second.measured.as_ref().unwrap();
    assert!(second.retention_time_s > report.peaks[0].retention_time_s);
    assert!(measured.resolution_to_previous.unwrap() > 1.5);
    let json = format_hplc_json(&report).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(parsed["time_series"].as_array().unwrap().len() > 1000);
    assert_eq!(parsed["peaks"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["accuracy"], "estimated");
    assert!(
        parsed["disclaimer"]
            .as_str()
            .unwrap()
            .contains("not a prediction")
    );
}

#[test]
fn out_of_range_scenario_fails_explicitly() {
    let text = SYNTHETIC_SCENARIO.replace(
        "mobile_phase_organic_fraction = 0.4",
        "mobile_phase_organic_fraction = 0.9",
    );
    let scenario = parse_hplc_scenario_toml(&text).unwrap();
    let error = run_hplc_isocratic_scenario(&scenario).unwrap_err();
    assert!(error.contains("outside declared validity"), "{error}");
}

#[test]
fn overload_scenario_warns_and_is_estimated() {
    let text = SYNTHETIC_SCENARIO.replace(
        "injected_amount_mol = 2.0e-9",
        "injected_amount_mol = 2.0e-9\noverload_limit_mol = 1.0e-9",
    );
    let scenario = parse_hplc_scenario_toml(&text).unwrap();
    let report = run_hplc_isocratic_scenario(&scenario).unwrap();
    assert!(report.peaks.iter().any(|peak| peak.overloaded));
    assert!(report.warnings.iter().any(|w| w.contains("linear range")));
    assert_eq!(report.accuracy, "estimated");
}

const SYNTHETIC_GRADIENT_SCENARIO: &str = r#"
schema_version = 1
description = "Synthetic H2 gradient fixture (not scientific data)"
provenance = "synthetic_fixture"

[column]
id = "synthetic-gradient-column"
length_mm = 100.0
internal_diameter_mm = 4.6
particle_diameter_um = 5.0
porosity_total = 0.65
external_porosity = 0.40
flow_ml_per_min = 1.0
temperature_k = 298.15
efficiency = { kind = "plate_count", n = 8000.0 }

[run]
dwell_volume_ml = 0.25

[[gradient_segments]]
duration_s = 1000.0
start_phi = 0.10
end_phi = 0.90

[[analytes]]
id = "synthetic-gradient-analyte"
log10_kw = 3.0
s = 15.0
phi_min = 0.05
phi_max = 0.95
"#;

#[test]
fn gradient_scenario_reports_numeric_and_closed_form_match() {
    let scenario = parse_hplc_gradient_scenario_toml(SYNTHETIC_GRADIENT_SCENARIO).unwrap();
    let report = run_hplc_gradient_scenario(&scenario).unwrap();
    assert_eq!(report.report, "DamaLab HPLC gradient simulation");
    assert_eq!(report.accuracy, "estimated");
    assert!(report.dwell_time_s > 0.0);
    assert_eq!(report.analytes.len(), 1);
    let analyte = &report.analytes[0];
    let closed = analyte.closed_form_retention_time_s.unwrap();
    assert!(
        (analyte.retention_time_s - closed).abs() < 1.0e-5,
        "numeric {} vs closed {closed}",
        analyte.retention_time_s
    );
    assert!(analyte.integral_residual < 1.0e-8);
    assert!(report.warnings.iter().any(|w| w.contains("synthetic")));
    let json = format_hplc_gradient_json(&report).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["accuracy"], "estimated");
    assert!(parsed["analytes"][0]["retention_time_s"].as_f64().unwrap() > 0.0);
}

#[test]
fn ph_dependent_retention_uses_equilibrium_solution_ph_and_activity() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let pack = sim_data::load_json(&fs::read_to_string(path).unwrap()).unwrap();
    let prepared = sim_data::prepare_equilibrium_pack(&pack).unwrap();
    let model = IonisableRetention {
        ionisation_type: IonisationType::Acid,
        pka: 4.76,
        k_neutral: 10.0,
        k_ion: 0.5,
        gamma_ion: 1.0,
    };
    let run_for = |naoh_mol: f64| {
        let input = sim_data::build_aqueous_input_for_pack(
            &pack,
            298.15,
            100_000.0,
            1.0,
            &[("CH3COOH".to_owned(), 0.1), ("NaOH".to_owned(), naoh_mol)],
            &[],
            0.0,
            &[],
        )
        .unwrap();
        let solution = sim_core::equilibrium::solve_equilibrium(
            &prepared.model,
            prepared.activity.as_ref(),
            &input,
        )
        .unwrap();
        let k = observed_retention_from_equilibrium(&model, &solution, "CH3COO-").unwrap();
        (solution.ph.unwrap(), k)
    };
    let (ph_low, k_low) = run_for(0.05);
    let (ph_high, k_high) = run_for(0.09);
    assert!(ph_high > ph_low);
    assert!(
        k_low > k_high,
        "acid retention should fall as pH rises: {k_low} -> {k_high}"
    );
    assert!(k_low <= model.k_neutral && k_high >= model.k_ion);
    assert!(ph_low > 3.0 && ph_high < 10.0);
}

#[test]
fn cli_hplc_gradient_prints_valid_json() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path: PathBuf = std::env::temp_dir().join(format!(
        "damalab-hplc-gradient-synthetic-{}-{nanos}.toml",
        std::process::id()
    ));
    fs::write(&path, SYNTHETIC_GRADIENT_SCENARIO).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
        .args(["hplc", "gradient"])
        .arg(&path)
        .output()
        .unwrap();
    let _ = fs::remove_file(&path);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(parsed["report"], "DamaLab HPLC gradient simulation");
    assert_eq!(parsed["analytes"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["accuracy"], "estimated");
}

#[test]
fn cli_hplc_isocratic_prints_valid_json() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path: PathBuf = std::env::temp_dir().join(format!(
        "damalab-hplc-synthetic-{}-{nanos}.toml",
        std::process::id()
    ));
    fs::write(&path, SYNTHETIC_SCENARIO).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
        .args(["hplc", "isocratic"])
        .arg(&path)
        .output()
        .unwrap();
    let _ = fs::remove_file(&path);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(parsed["report"], "DamaLab HPLC isocratic simulation");
    assert_eq!(parsed["peaks"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["accuracy"], "estimated");
    assert!(parsed["time_series"].as_array().unwrap().len() > 1000);
}
