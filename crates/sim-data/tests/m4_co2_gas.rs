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
    assert_eq!(pack.schema_version, 13);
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
    // Source PHREEQC log10 K is defined for the 1 atm gas standard state;
    // the curated pack converts it to DamaLab's 1 bar standard state.
    let bar_log10_k = -1.468_166_248_870_655_5 - 1.01325_f64.log10();
    assert!(
        (log10_k - bar_log10_k).abs() < 1.0e-12,
        "CO2(g) log10 K = {log10_k}"
    );
    let note = gas.note.as_deref().unwrap_or("");
    assert!(note.contains("Peng-Robinson"), "{note}");
    assert!(note.contains("not used"), "{note}");
    assert!(note.contains("1 atm gas standard state"), "{note}");
    assert!(note.contains("log10 K_bar"), "{note}");

    let source_ids: Vec<&str> = pack
        .sources
        .iter()
        .map(|source| source.id.as_str())
        .collect();
    assert_eq!(
        source_ids,
        vec![
            "usgs-phreeqc-3.8.6-17100",
            "nasa-cea-v3.3.4",
            "damalab-m4-model-assumptions"
        ]
    );
    assert_eq!(pack.transformations.len(), 2);
    assert_eq!(pack.transformations[0].input_file, "phreeqc.dat");
    assert_eq!(
        pack.transformations[0].input_sha256,
        "59373961d648dfbf68a40744060c1d64f57ecbec98f4f5fb89f3a1b4213ccd10"
    );
    assert_eq!(pack.transformations[1].source, "nasa-cea-v3.3.4");
    assert_eq!(pack.transformations[1].input_file, "thermo.inp");
    assert_eq!(
        pack.transformations[1].input_sha256,
        "fa7746572952d74e249e818a82a35c113829742fb421a308e167185528884363"
    );
    assert!(
        equilibrium
            .note
            .as_deref()
            .unwrap_or("")
            .contains("no Peng-Robinson, no water vapour")
    );

    // Reaction and gas enthalpies retained for heat calculations.
    let by_reaction: BTreeMap<&str, &sim_data::EquilibriumLogKRecord> = equilibrium
        .log_k_models
        .iter()
        .map(|record| (record.reaction.as_str(), record))
        .collect();
    let water_enthalpy = by_reaction["water_autoprotolysis"]
        .reaction_enthalpy
        .as_ref()
        .unwrap();
    assert_eq!(water_enthalpy.unit, sim_data::Unit::JoulePerMole);
    assert!((water_enthalpy.value - 56_358.927_338_558_02).abs() < 1.0e-6);
    assert!(
        water_enthalpy
            .note
            .as_deref()
            .unwrap_or("")
            .contains("Derived")
    );
    let bicarbonate_enthalpy = by_reaction["bicarbonate_formation"]
        .reaction_enthalpy
        .as_ref()
        .unwrap();
    assert_eq!(
        bicarbonate_enthalpy.unit,
        sim_data::Unit::KilocaloriePerMole
    );
    assert!((bicarbonate_enthalpy.value - (-3.561)).abs() < 1.0e-12);
    let co2_enthalpy = by_reaction["co2_formation"]
        .reaction_enthalpy
        .as_ref()
        .unwrap();
    assert_eq!(co2_enthalpy.unit, sim_data::Unit::KilocaloriePerMole);
    assert!((co2_enthalpy.value - (-5.738)).abs() < 1.0e-12);
    let gas_enthalpy = gas.reaction_enthalpy.as_ref().unwrap();
    assert_eq!(gas_enthalpy.unit, sim_data::Unit::KilocaloriePerMole);
    assert!((gas_enthalpy.value - (-4.776)).abs() < 1.0e-12);
    let heat_capacity = equilibrium.solvent_heat_capacity.as_ref().unwrap();
    assert_eq!(heat_capacity.unit, sim_data::Unit::JoulePerMoleKelvin);
    assert_eq!(heat_capacity.source, "nasa-cea-v3.3.4");
    assert!((heat_capacity.value - 75.350_557_452_930_62).abs() < 1.0e-9);
    assert_eq!(
        heat_capacity.temperature_range,
        TemperatureRange::Valid {
            min_k: 273.15,
            max_k: 373.15
        }
    );
}

#[test]
fn m4_co2_gas_pack_matches_reproducible_curation_from_phreeqc_pack() {
    let source = load("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let nasa = load("data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json");
    let regenerated = curate_m4_co2_gas_pack(&source, &nasa).unwrap();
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
    let enthalpy_of = |id: &str| {
        prepared
            .model
            .species
            .iter()
            .find(|species| species.id == id)
            .unwrap()
            .standard_enthalpy_j_per_mol
            .unwrap()
    };
    assert!((enthalpy_of("H2O") - 0.0).abs() < 1.0e-12);
    assert!((enthalpy_of("H+") - 0.0).abs() < 1.0e-12);
    assert!((enthalpy_of("CO3-2") - 0.0).abs() < 1.0e-12);
    assert!((enthalpy_of("OH-") - 56_358.927_338_558_02).abs() < 1.0e-6);
    assert!((enthalpy_of("HCO3-") - (-3.561 * 4_184.0)).abs() < 1.0e-6);
    assert!((enthalpy_of("CO2(aq)") - (-5.738 * 4_184.0)).abs() < 1.0e-6);
    let gas_enthalpy = prepared.model.gases[0].standard_enthalpy_j_per_mol.unwrap();
    let expected_gas = -5.738 * 4_184.0 - (-4.776 * 4_184.0);
    assert!(
        (gas_enthalpy - expected_gas).abs() < 1.0e-6,
        "gas enthalpy {gas_enthalpy} vs {expected_gas}"
    );
    assert_eq!(
        prepared.model.solvent_molar_heat_capacity_j_per_mol_k,
        Some(75.350_557_452_930_62)
    );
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
