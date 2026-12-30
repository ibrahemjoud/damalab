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
        stdout.contains("network: 51 species, 38 reactions"),
        "{stdout}"
    );
    assert!(stdout.contains("stoichiometric matrix 51x38"), "{stdout}");
    assert!(
        stdout.contains("species phases: aqueous=46, gas=2, solid=3"),
        "{stdout}"
    );
    assert!(stdout.contains("phase=solid"), "{stdout}");
    assert!(stdout.contains("phase=gas"), "{stdout}");
    assert!(stdout.contains("phase_dissolution:cerargyrite"), "{stdout}");
    assert!(stdout.contains("gas_dissolution:co2_gas"), "{stdout}");
    assert!(stdout.contains("origin=phase_dissolution"), "{stdout}");
    assert!(stdout.contains("cerargyrite(s)"), "{stdout}");
    assert!(stdout.contains("co2_gas(g)"), "{stdout}");
    assert!(stdout.contains("redox couples:"), "{stdout}");
    assert!(stdout.contains("fe_oxygen"), "{stdout}");
    assert!(stdout.contains("status=disabled"), "{stdout}");
    assert!(
        stdout.contains("solver compatibility: status=success_with_warnings | declared=33 phase_dissolution=3 gas_dissolution=2 | equilibrium_log_k_links=38 kinetic_rate_law_links=0 | redox_couples=4 enabled_redox_couples=1 | reversible_forward_only_rate_laws=0"),
        "{stdout}"
    );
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
    let entries = value["stoichiometric_matrix"]["entries"]
        .as_array()
        .unwrap();
    assert_eq!(entries.len(), 9);
    assert!(entries.iter().any(|entry| {
        entry["species"] == "H2O"
            && entry["reaction"] == "water_autoprotolysis"
            && entry["coefficient"] == -1.0
    }));
    assert!(entries.iter().any(|entry| {
        entry["species"] == "H+"
            && entry["reaction"] == "water_autoprotolysis"
            && entry["coefficient"] == 1.0
    }));
    let first_reaction = value["reactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|reaction| reaction["id"] == "water_autoprotolysis")
        .unwrap();
    assert_eq!(first_reaction["origin"], "declared_reaction");
    assert_eq!(value["redox_couples"], serde_json::json!([]));
    assert_eq!(value["compatibility"]["status"], "success");
    assert_eq!(value["compatibility"]["declared_reactions"], 3);
    assert_eq!(value["compatibility"]["equilibrium_log_k_links"], 3);
    assert_eq!(value["compatibility"]["kinetics_rate_law_links"], 0);
}

#[test]
fn network_command_json_includes_solid_gas_redox_and_matrix_entries() {
    let pack = repo("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    let output = Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
        .arg("network")
        .arg(&pack)
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["stoichiometric_matrix"]["rows_species"], 51);
    assert_eq!(value["stoichiometric_matrix"]["columns_reactions"], 38);
    assert_eq!(
        value["stoichiometric_matrix"]["species_order"]
            .as_array()
            .unwrap()
            .len(),
        51
    );
    let entries = value["stoichiometric_matrix"]["entries"]
        .as_array()
        .unwrap();
    assert!(entries.iter().any(|entry| {
        entry["species"] == "cerargyrite"
            && entry["species_phase"] == "solid"
            && entry["reaction"] == "phase_dissolution:cerargyrite"
            && entry["coefficient"] == -1.0
    }));
    assert!(entries.iter().any(|entry| {
        entry["species"] == "co2_gas"
            && entry["species_phase"] == "gas"
            && entry["reaction"] == "gas_dissolution:co2_gas"
            && entry["coefficient"] == -1.0
    }));
    let reactions = value["reactions"].as_array().unwrap();
    let gas_reaction = reactions
        .iter()
        .find(|reaction| reaction["id"] == "gas_dissolution:co2_gas")
        .unwrap();
    assert_eq!(gas_reaction["origin"], "gas_dissolution");
    let compatibility = &value["compatibility"];
    assert_eq!(compatibility["status"], "success_with_warnings");
    assert_eq!(compatibility["declared_reactions"], 33);
    assert_eq!(compatibility["phase_dissolution_reactions"], 3);
    assert_eq!(compatibility["gas_dissolution_reactions"], 2);
    assert_eq!(compatibility["equilibrium_log_k_links"], 38);
    assert_eq!(compatibility["kinetics_rate_law_links"], 0);
    assert_eq!(compatibility["redox_couples"], 4);
    assert_eq!(compatibility["enabled_redox_couples"], 1);
    assert_eq!(compatibility["reversible_forward_only_rate_laws"], 0);
    let redox = value["redox_couples"].as_array().unwrap();
    assert_eq!(redox.len(), 4);
    assert!(
        redox
            .iter()
            .any(|couple| { couple["id"] == "fe_oxygen" && couple["status"] == "enabled" })
    );
    assert!(redox.iter().any(|couple| {
        couple["id"] == "carbon"
            && couple["status"] == "disabled"
            && couple["reaction_ids"] == serde_json::json!([])
    }));
}
