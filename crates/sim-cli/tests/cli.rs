//! CLI integration tests using temporary synthetic fixtures only.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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
fn validate_accepts_v3_pack_and_rejects_v1() {
    let dir = TempDir::new("validate-pack");
    let pack_path = dir.path().join("pack.toml");
    let pack = r#"
schema_version = 3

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
        pack.replace("schema_version = 3", "schema_version = 1"),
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
}
