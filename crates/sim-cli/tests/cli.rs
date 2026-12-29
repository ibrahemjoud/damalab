//! CLI integration tests using temporary synthetic fixtures only.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

mod support;

use sim_cli::pack_to_json;
use sim_data::sha256_hex;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "damalab-cli-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
}

fn record_toml(data_path: &str, data_hash: &str, include_licence: bool) -> String {
    let licence_file = if include_licence {
        format!(
            "\n[[files]]\npath = \"LICENSE.txt\"\nsha256 = \"{}\"\nrole = \"licence\"\n",
            sha256_hex(b"synthetic licence text")
        )
    } else {
        String::new()
    };
    format!(
        r#"
schema_version = 1
dataset_id = "synthetic-cli-record"
maintainer = "Synthetic test fixture (not a real dataset)"
upstream_location = "https://example.invalid/synthetic"
upstream_version = "test-snapshot-0"
accessed = "2026-12-28"
licence = "CC0-1.0"
origin = "imported"
attribution = "None required (synthetic test fixture)"
modifications = {{ kind = "none" }}

[[references]]
citation = "Synthetic test fixture (not scientific data)"

[[files]]
path = "{data_path}"
sha256 = "{data_hash}"
role = "data"
{licence_file}
[check]
completed_by = "Synthetic reviewer"
completed_date = "2026-12-28"
owner_approved = false
"#
    )
}

fn write_record_and_files(dir: &Path, data_path: &str) -> PathBuf {
    fs::write(dir.join("synthetic.dat"), b"synthetic fixture bytes").unwrap();
    fs::write(dir.join("LICENSE.txt"), b"synthetic licence text").unwrap();
    let record_path = dir.join("import-record.toml");
    let text = record_toml(data_path, &sha256_hex(b"synthetic fixture bytes"), true);
    fs::write(&record_path, text).unwrap();
    record_path
}

#[test]
fn verify_import_succeeds_for_matching_synthetic_files() {
    let dir = TempDir::new("verify-ok");
    let record_path = write_record_and_files(dir.path(), "synthetic.dat");
    let output = cli()
        .arg("verify-import")
        .arg(&record_path)
        .arg("--root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("verified:"), "{stdout}");
    assert!(stdout.contains("(2 files)"), "{stdout}");
}

#[test]
fn verify_import_detects_tampered_file() {
    let dir = TempDir::new("verify-tamper");
    let record_path = write_record_and_files(dir.path(), "synthetic.dat");
    fs::write(dir.path().join("synthetic.dat"), b"tampered").unwrap();
    let output = cli()
        .arg("verify-import")
        .arg(&record_path)
        .arg("--root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("SHA-256 mismatch"), "{stderr}");
}

#[test]
fn verify_import_detects_missing_file() {
    let dir = TempDir::new("verify-missing");
    let record_path = write_record_and_files(dir.path(), "synthetic.dat");
    fs::remove_file(dir.path().join("synthetic.dat")).unwrap();
    let output = cli()
        .arg("verify-import")
        .arg(&record_path)
        .arg("--root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cannot read file"), "{stderr}");
}

#[test]
fn verify_import_rejects_unsafe_paths_and_missing_licence_role() {
    let dir = TempDir::new("verify-invalid");
    fs::write(dir.path().join("LICENSE.txt"), b"synthetic licence text").unwrap();
    let traversal_record = dir.path().join("traversal.toml");
    fs::write(
        &traversal_record,
        record_toml(
            "../outside.dat",
            &sha256_hex(b"synthetic fixture bytes"),
            true,
        ),
    )
    .unwrap();
    let output = cli()
        .arg("verify-import")
        .arg(&traversal_record)
        .arg("--root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("relative forward-slash"), "{stderr}");

    let no_licence_record = dir.path().join("no-licence.toml");
    fs::write(
        &no_licence_record,
        record_toml(
            "synthetic.dat",
            &sha256_hex(b"synthetic fixture bytes"),
            false,
        ),
    )
    .unwrap();
    let output = cli()
        .arg("verify-import")
        .arg(&no_licence_record)
        .arg("--root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("licence"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn verify_import_rejects_symlink_escape() {
    use std::os::unix::fs::symlink;

    let root = TempDir::new("verify-symlink-root");
    let outside = TempDir::new("verify-symlink-outside");
    fs::write(
        outside.path().join("outside.dat"),
        b"synthetic fixture bytes",
    )
    .unwrap();
    fs::write(root.path().join("LICENSE.txt"), b"synthetic licence text").unwrap();
    symlink(
        outside.path().join("outside.dat"),
        root.path().join("synthetic.dat"),
    )
    .unwrap();
    let record_path = root.path().join("import-record.toml");
    fs::write(
        &record_path,
        record_toml(
            "synthetic.dat",
            &sha256_hex(b"synthetic fixture bytes"),
            true,
        ),
    )
    .unwrap();
    let output = cli()
        .arg("verify-import")
        .arg(&record_path)
        .arg("--root")
        .arg(root.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("escapes verification root"), "{stderr}");
}

#[test]
fn schema_commands_print_expected_schemas() {
    for (args, expected) in [
        (vec!["schema"], "\"title\": \"DataPack\""),
        (
            vec!["schema", "import-record"],
            "\"title\": \"ImportRecord\"",
        ),
    ] {
        let output = cli().args(&args).output().unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains(expected), "{stdout}");
    }
}

#[test]
fn validate_accepts_v7_pack_and_rejects_v1() {
    let dir = TempDir::new("validate-pack");
    let pack_path = dir.path().join("pack.toml");
    let pack = r#"
schema_version = 11

[pack]
id = "synthetic-cli-pack"
name = "Synthetic CLI pack (not scientific data)"
version = "0"
licence = "CC0-1.0"
origin = "synthetic_fixture"

[pack.reference_state]
temperature_k = 298.15
pressure_pa = 100000.0

[[sources]]
id = "fixture"
title = "Synthetic test fixture (not scientific data)"
version = "0"
licence = "CC0-1.0"
accessed = "2026-12-28"
origin = "synthetic_fixture"
reference = "Synthetic test fixture (not scientific data)"
attribution = "None required (synthetic test fixture)"
"#;
    fs::write(&pack_path, pack).unwrap();
    let output = cli().arg("validate").arg(&pack_path).output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("valid:"));

    fs::write(
        &pack_path,
        pack.replace("schema_version = 11", "schema_version = 1"),
    )
    .unwrap();
    let output = cli().arg("validate").arg(&pack_path).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("schema_version"), "{stderr}");
}

#[test]
fn convert_command_builds_valid_pack_from_imported_phreeqc() {
    let dir = TempDir::new("convert-phreeqc");
    let output_path = dir.path().join("phreeqc-pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let record = "data/imported/usgs-phreeqc-3.8.6-17100/import-record.toml";
    let root = "data/imported/usgs-phreeqc-3.8.6-17100";
    let output = cli()
        .current_dir(&repo_root)
        .arg("convert")
        .arg("phreeqc")
        .arg(record)
        .arg(root)
        .arg("phreeqc.dat")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output_path.is_file());
    let validation = cli().arg("validate").arg(&output_path).output().unwrap();
    assert!(
        validation.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&validation.stderr)
    );
}

#[test]
fn decay_command_runs_real_iaea_co60_scenario() {
    let dir = TempDir::new("decay-co60");
    let scenario_path = dir.path().join("co60.toml");
    fs::write(
        &scenario_path,
        r#"
schema_version = 1

[[initial]]
nuclide = "Co-60"
atoms = 1.0e6

[[times]]
value = 1925.28
unit = "d"
"#,
    )
    .unwrap();
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("decay")
        .arg(&scenario_path)
        .arg("--database")
        .arg("data/generated/iaea-livechart-ground-states-2023-10-18/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DamaLab decay report"), "{stdout}");
    assert!(stdout.contains("Co-60"), "{stdout}");
    assert!(stdout.contains("Ni-60"), "{stdout}");
    assert!(stdout.contains("Isomer/excited-state"), "{stdout}");
    assert!(stdout.contains("decay_heat_W:"), "{stdout}");
    assert!(stdout.contains("decay_heat_method:"), "{stdout}");
    assert!(stdout.contains("LT/AP/GT/GE"), "{stdout}");
}

fn extract_ph_report(stdout: &str) -> f64 {
    stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("pH = "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("pH line missing or malformed in report:\n{stdout}"))
}

fn write_equilibrium_scenario(path: &Path, additions: &str) {
    let text = format!(
        r#"
schema_version = 1
temperature_k = 298.15
pressure_pa = 100000.0
water_mass_kg = 1.0
{additions}
"#
    );
    fs::write(path, text).unwrap();
}

#[test]
fn equilibrium_command_matches_pure_water_acceptance_check() {
    let dir = TempDir::new("eq-pure");
    let scenario = dir.path().join("pure.toml");
    write_equilibrium_scenario(&scenario, "");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let ph = extract_ph_report(&stdout);
    assert!((ph - 7.00).abs() <= 0.02, "pure water pH = {ph}\n{stdout}");
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("accuracy label: calculated"), "{stdout}");
    assert!(stdout.contains("USGS User Rights Notice"), "{stdout}");
    assert!(stdout.contains("excluded species"), "{stdout}");
}

#[test]
fn equilibrium_command_matches_hcl_acceptance_check() {
    let dir = TempDir::new("eq-hcl");
    let scenario = dir.path().join("hcl.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "HCl"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let ph = extract_ph_report(&stdout);
    assert!((ph - 3.02).abs() <= 0.05, "0.001 m HCl pH = {ph}\n{stdout}");
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("Cl-"), "{stdout}");
}

#[test]
fn equilibrium_command_rejects_unsupported_temperature_clearly() {
    let dir = TempDir::new("eq-hot");
    let scenario = dir.path().join("hot.toml");
    fs::write(
        &scenario,
        r#"
schema_version = 1
temperature_k = 310.0
pressure_pa = 100000.0
water_mass_kg = 1.0
"#,
    )
    .unwrap();
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("declared range is [298.15, 298.15] K"),
        "{stderr}"
    );
}

#[test]
fn curate_command_reproduces_committed_m3_pack() {
    let dir = TempDir::new("curate-m3");
    let output_path = dir.path().join("pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("curate")
        .arg("equilibrium-m3")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json")
        .arg("data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml")
        .arg("data/imported/chnosz-v2.3.0-obigt-organic-aq")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reproduced = fs::read_to_string(&output_path).unwrap();
    let committed = fs::read_to_string(
        repo_root.join("data/generated/damalab-m3-aqueous-davies-25c/pack.json"),
    )
    .unwrap();
    assert_eq!(reproduced, committed);
}

#[test]
fn equilibrium_command_matches_acetic_acid_acceptance_check() {
    let dir = TempDir::new("eq-acetic");
    let scenario = dir.path().join("acetic.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "CH3COOH"
amount_mol = 0.1
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let ph = extract_ph_report(&stdout);
    assert!(
        (ph - 2.88).abs() <= 0.05,
        "0.1 m acetic acid pH = {ph}\n{stdout}"
    );
}

#[test]
fn equilibrium_command_matches_naoh_base_check() {
    let dir = TempDir::new("eq-naoh");
    let scenario = dir.path().join("naoh.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "NaOH"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let ph = extract_ph_report(&stdout);
    assert!(
        (ph - 11.0).abs() <= 0.05,
        "0.001 m NaOH pH = {ph}\n{stdout}"
    );
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("Na+"), "{stdout}");
}

#[test]
fn curate_m4_agcl_command_reproduces_committed_pack() {
    let dir = TempDir::new("curate-m4-agcl");
    let output_path = dir.path().join("pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("curate")
        .arg("m4-agcl")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reproduced = fs::read_to_string(&output_path).unwrap();
    let committed =
        fs::read_to_string(repo_root.join("data/generated/damalab-m4-agcl-davies-25c/pack.json"))
            .unwrap();
    assert_eq!(reproduced, committed);
}

#[test]
fn equilibrium_command_reports_solid_phase_precipitation() {
    let dir = TempDir::new("eq-agcl");
    let scenario = dir.path().join("agcl.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "AgNO3"
amount_mol = 0.001

[[additions]]
formula = "NaCl"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m4-agcl-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("solid phases:"), "{stdout}");
    assert!(stdout.contains("cerargyrite"), "{stdout}");
    assert!(stdout.contains("active-set changes = 1"), "{stdout}");
}

#[test]
fn curate_m4_co2_gas_command_reproduces_committed_pack() {
    let dir = TempDir::new("curate-m4-co2-gas");
    let output_path = dir.path().join("pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("curate")
        .arg("m4-co2-gas")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json")
        .arg("data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reproduced = fs::read_to_string(&output_path).unwrap();
    let committed = fs::read_to_string(
        repo_root.join("data/generated/damalab-m4-co2-gas-davies-25c/pack.json"),
    )
    .unwrap();
    assert_eq!(reproduced, committed);
}

#[test]
fn equilibrium_command_reports_fixed_volume_gas_phase() {
    let dir = TempDir::new("eq-co2-gas");
    let scenario = dir.path().join("co2_gas.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "CO2"
amount_mol = 0.01

[gas_phase]
volume_m3 = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m4-co2-gas-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("gas phase: volume 0.001 m3"), "{stdout}");
    assert!(stdout.contains("co2_gas"), "{stdout}");
    assert!(stdout.contains("max gas residual ="), "{stdout}");
    assert!(
        stdout.contains("ideal gas in a fixed-volume headspace"),
        "{stdout}"
    );
    let ph = extract_ph_report(&stdout);
    assert!((ph - 4.35).abs() <= 0.01, "CO2 gas pH = {ph}\n{stdout}");
}

#[test]
fn curate_m4_fe_o2_redox_command_reproduces_committed_pack() {
    let dir = TempDir::new("curate-m4-fe-o2-redox");
    let output_path = dir.path().join("pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("curate")
        .arg("m4-fe-o2-redox")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reproduced = fs::read_to_string(&output_path).unwrap();
    let committed = fs::read_to_string(
        repo_root.join("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json"),
    )
    .unwrap();
    assert_eq!(reproduced, committed);
}

#[test]
fn equilibrium_command_reports_redox_and_disabled_couples() {
    let dir = TempDir::new("eq-redox");
    let scenario = dir.path().join("fe_o2.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "FeCl2"
amount_mol = 0.001

[gas_phase]
volume_m3 = 0.0001

[[gas_phase.initial]]
gas = "o2_gas"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("redox couples:"), "{stdout}");
    assert!(stdout.contains("fe_oxygen [enabled]"), "{stdout}");
    assert!(stdout.contains("nitrogen [DISABLED]"), "{stdout}");
    assert!(stdout.contains("sulfur [DISABLED]"), "{stdout}");
    assert!(stdout.contains("carbon [DISABLED]"), "{stdout}");
    assert!(
        stdout.contains("DISABLED: no sourced kinetic rate law"),
        "{stdout}"
    );
    assert!(stdout.contains("o2_gas"), "{stdout}");
    let ph = extract_ph_report(&stdout);
    assert!((ph - 3.45).abs() <= 0.01, "Fe/O2 redox pH = {ph}\n{stdout}");
}

#[test]
fn equilibrium_command_reports_adiabatic_heat_estimate() {
    let dir = TempDir::new("eq-heat");
    let scenario = dir.path().join("co2_heat.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[gas_phase]
volume_m3 = 0.001

[[gas_phase.initial]]
gas = "co2_gas"
amount_mol = 0.01

[heat]
mode = "adiabatic"
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m4-co2-gas-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("converged = true"), "{stdout}");
    assert!(stdout.contains("heat:"), "{stdout}");
    assert!(stdout.contains("mode = adiabatic"), "{stdout}");
    assert!(
        stdout.contains("system delta H = -90.862613 J (final - initial) [estimated]"),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "heat released at constant T = 90.862613 J (positive = exothermic) [estimated]"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains("modelled heat capacity = 4182.420964 J/K [estimated]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("estimated final temperature = 298.171725 K [estimated]"),
        "{stdout}"
    );
    assert!(stdout.contains("heat accuracy = estimated"), "{stdout}");
}

#[test]
fn kinetics_command_runs_synthetic_first_order_fixture() {
    let dir = TempDir::new("kinetics-first-order");
    let pack = support::first_order_pack(1.0, 0.0);
    let pack_path = dir.path().join("pack.json");
    fs::write(&pack_path, pack_to_json(&pack).unwrap()).unwrap();
    let scenario_path = dir.path().join("first_order.toml");
    fs::write(
        &scenario_path,
        r#"
schema_version = 1
temperature_k = 298.15
volume_m3 = 0.001

[[initial]]
species = "A"
amount_mol = 1.0

[[times]]
value = 0.0
unit = "s"

[[times]]
value = 1.0
unit = "s"
"#,
    )
    .unwrap();
    let output = cli()
        .arg("kinetics")
        .arg(&scenario_path)
        .arg("--database")
        .arg(&pack_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DamaLab kinetics report"), "{stdout}");
    assert!(stdout.contains("accuracy label: unknown"), "{stdout}");
    assert!(
        stdout.contains("Adaptive step-doubling TR-BDF2"),
        "{stdout}"
    );
    assert!(stdout.contains("accepted steps ="), "{stdout}");
    assert!(
        stdout.contains("max element relative residual ="),
        "{stdout}"
    );
    assert!(stdout.contains("time_s: 0.000000e0"), "{stdout}");
    assert!(stdout.contains("time_s: 1.000000e0"), "{stdout}");
    assert!(stdout.contains("3.678794e-1"), "{stdout}");
    assert!(stdout.contains("6.321206e-1"), "{stdout}");
}

#[test]
fn kinetics_command_rejects_pack_without_kinetics_model() {
    let dir = TempDir::new("kinetics-missing-model");
    let scenario_path = dir.path().join("scenario.toml");
    fs::write(
        &scenario_path,
        r#"
schema_version = 1
temperature_k = 298.15
volume_m3 = 0.001

[[initial]]
species = "H2O"
amount_mol = 1.0

[[times]]
value = 1.0
unit = "s"
"#,
    )
    .unwrap();
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("kinetics")
        .arg(&scenario_path)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("contains no kinetics model"), "{stderr}");
}

#[test]
fn curate_m6_lab_command_reproduces_committed_pack() {
    let dir = TempDir::new("curate-m6-lab");
    let output_path = dir.path().join("pack.json");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("curate")
        .arg("m6-lab")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .arg("data/generated/damalab-m4-agcl-davies-25c/pack.json")
        .arg("data/generated/damalab-m4-co2-gas-davies-25c/pack.json")
        .arg("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reproduced = fs::read_to_string(&output_path).unwrap();
    let committed = fs::read_to_string(
        repo_root.join("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json"),
    )
    .unwrap();
    assert_eq!(reproduced, committed);
}

#[test]
fn catalog_model_coverage_and_molecule_commands_work_offline() {
    let dir = TempDir::new("universal-commands");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog_path = dir.path().join("phreeqc-catalog.json");
    let output = cli()
        .current_dir(&repo_root)
        .arg("catalog")
        .arg("build")
        .arg("phreeqc")
        .arg("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json")
        .arg(&catalog_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let committed =
        fs::read_to_string(repo_root.join("data/generated/catalogs/catalog-phreeqc.json")).unwrap();
    let reproduced = fs::read_to_string(&catalog_path).unwrap();
    assert_eq!(reproduced, committed);

    let pack_path = dir.path().join("auto_model.json");
    let output = cli()
        .current_dir(&repo_root)
        .arg("model")
        .arg("build")
        .arg(&catalog_path)
        .arg("--elements")
        .arg("H,O,Na,Cl")
        .arg("--output")
        .arg(&pack_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let validation = cli()
        .current_dir(&repo_root)
        .arg("validate")
        .arg(&pack_path)
        .output()
        .unwrap();
    assert!(validation.status.success());
    let pack_text = fs::read_to_string(&pack_path).unwrap();
    assert!(pack_text.contains("damalab-auto-"));
    assert!(pack_text.contains("\"model_selection\""));

    let output = cli()
        .current_dir(&repo_root)
        .arg("molecule")
        .arg("CC(=O)C")
        .arg("--catalog")
        .arg(&catalog_path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let analysis: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(analysis["tier"], "estimated");
    assert_eq!(analysis["estimation"]["formula"], "C3H6O");
    assert!(
        (analysis["estimation"]["formation_gibbs_j_per_mol"]
            .as_f64()
            .unwrap()
            - (-154_540.0))
            .abs()
            < 0.5
    );

    let output = cli()
        .current_dir(&repo_root)
        .arg("coverage")
        .arg("--catalog")
        .arg(&catalog_path)
        .arg("--elements")
        .arg("H,O,Na,Cl")
        .arg("--molecule")
        .arg("CC(=O)O")
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["elements"].as_array().unwrap().len(), 118);
    assert!(report["selection_species"].as_u64().unwrap() > 0);
    assert_eq!(report["molecule_query"]["tier"], "estimated");
}

#[test]
fn nasa_catalog_and_gas_equilibrium_commands_work_offline() {
    let dir = TempDir::new("nasa-gas");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog_path = dir.path().join("nasa-catalog.json");
    let output = cli()
        .current_dir(&repo_root)
        .arg("catalog")
        .arg("build")
        .arg("nasa")
        .arg("data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json")
        .arg(&catalog_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let committed =
        fs::read_to_string(repo_root.join("data/generated/catalogs/catalog-nasa-cea.json"))
            .unwrap();
    assert_eq!(fs::read_to_string(&catalog_path).unwrap(), committed);

    let pack_path = dir.path().join("gas_model.json");
    let output = cli()
        .current_dir(&repo_root)
        .arg("model")
        .arg("build")
        .arg(&catalog_path)
        .arg("--elements")
        .arg("C,H,O")
        .arg("--output")
        .arg(&pack_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = cli()
        .current_dir(&repo_root)
        .arg("gas-equilibrium")
        .arg("--database")
        .arg(&pack_path)
        .arg("--temperature")
        .arg("1000")
        .arg("--pressure")
        .arg("100000")
        .arg("--elements")
        .arg("C=0.1,H=0.4,O=0.2")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(report.contains("method: Ideal-gas/pure-condensed Gibbs equilibrium"));
    assert!(report.contains("CO"));
    assert!(report.contains("timing: Unknown"));
}

#[test]
fn equilibrium_command_reports_reagent_formula_neutralization_heat_with_source() {
    let dir = TempDir::new("eq-naoh-hcl-heat");
    let scenario = dir.path().join("neutral.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "NaOH"
amount_mol = 0.001

[[additions]]
formula = "HCl"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m3-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("heat accuracy = estimated"), "{stdout}");
    assert!(stdout.contains("enthalpy sources:"), "{stdout}");
    assert!(stdout.contains("usgs-phreeqc-3.8.6-17100"), "{stdout}");
    let delta_h = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("system delta H = "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("delta H line missing:\n{stdout}"));
    assert!(
        (delta_h - (-56.353_051)).abs() < 0.2,
        "neutralization delta H = {delta_h} J\n{stdout}"
    );
}

#[test]
fn equilibrium_command_prints_human_readable_phase_name_next_to_id() {
    let dir = TempDir::new("eq-phase-name");
    let scenario = dir.path().join("caco3.toml");
    write_equilibrium_scenario(
        &scenario,
        r#"
[[additions]]
formula = "CaCl2"
amount_mol = 0.001

[[additions]]
formula = "Na2CO3"
amount_mol = 0.001
"#,
    );
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = cli()
        .current_dir(&repo_root)
        .arg("equilibrium")
        .arg(&scenario)
        .arg("--database")
        .arg("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| line.contains("calcite") && line.contains("Calcite")),
        "Calcite name missing next to phase id:\n{stdout}"
    );
}
