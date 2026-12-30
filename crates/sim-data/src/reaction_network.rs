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
use sim_core::status::SimulationStatus;

use crate::formula::Formula;
use crate::schema::{
    AccuracyLabel, DataPack, KineticRateLawRecord, Phase as SchemaPhase, PropertyKind,
    ReactionMetadataRecord, ReactionReversibilityRecord, RedoxCoupleStatus, StructureKindRecord,
    TemperatureRange,
};
use crate::validate::validate_pack;

/// Where a reaction in the resolved network came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionOrigin {
    /// Declared in `DataPack::reactions`.
    DeclaredReaction,
    /// Generated from `equilibrium.phases` dissolution `solid + lhs = rhs`.
    PhaseDissolution,
    /// Generated from `equilibrium.gases` dissolution `gas + lhs = rhs`.
    GasDissolution,
}

impl ReactionOrigin {
    /// Stable lower-case name used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeclaredReaction => "declared_reaction",
            Self::PhaseDissolution => "phase_dissolution",
            Self::GasDissolution => "gas_dissolution",
        }
    }
}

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
    /// Origin of this reaction in the resolved network.
    pub origin: ReactionOrigin,
}

/// Resolved redox-couple metadata from `equilibrium.redox_couples`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRedoxCouple {
    /// Stable couple identifier.
    pub id: String,
    /// Human-readable couple name.
    pub name: String,
    /// Element symbols involved.
    pub elements: Vec<String>,
    /// True when the pack marks the couple enabled.
    pub enabled: bool,
    /// Reaction ids linked to an enabled couple.
    pub reaction_ids: Vec<String>,
    /// Declared source/policy identifier.
    pub source: String,
    /// Raw source accuracy label.
    pub accuracy: AccuracyLabel,
    /// Explanatory note (mandatory for disabled couples in validated packs).
    pub note: Option<String>,
}

/// Summary of how a resolved network maps to existing solver records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkSolverCompatibility {
    /// Declared reaction records linked into the network.
    pub declared_reactions: usize,
    /// Generated pure-solid dissolution reactions.
    pub phase_dissolution_reactions: usize,
    /// Generated gas dissolution reactions.
    pub gas_dissolution_reactions: usize,
    /// Reactions with an equilibrium logK model.
    pub equilibrium_log_k_links: usize,
    /// Reactions with a linked kinetic rate law.
    pub kinetics_rate_law_links: usize,
    /// Declared redox couples.
    pub redox_couples: usize,
    /// Enabled redox couples.
    pub enabled_redox_couples: usize,
    /// Reversible-metadata reactions whose linked kinetics provide forward rate only.
    pub reversible_forward_only_rate_laws: usize,
    /// Network/solver compatibility status.
    pub status: SimulationStatus,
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
    /// Resolved redox-couple metadata.
    pub redox_couples: Vec<ResolvedRedoxCouple>,
    /// Source ids referenced by species/reaction records.
    pub source_ids: BTreeSet<String>,
    /// Non-fatal adapter notes.
    pub warnings: Vec<String>,
}

impl ResolvedReactionNetwork {
    /// Summarize solver-record linkage and network compatibility.
    #[must_use]
    pub fn solver_compatibility(&self) -> NetworkSolverCompatibility {
        let declared_reactions = self
            .links
            .iter()
            .filter(|link| link.origin == ReactionOrigin::DeclaredReaction)
            .count();
        let phase_dissolution_reactions = self
            .links
            .iter()
            .filter(|link| link.origin == ReactionOrigin::PhaseDissolution)
            .count();
        let gas_dissolution_reactions = self
            .links
            .iter()
            .filter(|link| link.origin == ReactionOrigin::GasDissolution)
            .count();
        let equilibrium_log_k_links = self
            .links
            .iter()
            .filter(|link| link.has_equilibrium_model)
            .count();
        let kinetics_rate_law_links = self
            .links
            .iter()
            .filter(|link| link.kinetic_reaction.is_some())
            .count();
        let reversible_forward_only_rate_laws = self
            .network
            .reactions
            .iter()
            .filter(|reaction| {
                reaction.reversibility == Reversibility::Reversible
                    && reaction.rate_law_ref.is_some()
            })
            .count();
        let status = if self.warnings.is_empty() {
            SimulationStatus::Success
        } else {
            SimulationStatus::SuccessWithWarnings
        };
        NetworkSolverCompatibility {
            declared_reactions,
            phase_dissolution_reactions,
            gas_dissolution_reactions,
            equilibrium_log_k_links,
            kinetics_rate_law_links,
            redox_couples: self.redox_couples.len(),
            enabled_redox_couples: self.redox_couples.iter().filter(|c| c.enabled).count(),
            reversible_forward_only_rate_laws,
            status,
        }
    }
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
        KineticRateLawRecord::GeneralMassAction {
            pre_exponential,
            activation_energy,
            temperature_exponent,
            ..
        } => intersect_ranges(
            intersect_ranges(
                temperature_range(&pre_exponential.temperature_range)
                    .ok()
                    .flatten(),
                temperature_range(&activation_energy.temperature_range)
                    .ok()
                    .flatten(),
            ),
            temperature_range(&temperature_exponent.temperature_range)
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
    let mut reaction_ids = BTreeSet::new();
    for record in &pack.reactions {
        reaction_ids.insert(record.id.clone());
    }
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
        let reversibility = map_reversibility(metadata.and_then(|item| item.reversibility));
        if reversibility == Reversibility::Reversible
            && let Some(kinetic) = kinetic_record
        {
            warnings.push(format!(
                "reaction `{}` is marked reversible but linked kinetic record `{}` supplies only a forward rate law; the reverse direction is not inferred (supply a separate sourced reverse reaction/rate law)",
                record.id, kinetic.id
            ));
        }
        if let Some(kinetic) = kinetic_record {
            match &kinetic.rate_law {
                KineticRateLawRecord::MassAction { orders, .. }
                | KineticRateLawRecord::GeneralMassAction { orders, .. } => {
                    for order_term in orders {
                        let Some(index) = species_index.get(order_term.species.as_str()) else {
                            return Err(format!(
                                "kinetic reaction `{}` rate-law order species `{}` is not in the network",
                                kinetic.id, order_term.species
                            ));
                        };
                        if species[*index].phase != SpeciesPhase::Aqueous {
                            return Err(format!(
                                "kinetic reaction `{}` rate-law order species `{}` is not aqueous",
                                kinetic.id, order_term.species
                            ));
                        }
                    }
                }
            }
        }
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
            reversibility,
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
            origin: ReactionOrigin::DeclaredReaction,
        });
    }

    let mut redox_couples = Vec::new();
    if let Some(equilibrium) = &pack.equilibrium {
        // Add pure solid phases and gases as full network species with phase labels.
        for phase in &equilibrium.phases {
            add_equilibrium_species(
                &mut species,
                &mut source_ids,
                &phase.id,
                &phase.name,
                &phase.formula,
                SpeciesPhase::Solid,
                SpeciesClass::Mineral,
                &phase.source,
                "solid phase",
            )?;
        }
        for gas in &equilibrium.gases {
            add_equilibrium_species(
                &mut species,
                &mut source_ids,
                &gas.id,
                &gas.name,
                &gas.formula,
                SpeciesPhase::Gas,
                SpeciesClass::Molecule,
                &gas.source,
                "gas component",
            )?;
        }
        let species_index: BTreeMap<&str, usize> = species
            .iter()
            .enumerate()
            .map(|(index, item)| (item.id.as_str(), index))
            .collect();
        for phase in &equilibrium.phases {
            add_dissolution_reaction(
                &species,
                &species_index,
                &mut source_ids,
                &mut reaction_ids,
                &mut reactions,
                &mut links,
                &format!("phase_dissolution:{}", phase.id),
                &phase.name,
                &phase.id,
                &phase.lhs,
                &phase.rhs,
                &phase.model,
                &phase.temperature_range,
                &phase.source,
                &format!("equilibrium.phase.{}", phase.id),
                ReactionOrigin::PhaseDissolution,
            )?;
        }
        for gas in &equilibrium.gases {
            add_dissolution_reaction(
                &species,
                &species_index,
                &mut source_ids,
                &mut reaction_ids,
                &mut reactions,
                &mut links,
                &format!("gas_dissolution:{}", gas.id),
                &gas.name,
                &gas.id,
                &gas.lhs,
                &gas.rhs,
                &gas.model,
                &gas.temperature_range,
                &gas.source,
                &format!("equilibrium.gas.{}", gas.id),
                ReactionOrigin::GasDissolution,
            )?;
        }
        for couple in &equilibrium.redox_couples {
            let enabled = couple.status == RedoxCoupleStatus::Enabled;
            if enabled {
                for reaction_id in &couple.reaction_ids {
                    if !reaction_ids.contains(reaction_id) {
                        return Err(format!(
                            "redox couple `{}` references unknown reaction id `{reaction_id}`",
                            couple.id
                        ));
                    }
                }
            }
            source_ids.insert(couple.source.clone());
            redox_couples.push(ResolvedRedoxCouple {
                id: couple.id.clone(),
                name: couple.name.clone(),
                elements: couple.elements.clone(),
                enabled,
                reaction_ids: coupling_reaction_ids(enabled, &couple.reaction_ids),
                source: couple.source.clone(),
                accuracy: couple.accuracy,
                note: couple.note.clone(),
            });
        }
    }

    let network = ReactionNetwork::new(species, reactions).map_err(|error| error.to_string())?;
    Ok(ResolvedReactionNetwork {
        pack_id: pack.pack.id.clone(),
        pack_name: pack.pack.name.clone(),
        pack_version: pack.pack.version.clone(),
        schema_version: pack.schema_version,
        network,
        links,
        redox_couples,
        source_ids,
        warnings,
    })
}

fn coupling_reaction_ids(enabled: bool, reaction_ids: &[String]) -> Vec<String> {
    if enabled {
        reaction_ids.to_vec()
    } else {
        Vec::new()
    }
}

#[allow(clippy::too_many_arguments)]
fn add_equilibrium_species(
    species: &mut Vec<Species>,
    source_ids: &mut BTreeSet<String>,
    id: &str,
    name: &str,
    formula_text: &str,
    phase: SpeciesPhase,
    class: SpeciesClass,
    source: &str,
    label: &str,
) -> Result<(), String> {
    if species.iter().any(|item| item.id == id) {
        return Err(format!(
            "equilibrium {label} id `{id}` collides with an existing network species id"
        ));
    }
    let formula = Formula::parse(formula_text).map_err(|error| {
        format!("equilibrium {label} `{id}` has invalid formula `{formula_text}`: {error}")
    })?;
    let mut composition = BTreeMap::new();
    for (number, count) in formula.iter() {
        let symbol = crate::formula::element_symbol(number).ok_or_else(|| {
            format!("invalid atomic number {number} in equilibrium {label} `{id}`")
        })?;
        composition.insert(symbol.to_owned(), count);
    }
    source_ids.insert(source.to_owned());
    species.push(Species {
        id: id.to_owned(),
        name: name.to_owned(),
        formula: Some(formula_text.to_owned()),
        composition,
        charge: 0,
        phase,
        class,
        structure: None,
        molar_mass_kg_per_mol: None,
        provenance_ref: Some(source.to_owned()),
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_dissolution_reaction(
    species: &[Species],
    species_index: &BTreeMap<&str, usize>,
    source_ids: &mut BTreeSet<String>,
    reaction_ids: &mut BTreeSet<String>,
    reactions: &mut Vec<Reaction>,
    links: &mut Vec<ReactionLink>,
    id: &str,
    name: &str,
    phase_species_id: &str,
    lhs: &[crate::schema::StoichiometricTerm],
    rhs: &[crate::schema::StoichiometricTerm],
    model: &crate::schema::Log10KModelRecord,
    temperature_range_record: &TemperatureRange,
    source: &str,
    equilibrium_ref: &str,
    origin: ReactionOrigin,
) -> Result<(), String> {
    if !reaction_ids.insert(id.to_owned()) {
        return Err(format!(
            "generated dissolution reaction id `{id}` collides with an existing reaction id"
        ));
    }
    let phase_species_index = *species_index.get(phase_species_id).ok_or_else(|| {
        format!("dissolution reaction `{id}` references missing phase species `{phase_species_id}`")
    })?;
    let mut net: BTreeMap<usize, f64> = BTreeMap::new();
    *net.entry(phase_species_index).or_insert(0.0) -= 1.0;
    for term in lhs {
        let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
            format!(
                "dissolution reaction `{id}` references unknown species `{}`",
                term.species
            )
        })?;
        *net.entry(index).or_insert(0.0) -= term.coefficient;
    }
    for term in rhs {
        let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
            format!(
                "dissolution reaction `{id}` references unknown species `{}`",
                term.species
            )
        })?;
        *net.entry(index).or_insert(0.0) += term.coefficient;
    }
    net.retain(|_, coefficient| coefficient.abs() > 1.0e-12);
    if net.is_empty() {
        return Err(format!(
            "dissolution reaction `{id}` has no net stoichiometric terms"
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
    let temperature_range_k = temperature_range(temperature_range_record)?;
    let temperature_dependence_ref = match model {
        crate::schema::Log10KModelRecord::Constant { .. } => None,
        _ => Some(equilibrium_ref.to_owned()),
    };
    reactions.push(Reaction {
        id: id.to_owned(),
        name: Some(name.to_owned()),
        terms,
        reversibility: Reversibility::Unspecified,
        phase,
        mechanism_id: None,
        rate_law_ref: None,
        equilibrium_constant_ref: Some(equilibrium_ref.to_owned()),
        temperature_dependence_ref,
        pressure_dependence_ref: None,
        catalyst_indices: Vec::new(),
        conditions: ReactionConditions {
            temperature_range_k,
            pressure_range_pa: None,
        },
        provenance_ref: Some(source.to_owned()),
    });
    source_ids.insert(source.to_owned());
    links.push(ReactionLink {
        reaction: id.to_owned(),
        source: source.to_owned(),
        has_equilibrium_model: true,
        kinetic_reaction: None,
        origin,
    });
    Ok(())
}
