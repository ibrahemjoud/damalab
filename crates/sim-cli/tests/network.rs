//! CLI tests for the universal reaction network inspection command.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

#[test]
fn network_command_reports_real_curated_pack_conservation() {
    let pack = repo("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    let output = Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
        .arg("network")
        .arg(&pack)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("network: 46 species, 33 reactions"),
        "{stdout}"
    );
    assert!(stdout.contains("stoichiometric matrix 46x33"), "{stdout}");
    assert!(stdout.contains("conserved=true"), "{stdout}");
    assert!(stdout.contains("reversibility=unspecified"), "{stdout}");
}

#[test]
fn network_command_json_is_machine_readable() {
    let pack = repo("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let output = Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
        .arg("network")
        .arg(&pack)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["stoichiometric_matrix"]["rows_species"], 8);
    assert_eq!(value["stoichiometric_matrix"]["columns_reactions"], 3);
    assert_eq!(value["reactions"][0]["conserved"], true);
}
