//! Real-data tests for the curated M4 Ag/AgCl precipitation pack.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::{
    AccuracyLabel, DataPack, Log10KModelRecord, Origin, TemperatureRange, curate_m4_agcl_pack,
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
fn curated_m4_pack_is_valid_and_has_expected_provenance() {
    let pack = load("data/generated/damalab-m4-agcl-davies-25c/pack.json");
    assert_eq!(pack.schema_version, 13);
    assert_eq!(pack.pack.origin, Origin::Generated);
    assert!(validate_pack(&pack).is_ok());
    let equilibrium = pack.equilibrium.as_ref().unwrap();
    assert_eq!(equilibrium.solvent_species, "H2O");
    assert_eq!(
        equilibrium.basis_species,
        vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "Ag+".to_owned(),
            "Na+".to_owned(),
            "Cl-".to_owned(),
            "NO3-".to_owned()
        ]
    );
    assert_eq!(pack.species.len(), 14);
    assert_eq!(pack.reactions.len(), 8);
    assert_eq!(equilibrium.phases.len(), 1);
    assert_eq!(
        equilibrium
            .log_k_models
            .iter()
            .map(|record| record.source_line)
            .collect::<Vec<_>>(),
        vec![
            Some(676),
            Some(1205),
            Some(1210),
            Some(1215),
            Some(1219),
            Some(1257),
            Some(1244),
            Some(1248)
        ]
    );

    let phase = &equilibrium.phases[0];
    assert_eq!(phase.id, "cerargyrite");
    assert_eq!(phase.name, "Cerargyrite (AgCl)");
    assert_eq!(phase.formula, "AgCl");
    assert!(phase.lhs.is_empty());
    assert_eq!(phase.rhs.len(), 2);
    assert_eq!(phase.rhs[0].species, "Ag+");
    assert_eq!(phase.rhs[1].species, "Cl-");
    assert_eq!(phase.source_line, Some(3046));
    assert_eq!(phase.source, "usgs-phreeqc-3.8.6-17100");
    assert_eq!(phase.accuracy, AccuracyLabel::Unknown);
    assert_eq!(
        phase.temperature_range,
        TemperatureRange::Valid {
            min_k: 298.15,
            max_k: 298.15
        }
    );
    assert!(matches!(
        phase.model,
        Log10KModelRecord::Constant { log10_k } if (log10_k - (-9.75)).abs() < 1.0e-12
    ));
    assert!(phase.note.as_deref().unwrap_or("").contains("delta_h"));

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
    assert_eq!(pack.transformations[0].input_file, "wateq4f.dat");
    assert_eq!(
        pack.transformations[0].input_sha256,
        "7816c92eadd28f7e4703efa467a038a197748cd38f410d81aa7909fde1c8912f"
    );
    assert!(
        equilibrium
            .activity_model_note()
            .contains("upstream wateq4f -gamma parameters are retained in raw data but not used")
    );
    assert!(
        equilibrium
            .note
            .as_deref()
            .unwrap_or("")
            .contains("Gases, redox and heat are not in this precipitation stage")
    );
}

#[test]
fn m4_pack_matches_reproducible_curation_from_wateq4f_pack() {
    let source = load("data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json");
    let regenerated = curate_m4_agcl_pack(&source).unwrap();
    let committed = load("data/generated/damalab-m4-agcl-davies-25c/pack.json");
    assert_eq!(regenerated, committed);
}

#[test]
fn prepared_m4_pack_builds_model_with_one_solid_phase() {
    let pack = load("data/generated/damalab-m4-agcl-davies-25c/pack.json");
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    assert_eq!(prepared.model.species.len(), 14);
    assert_eq!(prepared.model.reactions.len(), 8);
    assert_eq!(prepared.model.phases.len(), 1);
    assert_eq!(prepared.model.phases[0].id, "cerargyrite");
    assert_eq!(prepared.activity.name(), "Davies");
    assert_eq!(prepared.model.accuracy, sim_core::AccuracyLabel::Unknown);
}

#[test]
fn validation_rejects_unbalanced_phase_reaction() {
    let mut pack = load("data/generated/damalab-m4-agcl-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().phases[0].formula = "AgCl2".to_owned();
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.path.contains("phases[0].balance") && issue.message.contains("Cl"))
    );
}

trait ActivityNote {
    fn activity_model_note(&self) -> &str;
}

impl ActivityNote for sim_data::EquilibriumModel {
    fn activity_model_note(&self) -> &str {
        match &self.activity_model {
            sim_data::ActivityModelRecord::Davies { note, .. } => note.as_deref().unwrap_or(""),
            sim_data::ActivityModelRecord::Pitzer { model } => model.note.as_deref().unwrap_or(""),
        }
    }
}
