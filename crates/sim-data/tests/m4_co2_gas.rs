//! Real-data tests for the curated M4 CO2 fixed-volume gas-equilibrium pack.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_data::{
    AccuracyLabel, DataPack, Log10KModelRecord, Origin, TemperatureRange, curate_m4_co2_gas_pack,
    load_json, prepare_equilibrium_pack, validate_pack,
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
fn curated_m4_co2_gas_pack_is_valid_and_has_expected_provenance() {
    let pack = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    assert_eq!(pack.schema_version, 6);
    assert_eq!(pack.pack.origin, Origin::Generated);
    assert!(validate_pack(&pack).is_ok());
    let equilibrium = pack.equilibrium.as_ref().unwrap();
    assert_eq!(equilibrium.solvent_species, "H2O");
    assert_eq!(
        equilibrium.basis_species,
        vec!["H2O".to_owned(), "H+".to_owned(), "CO3-2".to_owned()]
    );
    let species: Vec<&str> = pack
        .species
        .iter()
        .map(|record| record.id.as_str())
        .collect();
    assert_eq!(
        species,
        vec!["H2O", "H+", "OH-", "CO2(aq)", "HCO3-", "CO3-2"]
    );
    let reactions: Vec<&str> = pack
        .reactions
        .iter()
        .map(|record| record.id.as_str())
        .collect();
    assert_eq!(
        reactions,
        vec![
            "water_autoprotolysis",
            "bicarbonate_formation",
            "co2_formation"
        ]
    );
    assert_eq!(
        equilibrium
            .log_k_models
            .iter()
            .map(|record| record.source_line)
            .collect::<Vec<_>>(),
        vec![Some(212), Some(233), Some(240)]
    );

    assert!(equilibrium.phases.is_empty());
    assert_eq!(equilibrium.gases.len(), 1);
    let gas = &equilibrium.gases[0];
    assert_eq!(gas.id, "co2_gas");
    assert_eq!(gas.name, "Carbon dioxide (g)");
    assert_eq!(gas.formula, "CO2");
    assert!(gas.lhs.is_empty());
    assert_eq!(gas.rhs.len(), 1);
    assert_eq!(gas.rhs[0].species, "CO2(aq)");
    assert!((gas.rhs[0].coefficient - 1.0).abs() < 1.0e-12);
    assert_eq!(gas.source, "usgs-phreeqc-3.8.6-17100");
    assert_eq!(gas.source_line, Some(1204));
    assert_eq!(gas.accuracy, AccuracyLabel::Unknown);
    assert_eq!(
        gas.temperature_range,
        TemperatureRange::Valid {
            min_k: 298.15,
            max_k: 298.15
        }
    );
    assert!(matches!(gas.model, Log10KModelRecord::Analytical { .. }));
    let log10_k = gas.model.log10_k(298.15).unwrap();
    assert!(
        (log10_k - (-1.468_166_248_870_655_5)).abs() < 1.0e-12,
        "CO2(g) log10 K = {log10_k}"
    );
    let note = gas.note.as_deref().unwrap_or("");
    assert!(note.contains("Peng-Robinson"), "{note}");
    assert!(note.contains("not used"), "{note}");

    let source_ids: Vec<&str> = pack
        .sources
        .iter()
        .map(|source| source.id.as_str())
        .collect();
    assert_eq!(
        source_ids,
        vec!["usgs-phreeqc-3.8.6-17100", "damalab-m4-model-assumptions"]
    );
    assert_eq!(pack.transformations.len(), 1);
    assert_eq!(pack.transformations[0].input_file, "phreeqc.dat");
    assert_eq!(
        pack.transformations[0].input_sha256,
        "59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10"
    );
    assert!(
        equilibrium
            .note
            .as_deref()
            .unwrap_or("")
            .contains("no Peng-Robinson, no water vapour")
    );
}

#[test]
fn m4_co2_gas_pack_matches_reproducible_curation_from_phreeqc_pack() {
    let source = load("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let regenerated = curate_m4_co2_gas_pack(&source).unwrap();
    let committed = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    assert_eq!(regenerated, committed);
}

#[test]
fn prepared_m4_co2_gas_pack_builds_model_with_one_ideal_gas() {
    let pack = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    assert_eq!(prepared.model.species.len(), 6);
    assert_eq!(prepared.model.reactions.len(), 3);
    assert!(prepared.model.phases.is_empty());
    assert_eq!(prepared.model.gases.len(), 1);
    let gas = &prepared.model.gases[0];
    assert_eq!(gas.id, "co2_gas");
    assert_eq!(gas.formula, "CO2");
    let mut expected_composition = BTreeMap::new();
    expected_composition.insert("C".to_owned(), 1);
    expected_composition.insert("O".to_owned(), 2);
    assert_eq!(gas.composition, expected_composition);
    assert_eq!(gas.terms.len(), 1);
    assert_eq!(
        prepared.model.species[gas.terms[0].0].id,
        "CO2(aq)".to_owned()
    );
    assert!((gas.terms[0].1 - 1.0).abs() < 1.0e-12);
    assert_eq!(prepared.activity.name(), "Davies");
    assert_eq!(prepared.model.accuracy, sim_core::AccuracyLabel::Unknown);
}

#[test]
fn validation_rejects_unbalanced_or_non_aqueous_gas_reaction() {
    let mut pack = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().gases[0].formula = "CO".to_owned();
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.path.contains("gases[0].balance") && issue.message.contains("O")),
        "{report}"
    );

    let mut pack = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().gases[0]
        .lhs
        .push(sim_data::StoichiometricTerm {
            species: "CO2(s)".to_owned(),
            coefficient: 1.0,
        });
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("unknown species `CO2(s)`")),
        "{report}"
    );

    let mut pack = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().gases[0].rhs.clear();
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.path.contains("gases[0].rhs")
                && issue.message.contains("at least one aqueous product")),
        "{report}"
    );
}
