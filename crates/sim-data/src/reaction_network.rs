//! Adapter from schema v11 data packs to the solver-facing universal reaction
//! network in `sim-core`.
//!
//! No new scientific values are synthesized here: formulas are parsed with
//! the existing strict formula parser, optional species-component overrides
//! from `equilibrium.species_components` are respected, and reaction metadata
//! merely points to existing equilibrium/kinetic records.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::network::ReactionNetwork;
use sim_core::reaction::{Reaction, ReactionConditions, Reversibility, SpeciesCoefficient};
use sim_core::species::{Species, SpeciesClass, SpeciesPhase, StructureKind, StructureRef};

use crate::formula::Formula;
use crate::schema::{
    DataPack, KineticRateLawRecord, Phase as SchemaPhase, PropertyKind, ReactionMetadataRecord,
    ReactionReversibilityRecord, StructureKindRecord, TemperatureRange,
};
use crate::validate::validate_pack;

/// Link from a universal reaction to existing solver-ready data records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionLink {
    /// Universal reaction id.
    pub reaction: String,
    /// Source id from the reaction record.
    pub source: String,
    /// True when an equilibrium logK record exists for this reaction.
    pub has_equilibrium_model: bool,
    /// Kinetic reaction record id, when a kinetics model references it.
    pub kinetic_reaction: Option<String>,
}

/// Resolved reaction network plus pack provenance and legacy links.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedReactionNetwork {
    /// Pack identifier.
    pub pack_id: String,
    /// Pack name.
    pub pack_name: String,
    /// Pack version.
    pub pack_version: String,
    /// Pack schema version.
    pub schema_version: u32,
    /// Validated universal network.
    pub network: ReactionNetwork,
    /// Per-reaction solver-record links.
    pub links: Vec<ReactionLink>,
    /// Source ids referenced by species/reaction records.
    pub source_ids: BTreeSet<String>,
    /// Non-fatal adapter notes.
    pub warnings: Vec<String>,
}

fn map_phase(phase: SchemaPhase) -> SpeciesPhase {
    match phase {
        SchemaPhase::Aqueous => SpeciesPhase::Aqueous,
        SchemaPhase::Gas => SpeciesPhase::Gas,
        SchemaPhase::Liquid => SpeciesPhase::Liquid,
        SchemaPhase::Solid => SpeciesPhase::Solid,
    }
}

fn temperature_range(range: &TemperatureRange) -> Result<Option<(f64, f64)>, String> {
    match range {
        TemperatureRange::Valid { min_k, max_k } => {
            if !min_k.is_finite() || !max_k.is_finite() || *min_k <= 0.0 || *max_k < *min_k {
                Err("invalid temperature range".to_owned())
            } else {
                Ok(Some((*min_k, *max_k)))
            }
        }
        TemperatureRange::NotApplicable { .. } => Ok(None),
    }
}

fn intersect_ranges(first: Option<(f64, f64)>, second: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (first, second) {
        (Some((a_min, a_max)), Some((b_min, b_max))) => {
            let min = a_min.max(b_min);
            let max = a_max.min(b_max);
            (min <= max).then_some((min, max))
        }
        (Some(range), None) | (None, Some(range)) => Some(range),
        (None, None) => None,
    }
}

fn map_structure_kind(kind: StructureKindRecord) -> StructureKind {
    match kind {
        StructureKindRecord::Smiles => StructureKind::Smiles,
        StructureKindRecord::Inchi => StructureKind::Inchi,
        StructureKindRecord::XyzReference => StructureKind::XyzReference,
        StructureKindRecord::ExternalReference => StructureKind::ExternalReference,
    }
}

fn map_reversibility(reversibility: Option<ReactionReversibilityRecord>) -> Reversibility {
    match reversibility {
        None | Some(ReactionReversibilityRecord::Unspecified) => Reversibility::Unspecified,
        Some(ReactionReversibilityRecord::Reversible) => Reversibility::Reversible,
        Some(ReactionReversibilityRecord::IrreversibleForward) => {
            Reversibility::IrreversibleForward
        }
    }
}

fn metadata_temperature_range(
    metadata: Option<&ReactionMetadataRecord>,
) -> Result<Option<(f64, f64)>, String> {
    let Some(conditions) = metadata.and_then(|metadata| metadata.conditions.as_ref()) else {
        return Ok(None);
    };
    match (conditions.temperature_min_k, conditions.temperature_max_k) {
        (None, None) => Ok(None),
        (Some(min), Some(max)) if min.is_finite() && max.is_finite() && min > 0.0 && max >= min => {
            Ok(Some((min, max)))
        }
        (Some(min), Some(max)) => Err(format!(
            "reaction metadata has invalid temperature bounds [{min}, {max}] K"
        )),
        _ => Err("reaction metadata temperature min/max must be provided together".to_owned()),
    }
}

fn metadata_pressure_range(
    metadata: Option<&ReactionMetadataRecord>,
) -> Result<Option<(f64, f64)>, String> {
    let Some(conditions) = metadata.and_then(|metadata| metadata.conditions.as_ref()) else {
        return Ok(None);
    };
    match (conditions.pressure_min_pa, conditions.pressure_max_pa) {
        (None, None) => Ok(None),
        (Some(min), Some(max)) if min.is_finite() && max.is_finite() && min > 0.0 && max >= min => {
            Ok(Some((min, max)))
        }
        (Some(min), Some(max)) => Err(format!(
            "reaction metadata has invalid pressure bounds [{min}, {max}] Pa"
        )),
        _ => Err("reaction metadata pressure min/max must be provided together".to_owned()),
    }
}

fn intersect_required_ranges(
    label: &str,
    first: Option<(f64, f64)>,
    second: Option<(f64, f64)>,
) -> Result<Option<(f64, f64)>, String> {
    match (first, second) {
        (Some((a_min, a_max)), Some((b_min, b_max))) => {
            let min = a_min.max(b_min);
            let max = a_max.min(b_max);
            if min > max {
                Err(format!(
                    "{label} has no overlapping validity range: [{a_min}, {a_max}] and [{b_min}, {b_max}]"
                ))
            } else {
                Ok(Some((min, max)))
            }
        }
        (Some(range), None) | (None, Some(range)) => Ok(Some(range)),
        (None, None) => Ok(None),
    }
}

fn kinetic_temperature_range(record: &crate::schema::KineticReactionRecord) -> Option<(f64, f64)> {
    match &record.rate_law {
        KineticRateLawRecord::MassAction {
            pre_exponential,
            activation_energy,
            ..
        } => intersect_ranges(
            temperature_range(&pre_exponential.temperature_range)
                .ok()
                .flatten(),
            temperature_range(&activation_energy.temperature_range)
                .ok()
                .flatten(),
        ),
    }
}

/// Resolve a validated data pack into a universal reaction network.
pub fn reaction_network_from_pack(pack: &DataPack) -> Result<ResolvedReactionNetwork, String> {
    let report = validate_pack(pack);
    if !report.is_ok() {
        return Err(format!("data pack is invalid:\n{report}"));
    }
    if pack.species.is_empty() {
        return Err("data pack contains no species records".to_owned());
    }
    if pack.reactions.is_empty() {
        return Err("data pack contains no reaction records".to_owned());
    }

    let overrides = pack
        .equilibrium
        .as_ref()
        .map(|equilibrium| &equilibrium.species_components);
    let mut species = Vec::with_capacity(pack.species.len());
    let mut source_ids = BTreeSet::new();
    let mut warnings = Vec::new();
    for record in &pack.species {
        let is_electron = record.formula == "e" && record.charge == -1;
        let (mut composition, class) = if is_electron {
            (BTreeMap::new(), SpeciesClass::Electron)
        } else {
            let formula = Formula::parse(&record.formula).map_err(|error| {
                format!(
                    "species `{}` formula `{}` is invalid: {error}",
                    record.id, record.formula
                )
            })?;
            let mut counts = BTreeMap::new();
            for (number, count) in formula.iter() {
                let symbol = crate::formula::element_symbol(number).ok_or_else(|| {
                    format!(
                        "invalid atomic number {number} while resolving `{}`",
                        record.id
                    )
                })?;
                counts.insert(symbol.to_owned(), count);
            }
            let class = match record.phase {
                SchemaPhase::Solid => SpeciesClass::Mineral,
                SchemaPhase::Liquid | SchemaPhase::Gas | SchemaPhase::Aqueous => {
                    if record.charge != 0 {
                        SpeciesClass::Ion
                    } else if counts.len() == 1
                        && counts.values().next().copied() == Some(1)
                        && record.formula.chars().all(|ch| ch.is_ascii_alphabetic())
                    {
                        SpeciesClass::Atom
                    } else {
                        SpeciesClass::Molecule
                    }
                }
            };
            (counts, class)
        };
        if let Some(overrides) = overrides
            && let Some(override_components) = overrides.get(&record.id)
        {
            if is_electron {
                return Err(format!(
                    "species `{}` is the electron and must not have a species_components override",
                    record.id
                ));
            }
            composition = override_components.clone();
            warnings.push(format!(
                "species `{}` uses declared species_components override for conservation bookkeeping",
                record.id
            ));
        }
        let molar_mass_kg_per_mol = record
            .properties
            .get(&PropertyKind::MolarMass)
            .map(|quantity| quantity.unit.to_si(quantity.value))
            .filter(|value| value.is_finite() && *value > 0.0);
        let provenance_ref = record
            .properties
            .values()
            .next()
            .map(|quantity| quantity.source.clone());
        if let Some(source) = &provenance_ref {
            source_ids.insert(source.clone());
        }
        let formula = Some(record.formula.clone());
        let structure = record.structure.as_ref().map(|structure| StructureRef {
            kind: map_structure_kind(structure.kind),
            value: structure.value.clone(),
        });
        species.push(Species {
            id: record.id.clone(),
            name: record.name.clone(),
            formula,
            composition,
            charge: record.charge,
            phase: map_phase(record.phase),
            class,
            structure,
            molar_mass_kg_per_mol,
            provenance_ref,
        });
    }

    let species_index: BTreeMap<&str, usize> = species
        .iter()
        .enumerate()
        .map(|(index, item)| (item.id.as_str(), index))
        .collect();
    let equilibrium_by_reaction: BTreeMap<&str, &crate::schema::EquilibriumLogKRecord> = pack
        .equilibrium
        .as_ref()
        .map(|equilibrium| {
            equilibrium
                .log_k_models
                .iter()
                .map(|record| (record.reaction.as_str(), record))
                .collect()
        })
        .unwrap_or_default();
    let kinetics_by_reaction: BTreeMap<&str, &crate::schema::KineticReactionRecord> = pack
        .kinetics
        .as_ref()
        .map(|kinetics| {
            kinetics
                .reactions
                .iter()
                .map(|record| (record.reaction.as_str(), record))
                .collect()
        })
        .unwrap_or_default();

    let mut reactions = Vec::with_capacity(pack.reactions.len());
    let mut links = Vec::with_capacity(pack.reactions.len());
    for record in &pack.reactions {
        let mut net: BTreeMap<usize, f64> = BTreeMap::new();
        for term in &record.lhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` references unknown species `{}`",
                    record.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) -= term.coefficient;
        }
        for term in &record.rhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` references unknown species `{}`",
                    record.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) += term.coefficient;
        }
        net.retain(|_, coefficient| coefficient.abs() > 1.0e-12);
        if net.is_empty() {
            return Err(format!(
                "reaction `{}` has no net stoichiometric terms after combining sides",
                record.id
            ));
        }
        let terms: Vec<SpeciesCoefficient> = net
            .into_iter()
            .map(|(species_index, coefficient)| SpeciesCoefficient {
                species_index,
                coefficient,
            })
            .collect();
        let participating_phases: BTreeSet<SpeciesPhase> = terms
            .iter()
            .map(|term| species[term.species_index].phase)
            .collect();
        let phase = if participating_phases.len() == 1 {
            participating_phases.into_iter().next()
        } else {
            None
        };
        let equilibrium_record = equilibrium_by_reaction.get(record.id.as_str()).copied();
        let kinetic_record = kinetics_by_reaction.get(record.id.as_str()).copied();
        let mut temperature_range_k = None;
        if let Some(eq) = equilibrium_record {
            temperature_range_k = temperature_range(&eq.temperature_range)?;
        }
        if let Some(kinetic) = kinetic_record {
            let kinetic_range = kinetic_temperature_range(kinetic);
            temperature_range_k = intersect_ranges(temperature_range_k, kinetic_range);
        }
        let metadata = record.metadata.as_ref();
        let metadata_temperature = metadata_temperature_range(metadata)?;
        temperature_range_k = intersect_required_ranges(
            &format!("reaction `{}` temperature range", record.id),
            temperature_range_k,
            metadata_temperature,
        )?;
        let pressure_range_pa = metadata_pressure_range(metadata)?;
        let catalyst_indices =
            metadata
                .map(|metadata| {
                    metadata
                        .catalysts
                        .iter()
                        .map(|catalyst| {
                            species_index.get(catalyst.as_str()).copied().ok_or_else(|| {
                            format!(
                                "reaction `{}` catalyst `{catalyst}` is not a known species",
                                record.id
                            )
                        })
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?
                .unwrap_or_default();
        let temperature_dependence_ref = equilibrium_record.and_then(|eq| match &eq.model {
            crate::schema::Log10KModelRecord::Constant { .. } => None,
            _ => Some(format!("equilibrium.log_k_models:{}", record.id)),
        });
        reactions.push(Reaction {
            id: record.id.clone(),
            name: record.name.clone(),
            terms,
            reversibility: map_reversibility(metadata.and_then(|item| item.reversibility)),
            phase,
            mechanism_id: metadata.and_then(|item| item.mechanism_id.clone()),
            rate_law_ref: kinetic_record.map(|record| record.id.clone()),
            equilibrium_constant_ref: equilibrium_record.map(|_| record.id.clone()),
            temperature_dependence_ref,
            pressure_dependence_ref: metadata.and_then(|item| item.pressure_dependence_ref.clone()),
            catalyst_indices,
            conditions: ReactionConditions {
                temperature_range_k,
                pressure_range_pa,
            },
            provenance_ref: Some(record.source.clone()),
        });
        source_ids.insert(record.source.clone());
        links.push(ReactionLink {
            reaction: record.id.clone(),
            source: record.source.clone(),
            has_equilibrium_model: equilibrium_record.is_some(),
            kinetic_reaction: kinetic_record.map(|record| record.id.clone()),
        });
    }

    let network = ReactionNetwork::new(species, reactions).map_err(|error| error.to_string())?;
    Ok(ResolvedReactionNetwork {
        pack_id: pack.pack.id.clone(),
        pack_name: pack.pack.name.clone(),
        pack_version: pack.pack.version.clone(),
        schema_version: pack.schema_version,
        network,
        links,
        source_ids,
        warnings,
    })
}
