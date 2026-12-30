//! End-to-end schema/loading tests using synthetic, non-scientific fixtures.

#![allow(clippy::unwrap_used)]

use sim_data::{load_toml, validate_pack};

const VALID_TOML: &str = r#"
schema_version = 13

[pack]
id = "synthetic-fixture"
name = "Synthetic test fixture (not scientific data)"
version = "0"
licence = "CC0-1.0"
description = "Test-only placeholder values; not scientific data."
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

[[elements]]
atomic_number = 1
symbol = "H"
name = "Hydrogen"

[[species]]
id = "h_plus"
name = "synthetic H+"
formula = "H"
charge = 1
phase = "aqueous"

[species.properties.standard_molar_gibbs_energy]
value = 0.0
unit = "kJ/mol"
uncertainty = { kind = "standard", value = 0.0 }
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "fixture"
accuracy = "unknown"

[[species]]
id = "oh_minus"
name = "synthetic OH-"
formula = "OH"
charge = -1
phase = "aqueous"

[species.properties.standard_molar_gibbs_energy]
value = -1.0
unit = "kJ/mol"
uncertainty = { kind = "not_stated" }
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "fixture"
accuracy = "unknown"

[[species]]
id = "water"
name = "synthetic water"
formula = "H2O"
charge = 0
phase = "liquid"

[[reactions]]
id = "fixture-reaction"
lhs = [
    { species = "h_plus", coefficient = 1.0 },
    { species = "oh_minus", coefficient = 1.0 },
]
rhs = [{ species = "water", coefficient = 1.0 }]
source = "fixture"

[reactions.properties.log10_equilibrium_constant]
value = 0.0
unit = "1"
uncertainty = { kind = "not_stated" }
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "fixture"
accuracy = "unknown"
"#;

#[test]
fn valid_toml_loads_and_validates() {
    let pack = load_toml(VALID_TOML).unwrap();
    assert_eq!(pack.schema_version, 13);
    assert_eq!(pack.species.len(), 3);
    assert_eq!(pack.reactions.len(), 1);
    assert!(validate_pack(&pack).is_ok());
}

#[test]
fn serialized_json_round_trips_and_validates() {
    let pack = load_toml(VALID_TOML).unwrap();
    let json = serde_json::to_string_pretty(&pack).unwrap();
    let from_json = sim_data::load_json(&json).unwrap();
    assert_eq!(pack, from_json);
}

#[test]
fn validation_failure_is_reported_by_loader() {
    let broken = VALID_TOML.replace("source = \"fixture\"", "source = \"not-declared\"");
    let error = load_toml(&broken).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("missing provenance"), "{text}");
}

#[test]
fn schema_v1_is_rejected_with_migration_message() {
    let legacy = VALID_TOML.replace("schema_version = 13", "schema_version = 1");
    let error = load_toml(&legacy).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("expected 13"), "{text}");
    assert!(
        text.contains("schema v1-v10 packs are not accepted"),
        "{text}"
    );
}

#[test]
fn schema_v11_and_v12_are_accepted_as_legacy() {
    for version in [11, 12] {
        let legacy = VALID_TOML.replace(
            "schema_version = 13",
            &format!("schema_version = {version}"),
        );
        let pack = load_toml(&legacy).unwrap();
        assert_eq!(pack.schema_version, version);
        assert!(validate_pack(&pack).is_ok());
    }
}

#[test]
fn generated_json_schema_has_defs() {
    let schema = sim_data::json_schema().unwrap();
    assert_eq!(schema["title"], "DataPack");
    assert!(schema["$defs"]["Quantity"].is_object());
    assert!(schema["$defs"]["Unit"].is_object());
    assert!(schema["$defs"]["Origin"].is_object());
    assert!(schema["$defs"]["AccuracyLabel"].is_object());
    assert!(schema["$defs"]["EquilibriumGasRecord"].is_object());
    assert!(schema["$defs"]["KineticsModel"].is_object());
    assert!(schema["$defs"]["KineticRateLawRecord"].is_object());
    assert_eq!(schema["$defs"]["Unit"]["oneOf"][0]["const"], "1");
}
