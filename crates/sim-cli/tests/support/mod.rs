//! Shared synthetic kinetics fixtures for CLI integration tests.
//! All values here are synthetic test placeholders, not scientific data.

#![allow(dead_code)]

use std::collections::BTreeMap;

use sim_data::{
    AccuracyLabel, DataPack, KineticOrderTerm, KineticRateLawRecord, KineticReactionRecord,
    KineticValue, KineticsModel, Origin, PackMetadata, Phase, ReactionRecord, ReferenceState,
    SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty, Unit,
};

const RANGE: TemperatureRange = TemperatureRange::Valid {
    min_k: 273.15,
    max_k: 373.15,
};

fn source() -> sim_data::Source {
    sim_data::Source {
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
    }
}

fn species(id: &str, formula: &str) -> SpeciesRecord {
    SpeciesRecord {
        id: id.to_owned(),
        name: format!("{id} (synthetic kinetics fixture)"),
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

fn reaction(
    id: &str,
    lhs: Vec<StoichiometricTerm>,
    rhs: Vec<StoichiometricTerm>,
) -> ReactionRecord {
    ReactionRecord {
        id: id.to_owned(),
        name: Some(format!("{id} (synthetic)")),
        lhs,
        rhs,
        source: "synthetic-kinetics-fixture".to_owned(),
        properties: BTreeMap::new(),
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        metadata: None,
    }
}

fn value(value: f64, unit: Unit) -> KineticValue {
    KineticValue {
        value,
        unit,
        uncertainty: Uncertainty::NotStated,
        temperature_range: RANGE,
        source: "synthetic-kinetics-fixture".to_owned(),
        accuracy: AccuracyLabel::Unknown,
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    }
}

fn order(species: &str, order: f64) -> KineticOrderTerm {
    KineticOrderTerm {
        species: species.to_owned(),
        order,
    }
}

fn kinetic_reaction(
    id: &str,
    reaction: &str,
    orders: Vec<KineticOrderTerm>,
    pre_exponential: KineticValue,
    activation_energy: KineticValue,
) -> KineticReactionRecord {
    KineticReactionRecord {
        id: id.to_owned(),
        reaction: reaction.to_owned(),
        rate_law: KineticRateLawRecord::MassAction {
            orders,
            pre_exponential,
            activation_energy,
        },
        source: "synthetic-kinetics-fixture".to_owned(),
        accuracy: AccuracyLabel::Unknown,
        note: Some("Synthetic test fixture; not scientific data.".to_owned()),
    }
}

fn pack(
    id: &str,
    species_records: Vec<SpeciesRecord>,
    reactions: Vec<ReactionRecord>,
    kinetics_species: Vec<&str>,
    kinetic_reactions: Vec<KineticReactionRecord>,
) -> DataPack {
    DataPack {
        schema_version: sim_data::SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: id.to_owned(),
            name: format!("{id} (synthetic fixture; not scientific data)"),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            description: Some("Synthetic kinetics test fixture; not scientific data.".to_owned()),
            reference_state: ReferenceState {
                temperature_k: sim_data::REFERENCE_TEMPERATURE_K,
                pressure_pa: sim_data::REFERENCE_PRESSURE_PA,
            },
            origin: Origin::SyntheticFixture,
        },
        sources: vec![source()],
        elements: Vec::new(),
        species: species_records,
        reactions,
        source_models: Vec::new(),
        transformations: Vec::new(),
        equilibrium: None,
        kinetics: Some(KineticsModel {
            id: format!("{id}-model"),
            name: format!("{id} model (synthetic fixture)"),
            species: kinetics_species.into_iter().map(str::to_owned).collect(),
            reactions: kinetic_reactions,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }),
        gas_equilibrium: None,
        model_selection: None,
    }
}

/// First-order isomerisation A -> B with Arrhenius parameters.
pub fn first_order_pack(pre_exponential: f64, activation_energy_j_per_mol: f64) -> DataPack {
    pack(
        "synthetic-first-order-fixture",
        vec![species("A", "C2H6O"), species("B", "C2H6O")],
        vec![reaction(
            "r_a_to_b",
            vec![term("A", 1.0)],
            vec![term("B", 1.0)],
        )],
        vec!["A", "B"],
        vec![kinetic_reaction(
            "k_a_to_b",
            "r_a_to_b",
            vec![order("A", 1.0)],
            value(pre_exponential, Unit::PerSecond),
            value(activation_energy_j_per_mol, Unit::JoulePerMole),
        )],
    )
}

/// Second-order reaction A + B -> C with Arrhenius parameters.
pub fn second_order_pack(pre_exponential: f64, activation_energy_j_per_mol: f64) -> DataPack {
    pack(
        "synthetic-second-order-fixture",
        vec![species("A", "H2"), species("B", "O2"), species("C", "H2O2")],
        vec![reaction(
            "r_a_plus_b_to_c",
            vec![term("A", 1.0), term("B", 1.0)],
            vec![term("C", 1.0)],
        )],
        vec!["A", "B", "C"],
        vec![kinetic_reaction(
            "k_a_plus_b_to_c",
            "r_a_plus_b_to_c",
            vec![order("A", 1.0), order("B", 1.0)],
            value(pre_exponential, Unit::CubicMetrePerMoleSecond),
            value(activation_energy_j_per_mol, Unit::JoulePerMole),
        )],
    )
}

/// Stiff sequential first-order chain A -> B -> C with the given rate
/// constants as pre-exponential factors and zero activation energy.
pub fn stiff_first_order_pack(k1: f64, k2: f64) -> DataPack {
    pack(
        "synthetic-stiff-first-order-fixture",
        vec![
            species("A", "C2H6O"),
            species("B", "C2H6O"),
            species("C", "C2H6O"),
        ],
        vec![
            reaction("r_a_to_b", vec![term("A", 1.0)], vec![term("B", 1.0)]),
            reaction("r_b_to_c", vec![term("B", 1.0)], vec![term("C", 1.0)]),
        ],
        vec!["A", "B", "C"],
        vec![
            kinetic_reaction(
                "k_a_to_b",
                "r_a_to_b",
                vec![order("A", 1.0)],
                value(k1, Unit::PerSecond),
                value(0.0, Unit::JoulePerMole),
            ),
            kinetic_reaction(
                "k_b_to_c",
                "r_b_to_c",
                vec![order("B", 1.0)],
                value(k2, Unit::PerSecond),
                value(0.0, Unit::JoulePerMole),
            ),
        ],
    )
}
