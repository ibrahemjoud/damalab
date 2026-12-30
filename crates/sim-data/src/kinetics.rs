//! Solver-ready kinetics model preparation from validated data packs.

use std::collections::BTreeMap;

use sim_core::AccuracyLabel as CoreAccuracyLabel;
use sim_core::kinetics::{KineticRateLaw, KineticReaction, KineticSpecies, KineticsModel};

use crate::formula::{Formula, element_symbol};
use crate::schema::{DataPack, KineticRateLawRecord, Phase, TemperatureRange};
use crate::validate::validate_pack;

/// Summary of one data source shown in kinetics reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KineticsSourceSummary {
    /// Source identifier.
    pub id: String,
    /// Source title.
    pub title: String,
    /// Source version.
    pub version: String,
    /// Source licence.
    pub licence: String,
    /// Required attribution text.
    pub attribution: String,
}

/// Validated solver-ready kinetics model with pack metadata.
pub struct PreparedKinetics {
    /// Core kinetics model.
    pub model: KineticsModel,
    /// Pack identifier.
    pub pack_id: String,
    /// Pack name.
    pub pack_name: String,
    /// Pack version.
    pub pack_version: String,
    /// Pack licence.
    pub pack_licence: String,
    /// Kinetics model identifier.
    pub kinetics_id: String,
    /// Source summaries.
    pub sources: Vec<KineticsSourceSummary>,
}

impl std::fmt::Debug for PreparedKinetics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedKinetics")
            .field("model", &self.model)
            .field("pack_id", &self.pack_id)
            .field("kinetics_id", &self.kinetics_id)
            .finish_non_exhaustive()
    }
}

fn valid_temperature_range(range: &TemperatureRange, label: &str) -> Result<(f64, f64), String> {
    match range {
        TemperatureRange::Valid { min_k, max_k } => {
            if !min_k.is_finite() || !max_k.is_finite() || *min_k <= 0.0 || *max_k < *min_k {
                return Err(format!("{label} has an invalid temperature range"));
            }
            Ok((*min_k, *max_k))
        }
        TemperatureRange::NotApplicable { .. } => {
            Err(format!("{label} requires a valid temperature range"))
        }
    }
}

/// Convert a validated data pack's `kinetics` block into a solver-ready
/// constant-volume, isothermal mass-action kinetics model.
pub fn prepare_kinetics_pack(pack: &DataPack) -> Result<PreparedKinetics, String> {
    let report = validate_pack(pack);
    if !report.is_ok() {
        return Err(format!("data pack is invalid:\n{report}"));
    }
    let _ = crate::reaction_network::reaction_network_from_pack(pack)?;
    let kinetics = pack
        .kinetics
        .as_ref()
        .ok_or_else(|| "data pack contains no kinetics model".to_owned())?;

    let mut species_ids = BTreeMap::new();
    for (index, id) in kinetics.species.iter().enumerate() {
        species_ids.insert(id.as_str(), index);
    }
    let mut model_species = Vec::with_capacity(kinetics.species.len());
    for id in &kinetics.species {
        let record = pack
            .species
            .iter()
            .find(|record| record.id == *id)
            .ok_or_else(|| format!("kinetics species `{id}` is missing from pack species"))?;
        if record.phase != Phase::Aqueous {
            return Err(format!(
                "kinetics species `{id}` must have aqueous phase in M5"
            ));
        }
        let formula = Formula::parse(&record.formula)
            .map_err(|error| format!("kinetics species `{id}` formula error: {error}"))?;
        let mut composition = BTreeMap::new();
        for (number, count) in formula.iter() {
            let symbol = element_symbol(number)
                .ok_or_else(|| format!("invalid atomic number {number} in `{id}`"))?;
            composition.insert(symbol.to_owned(), count);
        }
        model_species.push(KineticSpecies {
            id: record.id.clone(),
            name: record.name.clone(),
            charge: record.charge,
            composition,
        });
    }

    let reactions_by_id: BTreeMap<&str, &crate::schema::ReactionRecord> = pack
        .reactions
        .iter()
        .map(|reaction| (reaction.id.as_str(), reaction))
        .collect();
    let mut model_reactions = Vec::with_capacity(kinetics.reactions.len());
    let mut model_accuracy = CoreAccuracyLabel::Measured;
    for kinetic_reaction in &kinetics.reactions {
        let reaction = reactions_by_id
            .get(kinetic_reaction.reaction.as_str())
            .ok_or_else(|| {
                format!(
                    "kinetic reaction `{}` references unknown reaction `{}`",
                    kinetic_reaction.id, kinetic_reaction.reaction
                )
            })?;
        let mut net: BTreeMap<usize, f64> = BTreeMap::new();
        for term in &reaction.lhs {
            let index = *species_ids.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` species `{}` is not in kinetics.species",
                    reaction.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) -= term.coefficient;
        }
        for term in &reaction.rhs {
            let index = *species_ids.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` species `{}` is not in kinetics.species",
                    reaction.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) += term.coefficient;
        }
        let terms: Vec<(usize, f64)> = net
            .into_iter()
            .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
            .collect();
        if terms.is_empty() {
            return Err(format!(
                "kinetic reaction `{}` has no net stoichiometric terms",
                kinetic_reaction.id
            ));
        }
        let rate_law = match &kinetic_reaction.rate_law {
            KineticRateLawRecord::MassAction {
                orders,
                pre_exponential,
                activation_energy,
            } => {
                let mut model_orders = Vec::with_capacity(orders.len());
                let mut total_order = 0.0_f64;
                for term in orders {
                    let index = *species_ids.get(term.species.as_str()).ok_or_else(|| {
                        format!(
                            "rate law for `{}` references unknown species `{}`",
                            kinetic_reaction.id, term.species
                        )
                    })?;
                    model_orders.push((index, term.order));
                    total_order += term.order;
                }
                let total_order_u8 = if (total_order - 1.0).abs() <= 1.0e-9 {
                    1u8
                } else if (total_order - 2.0).abs() <= 1.0e-9 {
                    2u8
                } else {
                    return Err(format!(
                        "rate law for `{}` must have total order 1 or 2, got {total_order}",
                        kinetic_reaction.id
                    ));
                };
                let pre_exponential_si = pre_exponential.unit.to_si(pre_exponential.value);
                let activation_energy_j_per_mol =
                    activation_energy.unit.to_si(activation_energy.value);
                if !pre_exponential_si.is_finite() || pre_exponential_si <= 0.0 {
                    return Err(format!(
                        "rate law for `{}` has non-positive or non-finite pre-exponential factor",
                        kinetic_reaction.id
                    ));
                }
                if !activation_energy_j_per_mol.is_finite() || activation_energy_j_per_mol < 0.0 {
                    return Err(format!(
                        "rate law for `{}` has negative or non-finite activation energy",
                        kinetic_reaction.id
                    ));
                }
                let pre_range = valid_temperature_range(
                    &pre_exponential.temperature_range,
                    &format!("pre-exponential factor for `{}`", kinetic_reaction.id),
                )?;
                let activation_range = valid_temperature_range(
                    &activation_energy.temperature_range,
                    &format!("activation energy for `{}`", kinetic_reaction.id),
                )?;
                let min_k = pre_range.0.max(activation_range.0);
                let max_k = pre_range.1.min(activation_range.1);
                if min_k > max_k {
                    return Err(format!(
                        "rate law parameters for `{}` have no overlapping valid temperature range",
                        kinetic_reaction.id
                    ));
                }
                KineticRateLaw::MassAction {
                    orders: model_orders,
                    pre_exponential_si,
                    activation_energy_j_per_mol,
                    total_order: total_order_u8,
                    temperature_range: (min_k, max_k),
                }
            }
            KineticRateLawRecord::GeneralMassAction {
                orders,
                pre_exponential,
                activation_energy,
                temperature_exponent,
            } => {
                let mut model_orders = Vec::with_capacity(orders.len());
                let mut total_order = 0.0_f64;
                for term in orders {
                    let index = *species_ids.get(term.species.as_str()).ok_or_else(|| {
                        format!(
                            "rate law for `{}` references unknown species `{}`",
                            kinetic_reaction.id, term.species
                        )
                    })?;
                    if !term.order.is_finite() || term.order <= 0.0 {
                        return Err(format!(
                            "general rate law for `{}` requires finite positive orders",
                            kinetic_reaction.id
                        ));
                    }
                    model_orders.push((index, term.order));
                    total_order += term.order;
                }
                if !((total_order - 1.0).abs() <= 1.0e-9 || (total_order - 2.0).abs() <= 1.0e-9) {
                    return Err(format!(
                        "schema GeneralMassAction for `{}` requires total order 1 or 2 matching available units, got {total_order}",
                        kinetic_reaction.id
                    ));
                }
                let pre_exponential_si = pre_exponential.unit.to_si(pre_exponential.value);
                let activation_energy_j_per_mol =
                    activation_energy.unit.to_si(activation_energy.value);
                let temperature_exponent_value =
                    temperature_exponent.unit.to_si(temperature_exponent.value);
                if !pre_exponential_si.is_finite() || pre_exponential_si <= 0.0 {
                    return Err(format!(
                        "rate law for `{}` has non-positive or non-finite pre-exponential factor",
                        kinetic_reaction.id
                    ));
                }
                if !activation_energy_j_per_mol.is_finite() || activation_energy_j_per_mol < 0.0 {
                    return Err(format!(
                        "rate law for `{}` has negative or non-finite activation energy",
                        kinetic_reaction.id
                    ));
                }
                if !temperature_exponent_value.is_finite() {
                    return Err(format!(
                        "rate law for `{}` has non-finite temperature exponent",
                        kinetic_reaction.id
                    ));
                }
                let pre_range = valid_temperature_range(
                    &pre_exponential.temperature_range,
                    &format!("pre-exponential factor for `{}`", kinetic_reaction.id),
                )?;
                let activation_range = valid_temperature_range(
                    &activation_energy.temperature_range,
                    &format!("activation energy for `{}`", kinetic_reaction.id),
                )?;
                let exponent_range = valid_temperature_range(
                    &temperature_exponent.temperature_range,
                    &format!("temperature exponent for `{}`", kinetic_reaction.id),
                )?;
                let min_k = pre_range.0.max(activation_range.0).max(exponent_range.0);
                let max_k = pre_range.1.min(activation_range.1).min(exponent_range.1);
                if min_k > max_k {
                    return Err(format!(
                        "rate law parameters for `{}` have no overlapping valid temperature range",
                        kinetic_reaction.id
                    ));
                }
                KineticRateLaw::GeneralMassAction {
                    orders: model_orders,
                    pre_exponential_si,
                    activation_energy_j_per_mol,
                    temperature_exponent: temperature_exponent_value,
                    temperature_range: (min_k, max_k),
                }
            }
        };
        let accuracy =
            kinetic_reaction
                .accuracy
                .to_core()
                .weakest(match &kinetic_reaction.rate_law {
                    KineticRateLawRecord::MassAction {
                        pre_exponential,
                        activation_energy,
                        ..
                    } => pre_exponential
                        .accuracy
                        .to_core()
                        .weakest(activation_energy.accuracy.to_core()),
                    KineticRateLawRecord::GeneralMassAction {
                        pre_exponential,
                        activation_energy,
                        temperature_exponent,
                        ..
                    } => pre_exponential
                        .accuracy
                        .to_core()
                        .weakest(activation_energy.accuracy.to_core())
                        .weakest(temperature_exponent.accuracy.to_core()),
                });
        model_accuracy = model_accuracy.weakest(accuracy);
        model_reactions.push(KineticReaction {
            id: kinetic_reaction.id.clone(),
            reaction_id: reaction.id.clone(),
            terms,
            rate_law,
            source: kinetic_reaction.source.clone(),
            accuracy,
        });
    }

    let model = KineticsModel {
        id: kinetics.id.clone(),
        name: kinetics.name.clone(),
        species: model_species,
        reactions: model_reactions,
        accuracy: model_accuracy,
        note: kinetics.note.clone(),
    };
    let sources = pack
        .sources
        .iter()
        .map(|source| KineticsSourceSummary {
            id: source.id.clone(),
            title: source.title.clone(),
            version: source.version.clone(),
            licence: source.licence.clone(),
            attribution: source.attribution.clone(),
        })
        .collect();
    Ok(PreparedKinetics {
        model,
        pack_id: pack.pack.id.clone(),
        pack_name: pack.pack.name.clone(),
        pack_version: pack.pack.version.clone(),
        pack_licence: pack.pack.licence.clone(),
        kinetics_id: kinetics.id.clone(),
        sources,
    })
}
