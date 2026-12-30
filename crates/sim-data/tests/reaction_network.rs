//! Adapter tests for the universal reaction network from schema v11 packs.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::{DataPack, load_json, reaction_network_from_pack, validate_pack};

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn load_pack(path: &str) -> DataPack {
    load_json(&fs::read_to_string(repo(path)).unwrap()).unwrap()
}

#[test]
fn resolves_all_curated_equilibrium_packs_and_links_models() {
    let cases = [
        (
            "data/generated/damalab-m3-aqueous-davies-25c/pack.json",
            8usize,
            3usize,
        ),
        ("data/generated/damalab-m4-agcl-davies-25c/pack.json", 15, 9),
        (
            "data/generated/damalab-m4-co2-gas-davies-25c/pack.json",
            7,
            4,
        ),
        (
            "data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json",
            21,
            16,
        ),
        (
            "data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json",
            51,
            38,
        ),
    ];
    for (path, species_count, reaction_count) in cases {
        let pack = load_pack(path);
        let resolved = reaction_network_from_pack(&pack).unwrap();
        assert_eq!(resolved.network.species.len(), species_count, "{path}");
        assert_eq!(resolved.network.reactions.len(), reaction_count, "{path}");
        assert_eq!(
            resolved.network.stoichiometry.dimensions(),
            (species_count, reaction_count),
            "{path}"
        );
        assert_eq!(resolved.links.len(), reaction_count, "{path}");
        assert!(resolved.links.iter().all(|link| link.has_equilibrium_model));
        for (check, reaction) in resolved
            .network
            .conservation_checks()
            .iter()
            .zip(resolved.network.reactions.iter())
        {
            assert!(
                check.balanced,
                "{path}: reaction `{}` not conserved",
                reaction.id
            );
            assert_eq!(reaction.reversibility.as_str(), "unspecified");
        }
    }

    let m6 = reaction_network_from_pack(&load_pack(
        "data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json",
    ))
    .unwrap();
    let phase_species: Vec<&str> = m6
        .network
        .species
        .iter()
        .filter(|species| species.phase == sim_core::species::SpeciesPhase::Solid)
        .map(|species| species.id.as_str())
        .collect();
    assert_eq!(phase_species, vec!["cerargyrite", "calcite", "fluorite"]);
    let gas_species: Vec<&str> = m6
        .network
        .species
        .iter()
        .filter(|species| species.phase == sim_core::species::SpeciesPhase::Gas)
        .map(|species| species.id.as_str())
        .collect();
    assert_eq!(gas_species, vec!["co2_gas", "o2_gas"]);
    assert!(m6.links.iter().any(|link| {
        link.reaction == "phase_dissolution:cerargyrite"
            && link.origin == sim_data::ReactionOrigin::PhaseDissolution
    }));
    assert!(m6.links.iter().any(|link| {
        link.reaction == "gas_dissolution:co2_gas"
            && link.origin == sim_data::ReactionOrigin::GasDissolution
    }));
    let species = m6
        .network
        .species
        .iter()
        .find(|species| species.id == "cerargyrite")
        .unwrap();
    assert_eq!(species.class, sim_core::species::SpeciesClass::Mineral);
    let gas = m6
        .network
        .species
        .iter()
        .find(|species| species.id == "co2_gas")
        .unwrap();
    assert_eq!(gas.phase, sim_core::species::SpeciesPhase::Gas);
    assert_eq!(m6.redox_couples.len(), 4);
    assert!(m6.redox_couples.iter().any(|couple| {
        couple.id == "fe_oxygen" && couple.enabled && couple.reaction_ids == ["fe_redox_oxygen"]
    }));
    assert!(m6.redox_couples.iter().any(|couple| {
        couple.id == "carbon" && !couple.enabled && couple.reaction_ids.is_empty()
    }));
}

fn synthetic_pack() -> DataPack {
    use sim_data::{
        AccuracyLabel, KineticOrderTerm, KineticRateLawRecord, KineticReactionRecord, KineticValue,
        KineticsModel, Origin, PackMetadata, Phase, ReactionRecord, ReferenceState, Source,
        SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty, Unit,
    };
    use std::collections::BTreeMap;

    let source_id = "synthetic-network-fixture".to_owned();
    let value = |value: f64, unit: Unit| KineticValue {
        value,
        unit,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: 298.15,
            max_k: 298.15,
        },
        source: source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    };
    let species = |id: &str, formula: &str, phase: Phase| SpeciesRecord {
        id: id.to_owned(),
        name: format!("{id} (synthetic)"),
        formula: formula.to_owned(),
        charge: 0,
        phase,
        properties: BTreeMap::new(),
        structure: (id == "A").then(|| sim_data::SpeciesStructureRecord {
            kind: sim_data::StructureKindRecord::Smiles,
            value: "CCO".to_owned(),
            source: Some(source_id.clone()),
            note: Some("Synthetic structure metadata; not a scientific assignment.".to_owned()),
        }),
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    };
    let term = |id: &str, coefficient: f64| StoichiometricTerm {
        species: id.to_owned(),
        coefficient,
    };
    DataPack {
        schema_version: sim_data::SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "synthetic-network-fixture".to_owned(),
            name: "Synthetic reaction-network fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            description: Some("Synthetic test fixture; not scientific data.".to_owned()),
            reference_state: ReferenceState {
                temperature_k: sim_data::REFERENCE_TEMPERATURE_K,
                pressure_pa: sim_data::REFERENCE_PRESSURE_PA,
            },
            origin: Origin::SyntheticFixture,
        },
        sources: vec![Source {
            id: source_id.clone(),
            title: "Synthetic network fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-30".to_owned(),
            origin: Origin::SyntheticFixture,
            reference: "Synthetic test fixture; not scientific data.".to_owned(),
            attribution: "None required (synthetic test fixture).".to_owned(),
            upstream_version: None,
            dataset_id: None,
            url: None,
            notes: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }],
        elements: Vec::new(),
        species: vec![
            species("A", "C2H6O", Phase::Aqueous),
            species("B", "C2H6O", Phase::Aqueous),
        ],
        reactions: vec![ReactionRecord {
            id: "a_to_b".to_owned(),
            name: Some("Synthetic isomerisation".to_owned()),
            lhs: vec![term("A", 1.0)],
            rhs: vec![term("B", 1.0)],
            source: source_id.clone(),
            properties: BTreeMap::new(),
            metadata: Some(sim_data::ReactionMetadataRecord {
                reversibility: Some(sim_data::ReactionReversibilityRecord::Reversible),
                mechanism_id: Some("synthetic-mechanism".to_owned()),
                catalysts: Vec::new(),
                conditions: Some(sim_data::ReactionConditionsRecord {
                    temperature_min_k: Some(298.15),
                    temperature_max_k: Some(298.15),
                    pressure_min_pa: Some(100_000.0),
                    pressure_max_pa: Some(100_000.0),
                }),
                pressure_dependence_ref: None,
                note: Some("Synthetic metadata; not scientific data.".to_owned()),
            }),
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }],
        source_models: Vec::new(),
        transformations: Vec::new(),
        equilibrium: None,
        kinetics: Some(KineticsModel {
            id: "adapter-test-kinetics".to_owned(),
            name: "Synthetic adapter test (not scientific data)".to_owned(),
            species: vec!["A".to_owned(), "B".to_owned()],
            reactions: vec![KineticReactionRecord {
                id: "adapter-test-rate".to_owned(),
                reaction: "a_to_b".to_owned(),
                rate_law: KineticRateLawRecord::MassAction {
                    orders: vec![KineticOrderTerm {
                        species: "A".to_owned(),
                        order: 1.0,
                    }],
                    pre_exponential: value(1.0, Unit::PerSecond),
                    activation_energy: value(0.0, Unit::JoulePerMole),
                },
                source: source_id,
                accuracy: AccuracyLabel::Unknown,
                note: Some("Synthetic test fixture; not scientific data.".to_owned()),
            }],
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }),
        gas_equilibrium: None,
        model_selection: None,
    }
}

#[test]
fn resolves_kinetic_links_from_synthetic_pack() {
    let pack = synthetic_pack();
    let report = validate_pack(&pack);
    assert!(report.is_ok(), "{report}");
    let resolved = reaction_network_from_pack(&pack).unwrap();
    let link = resolved
        .links
        .iter()
        .find(|link| link.reaction == "a_to_b")
        .unwrap();
    assert_eq!(link.kinetic_reaction.as_deref(), Some("adapter-test-rate"));
    let universal = resolved
        .network
        .reactions
        .iter()
        .find(|item| item.id == "a_to_b")
        .unwrap();
    assert_eq!(universal.rate_law_ref.as_deref(), Some("adapter-test-rate"));
    assert_eq!(
        universal.conditions.temperature_range_k,
        Some((298.15, 298.15))
    );
    assert_eq!(
        universal.conditions.pressure_range_pa,
        Some((100_000.0, 100_000.0))
    );
    assert_eq!(universal.reversibility.as_str(), "reversible");
    assert_eq!(
        universal.mechanism_id.as_deref(),
        Some("synthetic-mechanism")
    );
    assert_eq!(resolved.network.stoichiometry.coefficient(0, 0), -1.0);
    assert_eq!(resolved.network.stoichiometry.coefficient(1, 0), 1.0);
    let species_a = resolved
        .network
        .species
        .iter()
        .find(|species| species.id == "A")
        .unwrap();
    assert_eq!(
        species_a
            .structure
            .as_ref()
            .map(|structure| structure.value.as_str()),
        Some("CCO")
    );
}

#[test]
fn schema_v12_metadata_and_structure_validation_rejects_invalid_entries() {
    let mut pack = synthetic_pack();
    pack.species[0].structure.as_mut().unwrap().value = "  ".to_owned();
    pack.reactions[0].metadata.as_mut().unwrap().catalysts = vec!["unknown".to_owned()];
    if let Some(conditions) = pack.reactions[0]
        .metadata
        .as_mut()
        .unwrap()
        .conditions
        .as_mut()
    {
        conditions.temperature_max_k = Some(200.0);
    }
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    let text = report.to_string();
    assert!(text.contains("structure.value"), "{text}");
    assert!(text.contains("unknown catalyst species"), "{text}");
    assert!(text.contains("conditions.temperature"), "{text}");
}

#[test]
fn m6_overrides_preserve_organic_carbon_component_conservation() {
    let pack = load_pack("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json");
    let resolved = reaction_network_from_pack(&pack).unwrap();
    let acetic = resolved
        .network
        .species
        .iter()
        .find(|species| species.id == "CH3COOH")
        .unwrap();
    assert_eq!(acetic.composition.get("C_org").copied(), Some(2));
    assert_eq!(acetic.composition.get("C"), None);
    assert!(
        resolved
            .warnings
            .iter()
            .any(|warning| warning.contains("species_components override"))
    );
    let acid_reaction = resolved
        .network
        .reactions
        .iter()
        .find(|reaction| reaction.id == "acetic_acid_dissociation")
        .unwrap();
    assert!(
        resolved
            .network
            .conservation_checks()
            .iter()
            .zip(resolved.network.reactions.iter())
            .find(|(_, reaction)| reaction.id == acid_reaction.id)
            .unwrap()
            .0
            .balanced
    );
}

#[test]
fn source_model_packs_and_invalid_packs_report_explicit_errors() {
    let source_pack = load_pack("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let error = reaction_network_from_pack(&source_pack).unwrap_err();
    assert!(error.contains("no species records"), "{error}");

    let mut pack = load_pack("data/generated/damalab-m3-aqueous-davies-25c/pack.json");
    pack.reactions[0].rhs[0].species = "missing_species".to_owned();
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    let error = reaction_network_from_pack(&pack).unwrap_err();
    assert!(error.contains("invalid"), "{error}");
}
