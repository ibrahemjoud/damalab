//! Validation and preparation tests for the schema v8 kinetics block.
//! Fixtures are synthetic placeholders, not scientific data.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use sim_data::{
    AccuracyLabel, DataPack, KineticOrderTerm, KineticRateLawRecord, KineticReactionRecord,
    KineticValue, KineticsModel, Origin, PackMetadata, Phase, ReactionRecord, ReferenceState,
    Source, SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty, Unit,
    prepare_kinetics_pack, validate_pack,
};

fn value(value: f64, unit: Unit) -> KineticValue {
    KineticValue {
        value,
        unit,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: 273.15,
            max_k: 373.15,
        },
        source: "synthetic-kinetics-fixture".to_owned(),
        accuracy: AccuracyLabel::Unknown,
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    }
}

fn species(id: &str, formula: &str) -> SpeciesRecord {
    SpeciesRecord {
        id: id.to_owned(),
        name: format!("{id} (synthetic)"),
        formula: formula.to_owned(),
        charge: 0,
        phase: Phase::Aqueous,
        properties: BTreeMap::new(),
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        structure: None,
    }
}

fn term(id: &str, coefficient: f64) -> StoichiometricTerm {
    StoichiometricTerm {
        species: id.to_owned(),
        coefficient,
    }
}

fn synthetic_kinetics_pack() -> DataPack {
    DataPack {
        schema_version: sim_data::SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "synthetic-kinetics-fixture".to_owned(),
            name: "Synthetic kinetics fixture (not scientific data)".to_owned(),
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
            id: "synthetic-kinetics-fixture".to_owned(),
            title: "Synthetic kinetics test fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-28".to_owned(),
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
            species("A", "C2H6O"),
            species("B", "C2H6O"),
            species("C", "H2"),
        ],
        reactions: vec![
            ReactionRecord {
                id: "r_a_to_b".to_owned(),
                name: Some("Synthetic first-order isomerisation".to_owned()),
                lhs: vec![term("A", 1.0)],
                rhs: vec![term("B", 1.0)],
                source: "synthetic-kinetics-fixture".to_owned(),
                properties: BTreeMap::new(),
                note: Some("Synthetic test fixture; not scientific data.".to_owned()),
                metadata: None,
            },
            ReactionRecord {
                id: "r_a_plus_a".to_owned(),
                name: Some("Synthetic second-order fixture".to_owned()),
                lhs: vec![term("A", 2.0)],
                rhs: vec![term("B", 2.0)],
                source: "synthetic-kinetics-fixture".to_owned(),
                properties: BTreeMap::new(),
                note: Some("Synthetic test fixture; not scientific data.".to_owned()),
                metadata: None,
            },
        ],
        source_models: Vec::new(),
        transformations: Vec::new(),
        equilibrium: None,
        kinetics: Some(KineticsModel {
            id: "synthetic-kinetics-model".to_owned(),
            name: "Synthetic kinetics model (not scientific data)".to_owned(),
            species: vec!["A".to_owned(), "B".to_owned()],
            reactions: vec![KineticReactionRecord {
                id: "k_a_to_b".to_owned(),
                reaction: "r_a_to_b".to_owned(),
                rate_law: KineticRateLawRecord::MassAction {
                    orders: vec![KineticOrderTerm {
                        species: "A".to_owned(),
                        order: 1.0,
                    }],
                    pre_exponential: value(2.0, Unit::PerSecond),
                    activation_energy: value(5_000.0, Unit::JoulePerMole),
                },
                source: "synthetic-kinetics-fixture".to_owned(),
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
fn valid_kinetics_pack_prepares_core_model() {
    let pack = synthetic_kinetics_pack();
    let report = validate_pack(&pack);
    assert!(report.is_ok(), "{report}");
    let prepared = prepare_kinetics_pack(&pack).unwrap();
    assert_eq!(prepared.model.species.len(), 2);
    assert_eq!(prepared.model.species[0].id, "A");
    assert_eq!(
        prepared.model.species[0].composition.get("C").copied(),
        Some(2)
    );
    assert_eq!(prepared.model.reactions.len(), 1);
    assert_eq!(prepared.model.reactions[0].reaction_id, "r_a_to_b");
    assert_eq!(prepared.model.reactions[0].terms, vec![(0, -1.0), (1, 1.0)]);
    match &prepared.model.reactions[0].rate_law {
        sim_core::kinetics::KineticRateLaw::MassAction {
            orders,
            pre_exponential_si,
            activation_energy_j_per_mol,
            total_order,
            temperature_range,
        } => {
            assert_eq!(orders, &vec![(0, 1.0)]);
            assert!((pre_exponential_si - 2.0).abs() < 1.0e-15);
            assert!((activation_energy_j_per_mol - 5_000.0).abs() < 1.0e-12);
            assert_eq!(*total_order, 1);
            assert_eq!(*temperature_range, (273.15, 373.15));
        }
        other => panic!("unexpected rate law variant {other:?}"),
    }
    assert_eq!(prepared.model.accuracy, sim_core::AccuracyLabel::Unknown);
    assert_eq!(prepared.sources.len(), 1);
}

#[test]
fn validation_rejects_bad_kinetics_units_orders_and_references() {
    let mut pack = synthetic_kinetics_pack();
    if let Some(KineticRateLawRecord::MassAction {
        pre_exponential, ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        pre_exponential.unit = Unit::CubicMetrePerMoleSecond;
    }
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("requires pre-exponential unit `1/s`")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    if let Some(KineticRateLawRecord::MassAction { orders, .. }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        orders[0].order = 3.0;
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("orders must be integer 1 or 2")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    if let Some(KineticRateLawRecord::MassAction {
        activation_energy, ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        activation_energy.source = "undeclared-source".to_owned();
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("not declared in sources")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    if let Some(KineticRateLawRecord::MassAction {
        activation_energy, ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        activation_energy.value = -1.0;
    }
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("activation energy must be non-negative")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].reaction = "missing-reaction".to_owned();
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("unknown reaction `missing-reaction`")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().species = vec!["A".to_owned(), "C".to_owned()];
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| {
            issue
                .message
                .contains("kinetics.species must include reaction species `B`")
        }),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.pack.origin = Origin::Imported;
    pack.pack.licence = "CC0-1.0".to_owned();
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| {
            issue
                .message
                .contains("imported packs cannot contain a curated kinetics model")
        }),
        "{report}"
    );
}

fn general_mass_action_fixture() -> KineticRateLawRecord {
    KineticRateLawRecord::GeneralMassAction {
        orders: vec![
            KineticOrderTerm {
                species: "A".to_owned(),
                order: 0.5,
            },
            KineticOrderTerm {
                species: "B".to_owned(),
                order: 0.5,
            },
        ],
        pre_exponential: value(2.0, Unit::PerSecond),
        activation_energy: value(5_000.0, Unit::JoulePerMole),
        temperature_exponent: value(0.25, Unit::Dimensionless),
    }
}

#[test]
fn general_mass_action_serializes_with_provenance_and_prepares_core_law() {
    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    let report = validate_pack(&pack);
    assert!(report.is_ok(), "{report}");
    let json = serde_json::to_string_pretty(&pack).unwrap();
    assert!(json.contains("\"general_mass_action\""), "{json}");
    let round_trip: DataPack = serde_json::from_str(&json).unwrap();
    assert_eq!(round_trip, pack);
    let prepared = prepare_kinetics_pack(&pack).unwrap();
    match &prepared.model.reactions[0].rate_law {
        sim_core::kinetics::KineticRateLaw::GeneralMassAction {
            orders,
            pre_exponential_si,
            activation_energy_j_per_mol,
            temperature_exponent,
            temperature_range,
        } => {
            assert_eq!(orders, &vec![(0, 0.5), (1, 0.5)]);
            assert!((pre_exponential_si - 2.0).abs() < 1.0e-15);
            assert!((activation_energy_j_per_mol - 5_000.0).abs() < 1.0e-12);
            assert!((temperature_exponent - 0.25).abs() < 1.0e-15);
            assert_eq!(*temperature_range, (273.15, 373.15));
        }
        other => panic!("unexpected rate law variant {other:?}"),
    }
    assert_eq!(
        prepared.model.reactions[0].accuracy,
        sim_core::AccuracyLabel::Unknown
    );
}

#[test]
fn general_mass_action_validation_enforces_sourced_parameters_and_units() {
    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    if let Some(KineticRateLawRecord::GeneralMassAction {
        temperature_exponent,
        ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        temperature_exponent.source = "undeclared-general-rate-source".to_owned();
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("not declared in sources")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    if let Some(KineticRateLawRecord::GeneralMassAction {
        temperature_exponent,
        ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        temperature_exponent.unit = Unit::PerSecond;
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("dimensionless unit `1`")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    if let Some(KineticRateLawRecord::GeneralMassAction { orders, .. }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        orders[0].order = 0.0;
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("finite and positive")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    if let Some(KineticRateLawRecord::GeneralMassAction { orders, .. }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        orders.truncate(1);
        orders[0].order = 0.75;
    }
    let report = validate_pack(&pack);
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("total order 1 or 2")),
        "{report}"
    );

    let mut pack = synthetic_kinetics_pack();
    pack.kinetics.as_mut().unwrap().reactions[0].rate_law = general_mass_action_fixture();
    if let Some(KineticRateLawRecord::GeneralMassAction {
        pre_exponential, ..
    }) = pack
        .kinetics
        .as_mut()
        .and_then(|kinetics| kinetics.reactions.first_mut())
        .map(|reaction| &mut reaction.rate_law)
    {
        pre_exponential.unit = Unit::CubicMetrePerMoleSecond;
    }
    let report = validate_pack(&pack);
    assert!(
        report.issues().iter().any(|issue| issue
            .message
            .contains("requires pre-exponential unit `1/s`")),
        "{report}"
    );
}

#[test]
fn validation_accepts_supported_second_order_rate_law() {
    let mut pack = synthetic_kinetics_pack();
    let kinetics = pack.kinetics.as_mut().unwrap();
    kinetics.reactions = vec![KineticReactionRecord {
        id: "k_a_plus_a".to_owned(),
        reaction: "r_a_plus_a".to_owned(),
        rate_law: KineticRateLawRecord::MassAction {
            orders: vec![KineticOrderTerm {
                species: "A".to_owned(),
                order: 2.0,
            }],
            pre_exponential: value(1.0e-3, Unit::CubicMetrePerMoleSecond),
            activation_energy: value(1_000.0, Unit::JoulePerMole),
        },
        source: "synthetic-kinetics-fixture".to_owned(),
        accuracy: AccuracyLabel::Unknown,
        note: None,
    }];
    let report = validate_pack(&pack);
    assert!(report.is_ok(), "{report}");
    let prepared = prepare_kinetics_pack(&pack).unwrap();
    assert_eq!(prepared.model.reactions[0].terms, vec![(0, -2.0), (1, 2.0)]);
}
