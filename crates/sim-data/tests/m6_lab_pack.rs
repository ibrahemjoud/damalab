//! Reproducibility and composition tests for the combined M6 full-lab pack.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::{
    DataPack, build_aqueous_input_for_pack, curate_m6_lab_pack, load_json,
    prepare_equilibrium_pack, prepare_m6_lab_pack, validate_pack,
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
fn combined_m6_lab_pack_is_valid_reproducible_and_documented() {
    let m3 = load("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    let agcl = load("data/generated/damalab-m4-agcl-davies-25c/pack.json");
    let co2 = load("data/generated/damalab-m4-co2-gas-davies-25c/pack.json");
    let redox = load("data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json");
    let phreeqc = load("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let regenerated = curate_m6_lab_pack(&m3, &agcl, &co2, &redox, &phreeqc).unwrap();
    let committed = load("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    assert_eq!(regenerated, committed);
    assert_eq!(committed.schema_version, 10);
    assert!(validate_pack(&committed).is_ok());
    let equilibrium = committed.equilibrium.as_ref().unwrap();
    assert_eq!(committed.species.len(), 46);
    assert_eq!(committed.reactions.len(), 33);
    assert_eq!(equilibrium.basis_species.len(), 13);
    assert_eq!(equilibrium.phases.len(), 3);
    assert_eq!(equilibrium.gases.len(), 2);
    assert_eq!(equilibrium.redox_couples.len(), 4);
    assert!(equilibrium.solvent_heat_capacity.is_some());
    assert_eq!(equilibrium.species_components.len(), 2);
    assert_eq!(
        equilibrium
            .species_components
            .get("CH3COOH")
            .unwrap()
            .get("C_org"),
        Some(&2)
    );
    assert_eq!(
        equilibrium
            .species_components
            .get("CH3COO-")
            .unwrap()
            .get("C_org"),
        Some(&2)
    );
    let water_auto = equilibrium
        .log_k_models
        .iter()
        .find(|record| record.reaction == "water_autoprotolysis")
        .unwrap();
    assert_eq!(water_auto.source_line, Some(212));
    assert!(water_auto.reaction_enthalpy.is_some());
    assert!(equilibrium.note.as_deref().unwrap_or("").contains("C_org"));
    assert!(
        equilibrium
            .note
            .as_deref()
            .unwrap_or("")
            .contains("disabled")
    );
}

#[test]
fn combined_m6_lab_prepares_and_maps_organic_carbon_component() {
    let pack = load("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    prepare_m6_lab_pack(&pack).unwrap();
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    let acetic = prepared
        .model
        .species
        .iter()
        .find(|species| species.id == "CH3COOH")
        .unwrap();
    assert_eq!(acetic.composition.get("C_org").copied(), Some(2));
    assert_eq!(acetic.composition.get("C"), None);

    let input = build_aqueous_input_for_pack(
        &pack,
        298.15,
        100_000.0,
        1.0,
        &[
            ("CH3COOH".to_owned(), 0.1),
            ("CO2".to_owned(), 0.01),
            ("AgNO3".to_owned(), 0.001),
        ],
        &[],
        0.001,
        &[],
    )
    .unwrap();
    assert!((input.added_elements_mol["C_org"] - 0.2).abs() < 1.0e-15);
    assert!((input.added_elements_mol["C"] - 0.01).abs() < 1.0e-15);
    assert!((input.added_elements_mol["Ag"] - 0.001).abs() < 1.0e-15);
}

#[test]
fn combined_m6_lab_builder_accepts_ca_k_f_and_rejects_unsupported_chemistry() {
    let pack = load("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    for formula in ["Ca(OH)2", "KOH", "HF", "CaCl2", "NaF", "Na2CO3"] {
        let input = build_aqueous_input_for_pack(
            &pack,
            298.15,
            100_000.0,
            1.0,
            &[(formula.to_owned(), 0.01)],
            &[],
            0.0,
            &[],
        )
        .unwrap_or_else(|error| panic!("{formula}: {error}"));
        assert!(!input.added_elements_mol.is_empty());
    }

    let sulfur = build_aqueous_input_for_pack(
        &pack,
        298.15,
        100_000.0,
        1.0,
        &[("H2SO4".to_owned(), 0.01)],
        &[],
        0.0,
        &[],
    )
    .unwrap_err();
    assert!(
        sulfur.contains("no approved thermodynamic data"),
        "{sulfur}"
    );
    assert!(sulfur.contains("S"), "{sulfur}");

    let glucose = build_aqueous_input_for_pack(
        &pack,
        298.15,
        100_000.0,
        1.0,
        &[("C6H12O6".to_owned(), 0.01)],
        &[],
        0.0,
        &[],
    )
    .unwrap_err();
    assert!(glucose.contains("carbon-bearing reagent"), "{glucose}");

    let acetic = build_aqueous_input_for_pack(
        &pack,
        298.15,
        100_000.0,
        1.0,
        &[("CH3COOH".to_owned(), 0.01)],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    assert!((acetic.added_elements_mol["C_org"] - 0.02).abs() < 1.0e-15);
    assert!(!acetic.added_elements_mol.contains_key("C"));
}
