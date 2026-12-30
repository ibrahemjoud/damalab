//! Equilibrium scenario files and report formatting for the CLI.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sim_core::equilibrium::{EquilibriumSolution, HeatMode, solve_equilibrium};
use sim_data::{
    ActivityModelRecord, DataPack, build_aqueous_input_for_pack, prepare_equilibrium_pack,
};

/// Equilibrium scenario schema version.
pub const EQUILIBRIUM_SCENARIO_SCHEMA_VERSION: u32 = 1;

/// Aqueous equilibrium scenario: 1 bar, water plus neutral reagent additions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumScenario {
    /// Schema version; must equal [`EQUILIBRIUM_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal (M3 supports 1 bar only).
    pub pressure_pa: f64,
    /// Mass of water solvent in kilograms.
    pub water_mass_kg: f64,
    /// Neutral reagent additions to the water.
    #[serde(default)]
    pub additions: Vec<ReagentAddition>,
    /// Optional initial solid-phase amounts (may dissolve or precipitate).
    #[serde(default)]
    pub initial_solids: Vec<InitialSolid>,
    /// Optional fixed-volume ideal-gas headspace.
    #[serde(default)]
    pub gas_phase: Option<GasPhaseScenario>,
    /// Optional heat-exchange settings (default isothermal).
    #[serde(default)]
    pub heat: Option<HeatScenario>,
}

/// Fixed-volume gas phase specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GasPhaseScenario {
    /// Headspace volume in cubic metres.
    pub volume_m3: f64,
    /// Initial gas component amounts in moles.
    #[serde(default)]
    pub initial: Vec<InitialGas>,
}

/// One initial gas component amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialGas {
    /// Gas component identifier from the curated data pack.
    pub gas: String,
    /// Initial amount in moles.
    pub amount_mol: f64,
}

/// Heat-exchange mode name in scenario files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeatModeScenario {
    /// Constant-temperature calculation (default).
    Isothermal,
    /// Adiabatic temperature estimate.
    Adiabatic,
    /// Lumped heat loss to a room over a duration.
    Lossy,
}

fn default_heat_mode() -> HeatModeScenario {
    HeatModeScenario::Isothermal
}

/// Optional heat-calculation settings for a scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatScenario {
    /// Heat mode: `isothermal`, `adiabatic`, or `lossy`.
    #[serde(default = "default_heat_mode")]
    pub mode: HeatModeScenario,
    /// Room temperature in kelvin (required for `lossy`).
    #[serde(default)]
    pub room_temperature_k: Option<f64>,
    /// Lumped heat-loss coefficient in W/K (required for `lossy`).
    #[serde(default)]
    pub heat_loss_coefficient_w_per_k: Option<f64>,
    /// Duration of heat loss in seconds (required for `lossy`).
    #[serde(default)]
    pub duration_s: Option<f64>,
}

/// One neutral reagent addition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReagentAddition {
    /// Neutral chemical formula (for example `HCl`).
    pub formula: String,
    /// Amount added in moles.
    pub amount_mol: f64,
}

/// One initial solid-phase amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialSolid {
    /// Phase identifier from the curated data pack.
    pub phase: String,
    /// Initial amount in moles.
    pub amount_mol: f64,
}

/// Parse an equilibrium scenario from TOML text.
pub fn parse_equilibrium_scenario_toml(input: &str) -> Result<EquilibriumScenario, String> {
    toml::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

/// Parse an equilibrium scenario from JSON text.
pub fn parse_equilibrium_scenario_json(input: &str) -> Result<EquilibriumScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

fn scenario_additions(scenario: &EquilibriumScenario) -> Result<Vec<(String, f64)>, String> {
    let mut additions = Vec::with_capacity(scenario.additions.len());
    for (index, addition) in scenario.additions.iter().enumerate() {
        if !addition.amount_mol.is_finite() || addition.amount_mol < 0.0 {
            return Err(format!(
                "additions[{index}].amount_mol must be finite and non-negative"
            ));
        }
        additions.push((addition.formula.clone(), addition.amount_mol));
    }
    Ok(additions)
}

fn scenario_initial_solids(scenario: &EquilibriumScenario) -> Result<Vec<(String, f64)>, String> {
    let mut solids = Vec::with_capacity(scenario.initial_solids.len());
    for (index, solid) in scenario.initial_solids.iter().enumerate() {
        if !solid.amount_mol.is_finite() || solid.amount_mol < 0.0 {
            return Err(format!(
                "initial_solids[{index}].amount_mol must be finite and non-negative"
            ));
        }
        solids.push((solid.phase.clone(), solid.amount_mol));
    }
    Ok(solids)
}

fn scenario_heat_mode(scenario: &EquilibriumScenario) -> Result<HeatMode, String> {
    let Some(heat) = &scenario.heat else {
        return Ok(HeatMode::Isothermal);
    };
    match heat.mode {
        HeatModeScenario::Isothermal => {
            if heat.room_temperature_k.is_some()
                || heat.heat_loss_coefficient_w_per_k.is_some()
                || heat.duration_s.is_some()
            {
                return Err(
                    "heat.room_temperature_k, heat_loss_coefficient_w_per_k, and duration_s require mode = \"lossy\""
                        .to_owned(),
                );
            }
            Ok(HeatMode::Isothermal)
        }
        HeatModeScenario::Adiabatic => {
            if heat.room_temperature_k.is_some()
                || heat.heat_loss_coefficient_w_per_k.is_some()
                || heat.duration_s.is_some()
            {
                return Err(
                    "heat.room_temperature_k, heat_loss_coefficient_w_per_k, and duration_s require mode = \"lossy\""
                        .to_owned(),
                );
            }
            Ok(HeatMode::Adiabatic)
        }
        HeatModeScenario::Lossy => {
            let room_temperature_k = heat.room_temperature_k.ok_or_else(|| {
                "heat.room_temperature_k is required when heat.mode = \"lossy\"".to_owned()
            })?;
            let heat_loss_coefficient_w_per_k =
                heat.heat_loss_coefficient_w_per_k.ok_or_else(|| {
                    "heat.heat_loss_coefficient_w_per_k is required when heat.mode = \"lossy\""
                        .to_owned()
                })?;
            let duration_s = heat.duration_s.ok_or_else(|| {
                "heat.duration_s is required when heat.mode = \"lossy\"".to_owned()
            })?;
            Ok(HeatMode::HeatLoss {
                room_temperature_k,
                heat_loss_coefficient_w_per_k,
                duration_s,
            })
        }
    }
}

/// Run an equilibrium scenario against a curated data pack.
pub fn run_equilibrium_scenario(
    scenario: &EquilibriumScenario,
    pack: &DataPack,
) -> Result<EquilibriumSolution, String> {
    if scenario.schema_version != EQUILIBRIUM_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported equilibrium scenario schema version {}; expected {}",
            scenario.schema_version, EQUILIBRIUM_SCENARIO_SCHEMA_VERSION
        ));
    }
    let prepared = prepare_equilibrium_pack(pack)?;
    let additions = scenario_additions(scenario)?;
    let initial_solids = scenario_initial_solids(scenario)?;
    let (gas_volume_m3, initial_gases) = if let Some(gas) = &scenario.gas_phase {
        let mut gases = Vec::with_capacity(gas.initial.len());
        for (index, entry) in gas.initial.iter().enumerate() {
            if !entry.amount_mol.is_finite() || entry.amount_mol < 0.0 {
                return Err(format!(
                    "gas_phase.initial[{index}].amount_mol must be finite and non-negative"
                ));
            }
            gases.push((entry.gas.clone(), entry.amount_mol));
        }
        (gas.volume_m3, gases)
    } else {
        (0.0, Vec::new())
    };
    let mut input = build_aqueous_input_for_pack(
        pack,
        scenario.temperature_k,
        scenario.pressure_pa,
        scenario.water_mass_kg,
        &additions,
        &initial_solids,
        gas_volume_m3,
        &initial_gases,
    )?;
    input.heat_mode = scenario_heat_mode(scenario)?;
    solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input)
        .map_err(|error| format!("equilibrium calculation failed: {error}"))
}
fn format_temperature_range(range: &sim_data::TemperatureRange) -> String {
    match range {
        sim_data::TemperatureRange::Valid { min_k, max_k } => {
            format!("[{min_k:.2}, {max_k:.2}] K")
        }
        sim_data::TemperatureRange::NotApplicable { reason } => {
            format!("not applicable ({reason})")
        }
    }
}

/// Format a human-readable equilibrium report.
#[must_use]
pub fn format_equilibrium_report(
    pack: &DataPack,
    scenario_path: &str,
    scenario: &EquilibriumScenario,
    solution: &EquilibriumSolution,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab equilibrium report");
    let _ = writeln!(out, "scenario: {scenario_path}");
    let _ = writeln!(
        out,
        "data pack: {} ({}) v{} | licence {} | schema v{}",
        pack.pack.id, pack.pack.name, pack.pack.version, pack.pack.licence, pack.schema_version
    );
    let _ = writeln!(out, "sources:");
    for source in &pack.sources {
        let _ = writeln!(
            out,
            "  - {} | {} | {} | licence {}",
            source.id, source.title, source.version, source.licence
        );
        let _ = writeln!(out, "    attribution: {}", source.attribution);
    }
    let _ = writeln!(out, "accuracy label: {}", solution.accuracy.as_str());
    let _ = writeln!(
        out,
        "status: {}",
        sim_core::status::SimulationOutcome::simulation_status(solution)
    );
    let _ = writeln!(out, "method: {}", solution.method);
    let _ = writeln!(out, "activity model: {}", solution.activity_model);
    if let Some(equilibrium) = &pack.equilibrium {
        match &equilibrium.activity_model {
            ActivityModelRecord::Davies {
                water_properties,
                temperature_range,
                accuracy,
                ionic_strength_warning_threshold,
                ..
            } => {
                let a_reference = match sim_core::water::debye_huckel_a(298.15) {
                    Ok(value) => format!("{value:.6}"),
                    Err(error) => format!("unavailable ({error})"),
                };
                let _ = writeln!(
                    out,
                    "  Davies A(T) from {} [{}] | A(298.15 K) = {a_reference} | warning threshold = {} {} | accuracy {}",
                    water_properties.label(),
                    format_temperature_range(temperature_range),
                    ionic_strength_warning_threshold.value,
                    ionic_strength_warning_threshold.unit.symbol(),
                    accuracy.as_str()
                );
            }
            ActivityModelRecord::Pitzer { model } => {
                let a_phi_reference = match sim_core::water::pitzer_a_phi(298.15) {
                    Ok(value) => format!("{value:.6}"),
                    Err(error) => format!("unavailable ({error})"),
                };
                let single_value_parameters = model
                    .parameters
                    .iter()
                    .filter(|parameter| parameter.values.len() == 1)
                    .count();
                let _ = writeln!(
                    out,
                    "  Pitzer A_phi(T) from {} | A_phi(298.15 K) = {a_phi_reference} | b = {} {} | {} parameter records ({} single-value 298.15 K only) | range {} | accuracy {}",
                    model.water_properties.label(),
                    model.b.value,
                    model.b.unit.symbol(),
                    model.parameters.len(),
                    single_value_parameters,
                    format_temperature_range(&model.temperature_range),
                    model.accuracy.as_str()
                );
            }
        }
    }
    let _ = writeln!(out, "standard state: {}", solution.standard_state_note);
    let _ = writeln!(
        out,
        "assumptions: ideal mole-fraction water activity; pure solid phases use unit activity; ideal gas in a fixed-volume headspace with f = p/(1 bar), no Peng-Robinson nonideality and no water vapour; redox is equilibrium-only with no kinetic rate laws (timing Unknown); heat is calculated from sourced enthalpies and solvent heat capacity when complete, with explicit mode below"
    );
    let _ = writeln!(
        out,
        "timing: Unknown (equilibrium state only; no time or kinetics modelled in the current stage)"
    );

    let _ = writeln!(out, "inputs:");
    let _ = writeln!(
        out,
        "  T = {} K | P = {} Pa | water mass = {} kg",
        scenario.temperature_k, scenario.pressure_pa, scenario.water_mass_kg
    );
    if scenario.additions.is_empty() {
        let _ = writeln!(out, "  additions: none (pure water)");
    } else {
        for addition in &scenario.additions {
            let _ = writeln!(
                out,
                "  addition: {} = {} mol",
                addition.formula, addition.amount_mol
            );
        }
    }
    if !scenario.initial_solids.is_empty() {
        for solid in &scenario.initial_solids {
            let _ = writeln!(
                out,
                "  initial solid: {} = {} mol",
                solid.phase, solid.amount_mol
            );
        }
    }
    if let Some(gas) = &scenario.gas_phase {
        let _ = writeln!(out, "  gas headspace volume = {} m3", gas.volume_m3);
        for component in &gas.initial {
            let _ = writeln!(
                out,
                "  initial gas: {} = {} mol",
                component.gas, component.amount_mol
            );
        }
    }
    if let Some(heat) = &scenario.heat {
        let _ = writeln!(out, "  heat mode = {:?}", heat.mode);
    }

    if let Some(equilibrium) = &pack.equilibrium
        && !equilibrium.redox_couples.is_empty()
    {
        let _ = writeln!(out, "redox couples:");
        for couple in &equilibrium.redox_couples {
            let status = match couple.status {
                sim_data::RedoxCoupleStatus::Enabled => "enabled",
                sim_data::RedoxCoupleStatus::Disabled => "DISABLED",
            };
            let _ = writeln!(
                out,
                "  {} [{}] {} | elements: {} | reactions: {}",
                couple.id,
                status,
                couple.name,
                couple.elements.join(", "),
                if couple.reaction_ids.is_empty() {
                    "none".to_owned()
                } else {
                    couple.reaction_ids.join(", ")
                }
            );
            if let Some(note) = &couple.note {
                let _ = writeln!(out, "    note: {note}");
            }
        }
    }

    let _ = writeln!(out, "convergence:");
    let _ = writeln!(
        out,
        "  converged = {} | Newton iterations = {} | active-set changes = {}",
        solution.residuals.converged, solution.iterations, solution.active_set_iterations
    );
    let _ = writeln!(
        out,
        "  max mass-action residual = {:.3e} log10",
        solution.residuals.max_mass_action_log10_residual
    );
    let _ = writeln!(
        out,
        "  max element relative residual = {:.3e}",
        solution.residuals.max_element_relative_residual
    );
    let _ = writeln!(
        out,
        "  max present-phase residual = {:.3e} log10",
        solution.residuals.max_phase_equilibrium_log10_residual
    );
    let _ = writeln!(
        out,
        "  max gas residual = {:.3e} log10",
        solution.residuals.max_gas_equilibrium_log10_residual
    );
    let _ = writeln!(
        out,
        "  charge balance = {:.3e} mol elementary charge (relative {:.3e})",
        solution.residuals.charge_balance_mol, solution.residuals.charge_relative_residual
    );

    let _ = writeln!(out, "result:");
    match solution.ph {
        Some(ph) => {
            let _ = writeln!(out, "  pH = {ph:.4}  (pH = -log10 a_H+)");
        }
        None => {
            let _ = writeln!(out, "  pH = unavailable (no H+ species in model)");
        }
    }
    let _ = writeln!(
        out,
        "  ionic strength = {:.6e} mol/kg",
        solution.ionic_strength_mol_per_kg
    );
    let _ = writeln!(out, "  water activity = {:.9}", solution.water_activity);
    let _ = writeln!(
        out,
        "  solvent amount = {:.9} mol",
        solution.solvent_amount_mol
    );
    let _ = writeln!(
        out,
        "  relative Gibbs energy G/(RT) = {:.12} (standard-state gauge)",
        solution.gibbs_energy_over_rt
    );

    if solution.warnings.is_empty() {
        let _ = writeln!(out, "warnings: none");
    } else {
        let _ = writeln!(out, "warnings:");
        for warning in &solution.warnings {
            let _ = writeln!(out, "  - {warning}");
        }
    }

    let solvent_id = pack
        .equilibrium
        .as_ref()
        .map(|equilibrium| equilibrium.solvent_species.as_str());
    let _ = writeln!(out, "species:");
    let _ = writeln!(
        out,
        "  {:<8} {:>4} {:>14} {:>10} {:>14} {:>14}",
        "id", "z", "molality", "gamma", "activity", "amount/mol"
    );
    for species in &solution.species {
        let molality = if solvent_id == Some(species.id.as_str()) {
            "solvent".to_owned()
        } else {
            format!("{:.6e}", species.molality_mol_per_kg)
        };
        let _ = writeln!(
            out,
            "  {:<8} {:>4} {:>14} {:>10.6} {:>14.6e} {:>14.6e}",
            species.id,
            species.charge,
            molality,
            species.activity_coefficient,
            species.activity,
            species.amount_mol
        );
    }
    if !solution.excluded_species.is_empty() {
        let _ = writeln!(
            out,
            "excluded species (zero element total or numerically negligible): {}",
            solution.excluded_species.join(", ")
        );
    }

    if let Some(gas_phase) = &solution.gas_phase {
        let _ = writeln!(
            out,
            "gas phase: volume {} m3 | total pressure {:.6e} Pa",
            gas_phase.volume_m3, gas_phase.total_pressure_pa
        );
        let _ = writeln!(
            out,
            "  {:<12} {:>12} {:>12} {:>14} {:>12}",
            "id", "initial/mol", "final/mol", "partial/Pa", "f/1bar"
        );
        for component in &gas_phase.components {
            let _ = writeln!(
                out,
                "  {:<12} {:>12.6e} {:>12.6e} {:>14.6e} {:>12.6e}",
                component.id,
                component.initial_amount_mol,
                component.final_amount_mol,
                component.partial_pressure_pa,
                component.fugacity_bar
            );
        }
    }

    let _ = writeln!(out, "heat:");
    if let Some(heat) = &solution.heat {
        let mode = match &heat.mode {
            HeatMode::Isothermal => "isothermal".to_owned(),
            HeatMode::Adiabatic => "adiabatic".to_owned(),
            HeatMode::HeatLoss {
                room_temperature_k,
                heat_loss_coefficient_w_per_k,
                duration_s,
            } => format!(
                "lossy (room {room_temperature_k} K, coefficient {heat_loss_coefficient_w_per_k} W/K, duration {duration_s} s)"
            ),
        };
        let _ = writeln!(out, "  mode = {mode}");
        let _ = writeln!(
            out,
            "  system delta H = {:.6} J (final - initial) [{}]",
            heat.delta_h_j,
            heat.accuracy.as_str()
        );
        let _ = writeln!(
            out,
            "  heat released at constant T = {:.6} J (positive = exothermic) [{}]",
            heat.heat_released_isothermal_j,
            heat.accuracy.as_str()
        );
        match heat.heat_capacity_j_per_k {
            Some(capacity) => {
                let _ = writeln!(
                    out,
                    "  modelled heat capacity = {capacity:.6} J/K [{}]",
                    heat.accuracy.as_str()
                );
            }
            None => {
                let _ = writeln!(out, "  modelled heat capacity = unavailable");
            }
        }
        match heat.estimated_final_temperature_k {
            Some(temperature) => {
                let _ = writeln!(
                    out,
                    "  estimated final temperature = {temperature:.6} K [{}]",
                    heat.accuracy.as_str()
                );
            }
            None => {
                let _ = writeln!(out, "  estimated final temperature = unavailable");
            }
        }
        let _ = writeln!(out, "  heat accuracy = {}", heat.accuracy.as_str());
        if let Some(note) = &heat.note {
            let _ = writeln!(out, "  note: {note}");
        }
        let _ = writeln!(
            out,
            "  heat assumptions: constant reaction enthalpy and solvent-only heat capacity at 298.15 K; solute partial molar heat capacities not included; adiabatic/lossy estimates do not re-solve equilibrium at the shifted temperature"
        );
        if let Some(source_note) = &heat.enthalpy_source_note {
            let _ = writeln!(out, "  enthalpy sources: {source_note}");
        }
    } else {
        let reason = solution
            .heat_unavailable_reason
            .as_deref()
            .unwrap_or("thermochemical data are incomplete");
        let _ = writeln!(out, "  unavailable: {reason}");
    }

    if !solution.phases.is_empty() {
        let _ = writeln!(out, "solid phases:");
        let _ = writeln!(
            out,
            "  {:<16} {:<24} {:>12} {:>12} {:>12} {:>12}",
            "id", "name", "initial/mol", "final/mol", "change/mol", "SI"
        );
        for phase in &solution.phases {
            let si = phase
                .saturation_index
                .map(|value| format!("{value:+.4}"))
                .unwrap_or_else(|| "n/a".to_owned());
            let _ = writeln!(
                out,
                "  {:<16} {:<24} {:>12.6e} {:>12.6e} {:>12.6e} {:>12}",
                phase.id,
                phase.name,
                phase.initial_amount_mol,
                phase.final_amount_mol,
                phase.change_mol,
                si
            );
        }
    }

    let _ = writeln!(out, "element balances:");
    for (element, balance) in &solution.residuals.element_balances {
        let _ = writeln!(
            out,
            "  {element}: input {:.12e} mol | calculated {:.12e} mol | relative residual {:.3e}",
            balance.input_mol, balance.calculated_mol, balance.relative_residual
        );
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::BTreeMap;

    use super::*;
    use sim_core::AccuracyLabel as CoreAccuracyLabel;
    use sim_data::{
        AccuracyLabel, ActivityModelRecord, DataPack, EquilibriumLogKRecord, EquilibriumModel,
        EquilibriumValue, Log10KModelRecord, Origin, PackMetadata, Phase, ReactionRecord,
        ReferenceState, SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty,
        WaterActivityModelRecord, WaterPropertyModelRecord,
    };

    fn fixture_value(value: f64, unit: &str) -> EquilibriumValue {
        EquilibriumValue {
            value,
            unit: match unit {
                "1" => sim_data::Unit::Dimensionless,
                "kg/mol" => sim_data::Unit::KilogramPerMole,
                "mol/kg" => sim_data::Unit::MolPerKilogram,
                other => panic!("unsupported fixture unit {other}"),
            },
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: 298.15,
                max_k: 298.15,
            },
            source: "fixture".to_owned(),
            accuracy: AccuracyLabel::Unknown,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }
    }

    fn synthetic_weak_acid_pack() -> DataPack {
        let source = sim_data::Source {
            id: "fixture".to_owned(),
            title: "Synthetic weak-acid test fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-28".to_owned(),
            origin: Origin::SyntheticFixture,
            reference: "Synthetic test fixture; not scientific data.".to_owned(),
            attribution: "None required (synthetic test fixture).".to_owned(),
            upstream_version: None,
            dataset_id: None,
            url: None,
            notes: None,
        };
        let species = |id: &str, formula: &str, charge: i32| SpeciesRecord {
            id: id.to_owned(),
            name: format!("{id} (synthetic fixture)"),
            formula: formula.to_owned(),
            charge,
            phase: Phase::Aqueous,
            properties: BTreeMap::new(),
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
            structure: None,
        };
        let term = |id: &str, coefficient: f64| StoichiometricTerm {
            species: id.to_owned(),
            coefficient,
        };
        let reactions = vec![
            ReactionRecord {
                id: "water_autoprotolysis".to_owned(),
                name: None,
                lhs: vec![term("H2O", 1.0)],
                rhs: vec![term("H+", 1.0), term("OH-", 1.0)],
                source: "fixture".to_owned(),
                properties: BTreeMap::new(),
                note: None,
                metadata: None,
            },
            ReactionRecord {
                id: "weak_acid_dissociation".to_owned(),
                name: None,
                lhs: vec![term("HA", 1.0)],
                rhs: vec![term("H+", 1.0), term("A-", 1.0)],
                source: "fixture".to_owned(),
                properties: BTreeMap::new(),
                note: None,
                metadata: None,
            },
        ];
        let log_k = |reaction: &str, value: f64| EquilibriumLogKRecord {
            reaction: reaction.to_owned(),
            model: Log10KModelRecord::Constant { log10_k: value },
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: 298.15,
                max_k: 298.15,
            },
            source: "fixture".to_owned(),
            accuracy: AccuracyLabel::Unknown,
            source_line: None,
            note: Some("Synthetic test constant; not scientific data.".to_owned()),
            reaction_enthalpy: None,
        };
        DataPack {
            schema_version: sim_data::SUPPORTED_SCHEMA_VERSION,
            pack: PackMetadata {
                id: "synthetic-weak-acid-fixture".to_owned(),
                name: "Synthetic weak-acid fixture (not scientific data)".to_owned(),
                version: "0".to_owned(),
                licence: "CC0-1.0".to_owned(),
                description: Some(
                    "Synthetic test fixture for solver mechanics; not scientific data.".to_owned(),
                ),
                reference_state: ReferenceState {
                    temperature_k: sim_data::REFERENCE_TEMPERATURE_K,
                    pressure_pa: sim_data::REFERENCE_PRESSURE_PA,
                },
                origin: Origin::SyntheticFixture,
            },
            sources: vec![source],
            elements: Vec::new(),
            species: vec![
                species("H2O", "H2O", 0),
                species("H+", "H", 1),
                species("OH-", "OH", -1),
                species("HA", "CH2O2", 0),
                species("A-", "CHO2", -1),
            ],
            reactions,
            source_models: Vec::new(),
            transformations: Vec::new(),
            equilibrium: Some(EquilibriumModel {
                id: "synthetic-weak-acid-fixture".to_owned(),
                name: "Synthetic weak-acid fixture (not scientific data)".to_owned(),
                solvent_species: "H2O".to_owned(),
                solvent_molar_mass: fixture_value(0.018_016, "kg/mol"),
                basis_species: vec!["H2O".to_owned(), "H+".to_owned(), "HA".to_owned()],
                activity_model: ActivityModelRecord::Davies {
                    water_properties: WaterPropertyModelRecord::Iapws,
                    temperature_range: TemperatureRange::Valid {
                        min_k: 298.15,
                        max_k: 298.15,
                    },
                    accuracy: AccuracyLabel::Calculated,
                    ionic_strength_warning_threshold: fixture_value(0.5, "mol/kg"),
                    note: Some("Synthetic fixture only.".to_owned()),
                },
                water_activity_model: WaterActivityModelRecord::IdealMoleFraction,
                phases: Vec::new(),
                gases: Vec::new(),
                redox_couples: Vec::new(),
                solvent_heat_capacity: None,
                species_components: BTreeMap::new(),
                log_k_models: vec![
                    log_k("water_autoprotolysis", -14.0),
                    log_k("weak_acid_dissociation", -5.0),
                ],
                standard_state_note: "Synthetic fixture standard state; not scientific data."
                    .to_owned(),
                note: None,
            }),
            kinetics: None,
            gas_equilibrium: None,
            model_selection: None,
        }
    }

    #[test]
    fn synthetic_weak_acid_fixture_solves_with_conservation() {
        let pack = synthetic_weak_acid_pack();
        let scenario = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions: vec![ReagentAddition {
                formula: "CH2O2".to_owned(),
                amount_mol: 0.01,
            }],
        };
        let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
        let ph = solution.ph.unwrap();
        // Synthetic fixture with Ka = 1e-5 and C = 0.01 mol/kg: ideal
        // weak-acid estimate pH ~ 0.5*(5 - log10(0.01)) = 3.5.
        assert!((ph - 3.5).abs() < 0.06, "synthetic weak-acid pH = {ph}");
        assert!(solution.residuals.converged);
        assert_eq!(solution.accuracy, CoreAccuracyLabel::Unknown);
        assert!(
            solution
                .residuals
                .element_balances
                .get("C")
                .unwrap()
                .relative_residual
                < 1.0e-10
        );
        assert!(solution.residuals.charge_balance_mol.abs() < 1.0e-10);
        let water = solution
            .species
            .iter()
            .find(|item| item.id == "H2O")
            .unwrap();
        assert!(water.activity < 1.0 && water.activity > 0.999);
    }

    #[test]
    fn real_curated_pack_property_checks_conserve_elements_and_charge() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../data/generated/damalab-m3-aqueous-davies-25c/pack.json"),
        )
        .unwrap();
        let pack = sim_data::load_json(&text).unwrap();
        let amounts = [0.0, 1.0e-6, 1.0e-4, 1.0e-3, 1.0e-2, 0.1, 0.4];
        let mut previous_ph = f64::INFINITY;
        for amount in amounts {
            let scenario = EquilibriumScenario {
                schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
                temperature_k: 298.15,
                pressure_pa: 100_000.0,
                water_mass_kg: 1.0,
                initial_solids: Vec::new(),
                gas_phase: None,
                heat: None,
                additions: if amount > 0.0 {
                    vec![ReagentAddition {
                        formula: "HCl".to_owned(),
                        amount_mol: amount,
                    }]
                } else {
                    Vec::new()
                },
            };
            let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
            assert!(solution.residuals.converged);
            assert!(
                solution
                    .residuals
                    .element_balances
                    .values()
                    .all(|balance| balance.relative_residual < 1.0e-10)
            );
            assert!(
                solution.residuals.charge_balance_mol.abs() < 1.0e-10,
                "charge = {}",
                solution.residuals.charge_balance_mol
            );
            assert!(
                solution
                    .species
                    .iter()
                    .all(|item| item.amount_mol >= 0.0 && item.activity >= 0.0)
            );
            let ph = solution.ph.unwrap();
            assert!(ph < previous_ph, "pH did not decrease at HCl {amount}");
            previous_ph = ph;
            if amount <= 0.4 {
                assert!(solution.warnings.is_empty(), "warnings at {amount}");
            }
        }

        let scenario = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions: vec![ReagentAddition {
                formula: "HCl".to_owned(),
                amount_mol: 0.6,
            }],
        };
        let solution = run_equilibrium_scenario(&scenario, &pack).unwrap();
        assert!(solution.residuals.converged);
        assert!(
            solution.ionic_strength_mol_per_kg > 0.5,
            "I = {}",
            solution.ionic_strength_mol_per_kg
        );
        assert!(
            solution
                .warnings
                .iter()
                .any(|warning| warning.contains("warning threshold"))
        );

        // Equal HCl + NaOH additions neutralize to 0.001 mol/kg NaCl; check
        // that Na+ activates as a spectator, charge/elements balance, and pH
        // returns near neutral.
        let neutral = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions: vec![
                ReagentAddition {
                    formula: "HCl".to_owned(),
                    amount_mol: 0.001,
                },
                ReagentAddition {
                    formula: "NaOH".to_owned(),
                    amount_mol: 0.001,
                },
            ],
        };
        let solution = run_equilibrium_scenario(&neutral, &pack).unwrap();
        assert!(solution.residuals.converged);
        let ph = solution.ph.unwrap();
        assert!((ph - 7.0).abs() < 0.05, "neutralized pH = {ph}");
        assert_eq!(solution.accuracy, CoreAccuracyLabel::Calculated);
        let high_acid = run_equilibrium_scenario(
            &EquilibriumScenario {
                additions: vec![ReagentAddition {
                    formula: "HCl".to_owned(),
                    amount_mol: 0.6,
                }],
                ..neutral.clone()
            },
            &pack,
        )
        .unwrap();
        assert_eq!(high_acid.accuracy, CoreAccuracyLabel::Estimated);
        for (mol, expected) in [
            (0.45, CoreAccuracyLabel::Calculated),
            (0.5, CoreAccuracyLabel::Calculated),
            (0.6, CoreAccuracyLabel::Estimated),
        ] {
            let solution = run_equilibrium_scenario(
                &EquilibriumScenario {
                    additions: vec![ReagentAddition {
                        formula: "NaCl".to_owned(),
                        amount_mol: mol,
                    }],
                    ..neutral.clone()
                },
                &pack,
            )
            .unwrap();
            assert_eq!(
                solution.accuracy, expected,
                "NaCl {mol} mol/kg: I = {}",
                solution.ionic_strength_mol_per_kg
            );
        }
        assert_eq!(
            solution.excluded_species,
            vec!["CH3COOH".to_owned(), "CH3COO-".to_owned()]
        );
        assert!(
            solution
                .residuals
                .element_balances
                .get("Na")
                .unwrap()
                .relative_residual
                < 1.0e-10
        );
        assert!(solution.residuals.charge_balance_mol.abs() < 1.0e-10);

        // Pure NaOH (no chloride) activates only water/H+/OH-/Na+ species.
        let base = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions: vec![ReagentAddition {
                formula: "NaOH".to_owned(),
                amount_mol: 0.001,
            }],
        };
        let solution = run_equilibrium_scenario(&base, &pack).unwrap();
        let ph = solution.ph.unwrap();
        assert!((ph - 11.0).abs() <= 0.05, "0.001 m NaOH pH = {ph}");
        assert!(solution.residuals.converged);
        assert_eq!(
            solution.excluded_species,
            vec![
                "Cl-".to_owned(),
                "HCl".to_owned(),
                "CH3COOH".to_owned(),
                "CH3COO-".to_owned()
            ]
        );

        // Acetic acid 0.1 mol/kg: M3 acceptance check and carbon balance.
        let acetic = EquilibriumScenario {
            schema_version: EQUILIBRIUM_SCENARIO_SCHEMA_VERSION,
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            water_mass_kg: 1.0,
            initial_solids: Vec::new(),
            gas_phase: None,
            heat: None,
            additions: vec![ReagentAddition {
                formula: "CH3COOH".to_owned(),
                amount_mol: 0.1,
            }],
        };
        let solution = run_equilibrium_scenario(&acetic, &pack).unwrap();
        assert!(solution.residuals.converged);
        let ph = solution.ph.unwrap();
        assert!((ph - 2.88).abs() <= 0.05, "0.1 m acetic acid pH = {ph}");
        assert_eq!(
            solution.excluded_species,
            vec!["Cl-".to_owned(), "HCl".to_owned(), "Na+".to_owned()]
        );
        let carbon = solution.residuals.element_balances.get("C").unwrap();
        assert!((carbon.input_mol - 0.2).abs() < 1.0e-12);
        assert!(carbon.relative_residual < 1.0e-10);
        assert!(solution.residuals.charge_balance_mol.abs() < 1.0e-10);
    }
}
