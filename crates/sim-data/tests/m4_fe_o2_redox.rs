//! Real-data tests for the curated M4 Fe/O2 redox pack and its disabled
//! slow-couple metadata.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::{
    AccuracyLabel, DataPack, EquilibriumRedoxCoupleRecord, Log10KModelRecord, Origin,
    RedoxCoupleStatus, TemperatureRange, curate_m4_fe_o2_redox_pack, load_json,
    prepare_equilibrium_pack, validate_pack,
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
fn curated_m4_fe_o2_redox_pack_has_expected_provenance_and_metadata() {
    let pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    assert_eq!(pack.schema_version, 10);
    assert_eq!(pack.pack.origin, Origin::Generated);
    assert!(validate_pack(&pack).is_ok());
    assert_eq!(pack.species.len(), 20);
    assert_eq!(pack.reactions.len(), 15);
    let equilibrium = pack.equilibrium.as_ref().unwrap();
    assert_eq!(
        equilibrium.basis_species,
        vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "O2(aq)".to_owned(),
            "Fe+2".to_owned(),
            "Cl-".to_owned()
        ]
    );
    assert!(equilibrium.phases.is_empty());
    assert_eq!(equilibrium.gases.len(), 1);
    let gas = &equilibrium.gases[0];
    assert_eq!(gas.id, "o2_gas");
    assert_eq!(gas.formula, "O2");
    assert_eq!(gas.rhs[0].species, "O2(aq)");
    assert_eq!(gas.source_line, Some(1217));
    assert_eq!(gas.accuracy, AccuracyLabel::Unknown);
    assert!(matches!(gas.model, Log10KModelRecord::Analytical { .. }));
    assert!(gas.note.as_deref().unwrap_or("").contains("not used"));
    assert_eq!(equilibrium.solvent_heat_capacity, None);

    let by_reaction: std::collections::BTreeMap<&str, &sim_data::EquilibriumLogKRecord> =
        equilibrium
            .log_k_models
            .iter()
            .map(|record| (record.reaction.as_str(), record))
            .collect();
    assert_eq!(by_reaction.len(), 15);
    assert_eq!(by_reaction["water_autoprotolysis"].source_line, Some(212));
    let redox = by_reaction["fe_redox_oxygen"];
    assert_eq!(redox.source_line, Some(520));
    assert_eq!(
        redox.temperature_range,
        TemperatureRange::Valid {
            min_k: 298.15,
            max_k: 298.15
        }
    );
    let Log10KModelRecord::Constant { log10_k } = redox.model else {
        panic!("derived redox logK should be constant");
    };
    assert!((log10_k - 34.0).abs() < 1.0e-12, "derived logK = {log10_k}");
    let redox_note = redox.note.as_deref().unwrap_or("");
    assert!(redox_note.contains("line 520"), "{redox_note}");
    assert!(redox_note.contains("line 218"), "{redox_note}");
    assert_eq!(by_reaction["fe3_hydrolysis_1"].source_line, Some(524));
    assert_eq!(by_reaction["fe3_chloride_3"].source_line, Some(555));

    assert_eq!(equilibrium.redox_couples.len(), 4);
    let couples: std::collections::BTreeMap<&str, &EquilibriumRedoxCoupleRecord> = equilibrium
        .redox_couples
        .iter()
        .map(|couple| (couple.id.as_str(), couple))
        .collect();
    let iron = couples["fe_oxygen"];
    assert_eq!(iron.status, RedoxCoupleStatus::Enabled);
    assert_eq!(iron.reaction_ids, vec!["fe_redox_oxygen".to_owned()]);
    assert_eq!(iron.elements, vec!["Fe".to_owned(), "O".to_owned()]);
    assert_eq!(iron.source, "usgs-phreeqc-3.8.6-17100");
    for id in ["nitrogen", "sulfur", "carbon"] {
        let couple = couples[id];
        assert_eq!(couple.status, RedoxCoupleStatus::Disabled);
        assert!(couple.reaction_ids.is_empty());
        assert_eq!(couple.source, "damalab-m4-redox-policy");
        let note = couple.note.as_deref().unwrap_or("");
        assert!(note.contains("DISABLED"), "{id}: {note}");
        assert!(note.contains("no sourced kinetic rate law"), "{id}: {note}");
    }

    let source_ids: Vec<&str> = pack
        .sources
        .iter()
        .map(|source| source.id.as_str())
        .collect();
    assert_eq!(
        source_ids,
        vec![
            "usgs-phreeqc-3.8.6-17100",
            "damalab-m4-model-assumptions",
            "damalab-m4-redox-policy"
        ]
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
            .contains("nitrogen, sulfur and carbon redox couples are explicitly disabled")
    );
}

#[test]
fn m4_fe_o2_redox_pack_matches_reproducible_curation_from_phreeqc_pack() {
    let source = load("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let regenerated = curate_m4_fe_o2_redox_pack(&source).unwrap();
    let committed = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    assert_eq!(regenerated, committed);
}

#[test]
fn prepared_m4_fe_o2_redox_pack_builds_model() {
    let pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    assert_eq!(prepared.model.species.len(), 20);
    assert_eq!(prepared.model.reactions.len(), 15);
    assert_eq!(prepared.model.gases.len(), 1);
    assert_eq!(prepared.model.gases[0].id, "o2_gas");
    assert_eq!(prepared.activity.name(), "Davies");
    assert_eq!(prepared.model.accuracy, sim_core::AccuracyLabel::Unknown);
}

#[test]
fn validation_enforces_visible_disabled_couple_notes_and_reaction_links() {
    let mut pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().redox_couples[1].note = None;
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("disabled redox couple requires a visible explanatory note")),
        "{report}"
    );

    let mut pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().redox_couples[0]
        .reaction_ids
        .clear();
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("enabled redox couple must reference at least one reaction")),
        "{report}"
    );

    let mut pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().redox_couples[1]
        .reaction_ids
        .push("fe_redox_oxygen".to_owned());
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("disabled redox couple must not reference active reactions")),
        "{report}"
    );

    let mut pack = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    pack.equilibrium.as_mut().unwrap().redox_couples[0].elements = vec!["Xx".to_owned()];
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("unknown element symbol `Xx`")),
        "{report}"
    );
}

#[test]
fn approved_wateq4f_also_lacks_missing_fe_chloride_enthalpies() {
    // Owner follow-up: check the already-approved wateq4f.dat source before
    // considering any new enthalpy source for the Fe/O2 redox pack.
    let wateq4f = load("data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json");
    let missing = [
        ("Fe+2 + Cl- = FeCl+", 1590u32),
        ("Fe+3 + 2 Cl- = FeCl2+", 279u32),
        ("Fe+3 + 3 Cl- = FeCl3", 283u32),
    ];
    for (reaction, expected_line) in missing {
        let record = wateq4f
            .source_models
            .iter()
            .find(|record| {
                matches!(
                    record,
                    sim_data::SourceModelRecord::PhreeqcSpecies {
                        reaction: found,
                        ..
                    } if found == reaction
                )
            })
            .unwrap_or_else(|| panic!("wateq4f record `{reaction}` missing"));
        let sim_data::SourceModelRecord::PhreeqcSpecies {
            source_line,
            options,
            ..
        } = record
        else {
            unreachable!()
        };
        assert_eq!(*source_line, expected_line, "{reaction}");
        assert!(
            !options.iter().any(|option| option.name == "delta_h"),
            "wateq4f unexpectedly has delta_h for `{reaction}`; revisit Fe/O2 heat curation"
        );
    }
    // Confirm the source record options were read correctly by checking a
    // Fe species that does have a wateq4f delta_h.
    let hydrolysis = wateq4f
        .source_models
        .iter()
        .find_map(|record| match record {
            sim_data::SourceModelRecord::PhreeqcSpecies {
                reaction,
                source_line,
                options,
                ..
            } if reaction == "Fe+3 + H2O = FeOH+2 + H+" => Some((*source_line, options)),
            _ => None,
        })
        .unwrap();
    assert_eq!(hydrolysis.0, 249);
    assert!(hydrolysis.1.iter().any(|option| {
        option.name == "delta_h"
            && option.arguments.first().map(String::as_str) == Some("10.4")
            && option.arguments.get(1).map(String::as_str) == Some("kcal")
    }));
}
