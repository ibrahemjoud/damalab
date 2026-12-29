//! Conversion of schema v10+ gas/condensed packs into core solver models.

use std::collections::BTreeMap;

use sim_core::gas_equilibrium::{GasCondensedModel, GasCondensedSpecies, GasGibbsInterval};

use crate::schema::DataPack;

/// Prepare the ideal-gas/pure-condensed equilibrium model from a schema v10+
/// data pack.
pub fn prepare_gas_pack(pack: &DataPack) -> Result<GasCondensedModel, String> {
    let gas_model = pack
        .gas_equilibrium
        .as_ref()
        .ok_or_else(|| "data pack contains no gas_equilibrium model".to_owned())?;
    let mut species = Vec::with_capacity(gas_model.species.len());
    let mut accuracy = sim_core::AccuracyLabel::Measured;
    let mut has_gas_or_condensed = false;
    for record in &gas_model.species {
        if record.intervals.is_empty() {
            return Err(format!(
                "gas species `{}` has no thermodynamic intervals",
                record.id
            ));
        }
        if record.phase == crate::schema::Phase::Aqueous {
            return Err(format!(
                "gas model species `{}` must not have aqueous phase",
                record.id
            ));
        }
        let intervals: Vec<GasGibbsInterval> = record
            .intervals
            .iter()
            .map(|interval| GasGibbsInterval {
                temperature_low_k: interval.temperature_low_k,
                temperature_high_k: interval.temperature_high_k,
                coefficients: interval.coefficients.clone(),
            })
            .collect();
        accuracy = accuracy.weakest(record.accuracy.to_core());
        has_gas_or_condensed = true;
        species.push(GasCondensedSpecies {
            id: record.id.clone(),
            name: record.name.clone(),
            formula: record.formula.clone(),
            charge: record.charge,
            composition: record.composition.clone(),
            is_gas: record.phase == crate::schema::Phase::Gas,
            intervals,
            accuracy: record.accuracy.to_core(),
        });
    }
    if !has_gas_or_condensed {
        return Err("gas equilibrium model contains no species".to_owned());
    }
    GasCondensedModel::new(
        gas_model.id.clone(),
        gas_model.name.clone(),
        species,
        gas_model.standard_state_note.clone(),
        accuracy,
    )
    .map_err(|error| error.to_string())
}

/// Solve a gas/condensed model from a pack with given temperature, pressure
/// and element totals.
pub fn solve_gas_pack(
    pack: &DataPack,
    temperature_k: f64,
    pressure_pa: f64,
    element_totals_mol: &BTreeMap<String, f64>,
) -> Result<sim_core::gas_equilibrium::GasEquilibriumSolution, String> {
    let model = prepare_gas_pack(pack)?;
    model
        .solve(&sim_core::gas_equilibrium::GasEquilibriumInput {
            temperature_k,
            pressure_pa,
            element_totals_mol: element_totals_mol.clone(),
        })
        .map_err(|error| error.to_string())
}
