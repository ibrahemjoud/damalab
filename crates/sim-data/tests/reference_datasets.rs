//! Tests for imported COD, ORD and JPL reference catalogs.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_data::{
    CodCrystalStructureCatalog, JplKineticCatalog, OrdReactionCatalog, build_cod_catalog,
    load_json, parse_cod_cif, sha256_hex,
};

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

#[test]
fn cod_catalog_matches_raw_cifs_and_curated_phase_formulas() {
    let root = repo("data/imported/cod-crystal-structures-2026-12-30");
    let catalog: CodCrystalStructureCatalog = serde_json::from_str(
        &fs::read_to_string(repo(
            "data/generated/cod-crystal-structures-2026-12-30/catalog.json",
        ))
        .unwrap(),
    )
    .unwrap();
    catalog.validate().unwrap();
    let mut entries = Vec::new();
    for id in ["9007689", "9008597", "9009005"] {
        let file = root.join(format!("{id}.cif"));
        let bytes = fs::read(&file).unwrap();
        entries.push(
            parse_cod_cif(
                &format!("{id}.cif"),
                &sha256_hex(&bytes),
                std::str::from_utf8(&bytes).unwrap(),
            )
            .unwrap(),
        );
    }
    let regenerated = build_cod_catalog(
        &catalog.dataset_id,
        &catalog.licence,
        &catalog.source,
        entries,
    )
    .unwrap();
    assert_eq!(regenerated, catalog);
    assert_eq!(catalog.entries.len(), 3);
    let calcite = catalog
        .entries
        .iter()
        .find(|entry| entry.cod_id == "9007689")
        .unwrap();
    assert_eq!(calcite.mineral_name.as_deref(), Some("Calcite"));
    assert_eq!(calcite.space_group.as_deref(), Some("R -3 c :H"));
    assert_eq!(calcite.cell.a.as_ref().unwrap().central, Some(4.988));
    assert_eq!(calcite.year, Some(1995));
    assert_eq!(calcite.cod_revision.as_deref(), Some("291455"));

    let m6 = load_json(
        &fs::read_to_string(repo(
            "data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json",
        ))
        .unwrap(),
    )
    .unwrap();
    let resolved = sim_data::reaction_network_from_pack(&m6).unwrap();
    for (phase_id, formula, cod_id) in [
        ("cerargyrite", "AgCl", "9008597"),
        ("calcite", "CaCO3", "9007689"),
        ("fluorite", "CaF2", "9009005"),
    ] {
        let phase = resolved
            .network
            .species
            .iter()
            .find(|species| species.id == phase_id)
            .unwrap();
        assert_eq!(phase.formula.as_deref(), Some(formula));
        let matches = catalog.matches_formula(formula);
        assert_eq!(matches.len(), 1, "{formula}");
        assert_eq!(matches[0].cod_id, cod_id);
        assert_eq!(
            catalog.matches_composition(&phase.composition)[0].cod_id,
            cod_id
        );
    }
    assert_eq!(
        catalog.matches_formula("NaCl").len(),
        0,
        "no unimported crystal structure may be invented"
    );
    let _: BTreeMap<String, u32> = calcite.composition.clone();
}

#[test]
fn jpl_catalog_validates_and_evaluates_published_arrhenius_formula() {
    let catalog: JplKineticCatalog = serde_json::from_str(
        &fs::read_to_string(repo(
            "data/generated/nasa-jpl-evaluation-19-2020/catalog.json",
        ))
        .unwrap(),
    )
    .unwrap();
    catalog.validate().unwrap();
    assert_eq!(catalog.entries.len(), 13);
    let entry = catalog
        .entries
        .iter()
        .find(|entry| entry.id == "JPL19-1B-B1")
        .unwrap();
    assert_eq!(entry.reaction, "O + OH → O2 + H");
    assert_eq!(entry.temperature_min_k, 136.0);
    assert_eq!(entry.temperature_max_k, 515.0);
    assert_eq!(entry.e_over_r_k, -180.0);
    assert_eq!(entry.f_298, 1.15);
    assert_eq!(entry.note, "B1");
    let evaluation = entry.evaluate(298.15).unwrap();
    let expected = entry.a_factor.value * (180.0 / 298.15_f64).exp();
    assert!((evaluation.k_cm3_per_molecule_s - expected).abs() / expected < 1.0e-12);
    assert!(evaluation.within_experimental_range);
    assert!((evaluation.uncertainty_factor - entry.f_298).abs() < 1.0e-12);
    let si_expected = expected * 1.0e-6 * sim_data::AVOGADRO_MOL_INV;
    assert!((evaluation.k_m3_per_mol_s - si_expected).abs() / si_expected < 1.0e-12);
    assert!(entry.evaluate(0.0).is_err());
    let outside = entry.evaluate(600.0).unwrap();
    assert!(!outside.within_experimental_range);
}

#[test]
fn ord_catalog_validates_and_searches_reported_reactions() {
    let catalog: OrdReactionCatalog = serde_json::from_str(
        &fs::read_to_string(repo(
            "data/generated/open-reaction-database-2026-12-30/catalog.json",
        ))
        .unwrap(),
    )
    .unwrap();
    catalog.validate().unwrap();
    assert_eq!(catalog.entries.len(), 90);
    assert_eq!(catalog.licence, "CC-BY-SA-4.0");
    assert_eq!(
        catalog.raw_sha256,
        "7795ec36ff17faee8a8664401eaf317a67f2912db30cedc629ef3b77f7aa77ff"
    );
    let entry = &catalog.entries[0];
    assert_eq!(entry.reaction_id, "ord-ff7a068e31cf4af1a1410cca4024bc84");
    assert_eq!(entry.provenance_doi.as_deref(), Some("10.1039/C5SC04751J"));
    assert_eq!(entry.products[0].yield_percent, Some(30.0));
    assert_eq!(catalog.search("C1CCNCC1").len(), 90);
    assert_eq!(catalog.search("not-present-smiles").len(), 0);
    assert_eq!(
        catalog.search("ord-ff7a068e31cf4af1a1410cca4024bc84").len(),
        1
    );
}
