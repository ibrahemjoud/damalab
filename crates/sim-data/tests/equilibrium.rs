//! Real-data tests for the curated M3 aqueous acid/base equilibrium pack.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::{
    AccuracyLabel, DataPack, Log10KModelRecord, Origin, TemperatureRange,
    curate_m3_equilibrium_pack, load_json, prepare_equilibrium_pack, validate_pack,
};

fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load(relative: &str) -> DataPack {
    let text = fs::read_to_string(repo_path(relative)).unwrap();
    load_json(&text).unwrap()
}

#[test]
fn curated_m3_pack_is_valid_and_has_expected_provenance() {
    let pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    assert_eq!(pack.schema_version, 11);
    assert_eq!(pack.pack.origin, Origin::Generated);
    assert!(validate_pack(&pack).is_ok());
    let equilibrium = pack.equilibrium.as_ref().unwrap();
    assert_eq!(equilibrium.solvent_species, "H2O");
    assert_eq!(
        equilibrium.basis_species,
        vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "Cl-".to_owned(),
            "Na+".to_owned(),
            "CH3COOH".to_owned()
        ]
    );
    let species: Vec<&str> = pack
        .species
        .iter()
        .map(|record| record.id.as_str())
        .collect();
    assert_eq!(
        species,
        vec![
            "H2O", "H+", "OH-", "Cl-", "HCl", "Na+", "CH3COOH", "CH3COO-"
        ]
    );
    let acetic_acid = pack
        .species
        .iter()
        .find(|record| record.id == "CH3COOH")
        .unwrap();
    assert_eq!(acetic_acid.formula, "C2H4O2");
    assert_eq!(acetic_acid.charge, 0);
    let acetate = pack
        .species
        .iter()
        .find(|record| record.id == "CH3COO-")
        .unwrap();
    assert_eq!(acetate.formula, "C2H3O2");
    assert_eq!(acetate.charge, -1);

    let water_log_k = equilibrium
        .log_k_models
        .iter()
        .find(|record| record.reaction == "water_autoprotolysis")
        .unwrap();
    assert_eq!(water_log_k.source_line, Some(212));
    assert_eq!(water_log_k.accuracy, AccuracyLabel::Unknown);
    assert_eq!(
        water_log_k.temperature_range,
        TemperatureRange::Valid {
            min_k: 298.15,
            max_k: 298.15
        }
    );
    let value = water_log_k
        .model
        .log10_k(298.15)
        .expect("water logK model evaluates");
    assert!((value - (-14.0)).abs() < 0.02, "log10 Kw = {value}");

    let hcl_log_k = equilibrium
        .log_k_models
        .iter()
        .find(|record| record.reaction == "hcl_association")
        .unwrap();
    assert_eq!(hcl_log_k.source_line, Some(228));
    assert!(matches!(
        hcl_log_k.model,
        Log10KModelRecord::Analytical { .. }
    ));
    let hcl_value = hcl_log_k
        .model
        .log10_k(298.15)
        .expect("HCl logK model evaluates");
    assert!(
        (-0.6..-0.3).contains(&hcl_value),
        "log10 K HCl = {hcl_value}"
    );

    let acetic_log_k = equilibrium
        .log_k_models
        .iter()
        .find(|record| record.reaction == "acetic_acid_dissociation")
        .unwrap();
    assert_eq!(acetic_log_k.source, "chnosz-v2.3.0-obigt-organic-aq");
    assert_eq!(acetic_log_k.source_line, Some(63));
    assert_eq!(acetic_log_k.accuracy, AccuracyLabel::Unknown);
    let acetic_value = acetic_log_k
        .model
        .log10_k(298.15)
        .expect("acetic acid logK model evaluates");
    assert!(
        (acetic_value - (-4.757_203)).abs() < 1.0e-5,
        "log10 Ka acetic acid = {acetic_value}"
    );

    let source_ids: Vec<&str> = pack
        .sources
        .iter()
        .map(|source| source.id.as_str())
        .collect();
    assert_eq!(
        source_ids,
        vec![
            "usgs-phreeqc-3.8.6-17100",
            "chnosz-v2.3.0-obigt-organic-aq",
            "damalab-m3-model-assumptions"
        ]
    );
    let chnosz_source = pack
        .sources
        .iter()
        .find(|source| source.id == "chnosz-v2.3.0-obigt-organic-aq")
        .unwrap();
    assert!(chnosz_source.licence.contains("GPL-3.0-only"));
    assert!(chnosz_source.reference.contains("Shock, E.L., 1995"));
    assert_eq!(pack.transformations.len(), 2);
    assert_eq!(pack.transformations[0].input_file, "phreeqc.dat");
    assert_eq!(
        pack.transformations[0].input_sha256,
        "59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10"
    );
    assert_eq!(pack.transformations[1].input_file, "organic_aq.csv");
    assert_eq!(
        pack.transformations[1].input_sha256,
        "a35443760846d1fdba5c95857467b7fb7dc23c357b9d75ab6dd5a1f70464e8a8"
    );
}

#[test]
fn curated_pack_matches_reproducible_curation_from_approved_sources() {
    let source = load("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let record_text = fs::read_to_string(repo_path(
        "data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml",
    ))
    .unwrap();
    let import_record = sim_data::load_import_record_toml(&record_text).unwrap();
    let csv = fs::read(repo_path(
        "data/imported/chnosz-v2.3.0-obigt-organic-aq/organic_aq.csv",
    ))
    .unwrap();
    let regenerated = curate_m3_equilibrium_pack(&source, &import_record, &csv).unwrap();
    let committed = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    assert_eq!(regenerated, committed);
}

#[test]
fn prepared_m3_pack_builds_core_model_and_activity() {
    let pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    assert_eq!(prepared.model.species.len(), 8);
    assert_eq!(prepared.model.reactions.len(), 3);
    assert_eq!(prepared.model.basis_species.len(), 5);
    assert_eq!(prepared.activity.name(), "Davies");
    assert_eq!(prepared.model.accuracy, sim_core::AccuracyLabel::Unknown);
    assert_eq!(
        prepared.activity.accuracy(),
        sim_core::AccuracyLabel::Calculated
    );
}

#[test]
fn validation_rejects_missing_log_k_model_and_bad_source() {
    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let equilibrium = pack.equilibrium.as_mut().unwrap();
    equilibrium.log_k_models.pop();
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("missing logK model"))
    );

    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let equilibrium = pack.equilibrium.as_mut().unwrap();
    equilibrium.log_k_models[0].source = "not-declared".to_owned();
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("not declared in sources"))
    );
}

#[test]
fn validation_rejects_invalid_equilibrium_variants() {
    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    pack.equilibrium
        .as_mut()
        .unwrap()
        .basis_species
        .retain(|id| id != "H2O");
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("must include the solvent"))
    );

    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    pack.species[0].phase = sim_data::Phase::Solid;
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("must have phase aqueous"))
    );

    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().log_k_models[0].model = Log10KModelRecord::Analytical {
        coefficients: vec![0.0; 7],
    };
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("1 to 6 coefficients"))
    );

    let mut pack = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    pack.pack.origin = Origin::Imported;
    let report = validate_pack(&pack);
    assert!(report.issues().iter().any(|issue| {
        issue
            .message
            .contains("imported packs cannot contain a curated equilibrium model")
    }));
}
