//! Kinetics scenario files and report formatting for the CLI.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sim_core::kinetics::{KineticsInput, KineticsOptions, KineticsSolution, solve_kinetics};
use sim_data::{DataPack, Dimension, KineticRateLawRecord, Unit, prepare_kinetics_pack};

/// Kinetics scenario file schema version.
pub const KINETICS_SCENARIO_SCHEMA_VERSION: u32 = 1;

/// Isothermal constant-volume kinetics scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KineticsScenario {
    /// Schema version; must equal [`KINETICS_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Constant solution volume in cubic metres.
    pub volume_m3: f64,
    /// Initial species amounts in moles.
    #[serde(default)]
    pub initial: Vec<InitialKineticsSpecies>,
    /// Observation times.
    pub times: Vec<KineticsTime>,
}

/// One initial species amount for a kinetics scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialKineticsSpecies {
    /// Species identifier from the kinetics model.
    pub species: String,
    /// Initial amount in moles (non-negative finite).
    pub amount_mol: f64,
}

/// One observation time with a time unit symbol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KineticsTime {
    /// Numeric time value.
    pub value: f64,
    /// Time unit symbol (for example `s`, `min`, `h`, `d`, `yr`).
    pub unit: Unit,
}

/// Parse a kinetics scenario from TOML text.
pub fn parse_kinetics_scenario_toml(input: &str) -> Result<KineticsScenario, String> {
    toml::from_str(input).map_err(|error| format!("kinetics scenario parse error: {error}"))
}

/// Parse a kinetics scenario from JSON text.
pub fn parse_kinetics_scenario_json(input: &str) -> Result<KineticsScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("kinetics scenario parse error: {error}"))
}

/// Run an isothermal constant-volume kinetics scenario against a balanced
/// kinetic data pack.
pub fn run_kinetics_scenario(
    scenario: &KineticsScenario,
    pack: &DataPack,
) -> Result<KineticsSolution, String> {
    if scenario.schema_version != KINETICS_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported kinetics scenario schema version {}; expected {}",
            scenario.schema_version, KINETICS_SCENARIO_SCHEMA_VERSION
        ));
    }
    let prepared = prepare_kinetics_pack(pack)?;
    let mut initial = BTreeMap::new();
    for (index, entry) in scenario.initial.iter().enumerate() {
        if entry.species.trim().is_empty() {
            return Err(format!("initial[{index}].species must not be empty"));
        }
        if !entry.amount_mol.is_finite() || entry.amount_mol < 0.0 {
            return Err(format!(
                "initial[{index}].amount_mol must be finite and non-negative"
            ));
        }
        if initial
            .insert(entry.species.clone(), entry.amount_mol)
            .is_some()
        {
            return Err(format!(
                "duplicate initial species `{}` in kinetics scenario",
                entry.species
            ));
        }
    }
    let mut times = Vec::with_capacity(scenario.times.len());
    for (index, time) in scenario.times.iter().enumerate() {
        if time.unit.dimension() != Dimension::Time {
            return Err(format!(
                "times[{index}].unit `{}` is not a time unit",
                time.unit.symbol()
            ));
        }
        if !time.value.is_finite() || time.value < 0.0 {
            return Err(format!(
                "times[{index}].value must be finite and non-negative"
            ));
        }
        let seconds = time.unit.to_si(time.value);
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(format!(
                "invalid observation time in seconds derived from {} `{}`",
                time.value,
                time.unit.symbol()
            ));
        }
        times.push(seconds);
    }
    let input = KineticsInput {
        temperature_k: scenario.temperature_k,
        volume_m3: scenario.volume_m3,
        initial_amounts_mol: initial,
    };
    solve_kinetics(&prepared.model, &input, &times, &KineticsOptions::default())
        .map_err(|error| format!("kinetics calculation failed: {error}"))
}

fn format_rate_law(rate_law: &KineticRateLawRecord, species: &[String]) -> String {
    match rate_law {
        KineticRateLawRecord::MassAction {
            orders,
            pre_exponential,
            activation_energy,
        } => {
            let order_text = orders
                .iter()
                .map(|term| {
                    let name = species
                        .iter()
                        .find(|candidate| **candidate == term.species)
                        .map(String::as_str)
                        .unwrap_or(&term.species);
                    format!("{name}^{}", term.order)
                })
                .collect::<Vec<_>>()
                .join(" * ");
            format!(
                "r = k(T) * {order_text}; k(T) = A exp(-Ea/(R T)); A = {} {} (source {}, accuracy {}), Ea = {} {} (source {}, accuracy {})",
                pre_exponential.value,
                pre_exponential.unit.symbol(),
                pre_exponential.source,
                pre_exponential.accuracy.as_str(),
                activation_energy.value,
                activation_energy.unit.symbol(),
                activation_energy.source,
                activation_energy.accuracy.as_str()
            )
        }
        KineticRateLawRecord::GeneralMassAction {
            orders,
            pre_exponential,
            activation_energy,
            temperature_exponent,
        } => {
            let order_text = orders
                .iter()
                .map(|term| {
                    let name = species
                        .iter()
                        .find(|candidate| **candidate == term.species)
                        .map(String::as_str)
                        .unwrap_or(&term.species);
                    format!("{name}^{}", term.order)
                })
                .collect::<Vec<_>>()
                .join(" * ");
            format!(
                "r = k(T) * {order_text}; k(T) = A T^b exp(-Ea/(R T)); A = {} {} (source {}, accuracy {}), b = {} {} (source {}, accuracy {}), Ea = {} {} (source {}, accuracy {})",
                pre_exponential.value,
                pre_exponential.unit.symbol(),
                pre_exponential.source,
                pre_exponential.accuracy.as_str(),
                temperature_exponent.value,
                temperature_exponent.unit.symbol(),
                temperature_exponent.source,
                temperature_exponent.accuracy.as_str(),
                activation_energy.value,
                activation_energy.unit.symbol(),
                activation_energy.source,
                activation_energy.accuracy.as_str()
            )
        }
    }
}

/// Format a human-readable kinetics report.
#[must_use]
pub fn format_kinetics_report(
    pack: &DataPack,
    scenario_path: &str,
    scenario: &KineticsScenario,
    solution: &KineticsSolution,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab kinetics report");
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
    let _ = writeln!(
        out,
        "assumptions: isothermal constant-volume batch; mass-action rate laws with explicit integer orders 1 or 2 and Arrhenius k(T) = A exp(-Ea/(R T)); concentrations are amounts/volume in mol/m3; no activity-coefficient correction, equilibrium coupling, or heat/energy balance is modelled"
    );
    let _ = writeln!(
        out,
        "timing: Simulated for this kinetic model (observation times in seconds); equilibrium-only models without sourced rate laws report timing Unknown"
    );
    let _ = writeln!(out, "inputs:");
    let _ = writeln!(
        out,
        "  T = {} K | volume = {} m3 | requested observation times = {}",
        scenario.temperature_k,
        scenario.volume_m3,
        scenario.times.len()
    );
    if scenario.initial.is_empty() {
        let _ = writeln!(
            out,
            "  initial species: none (all model species start at zero)"
        );
    } else {
        for entry in &scenario.initial {
            let _ = writeln!(
                out,
                "  initial: {} = {} mol",
                entry.species, entry.amount_mol
            );
        }
    }
    if let Some(kinetics) = &pack.kinetics {
        let _ = writeln!(out, "kinetic model: {} ({})", kinetics.name, kinetics.id);
        let _ = writeln!(out, "kinetic reactions:");
        for reaction in &kinetics.reactions {
            let _ = writeln!(
                out,
                "  {} -> reaction `{}` | {}",
                reaction.id,
                reaction.reaction,
                format_rate_law(&reaction.rate_law, &kinetics.species)
            );
            if let Some(note) = &reaction.note {
                let _ = writeln!(out, "    note: {note}");
            }
        }
    }
    let _ = writeln!(out, "integration:");
    let _ = writeln!(
        out,
        "  accepted steps = {} | rejected steps = {} | max Newton iterations = {} | max scaled error estimate = {:.3e} | tolerances rtol = {:.1e}, atol = {:.1e} mol",
        solution.accepted_steps,
        solution.rejected_steps,
        solution.max_newton_iterations,
        solution.max_error_estimate,
        solution.relative_tolerance,
        solution.absolute_tolerance_mol
    );
    let _ = writeln!(out, "conservation:");
    let mut elements: Vec<&String> = solution
        .element_totals_initial_mol
        .keys()
        .chain(solution.element_totals_final_mol.keys())
        .collect();
    elements.sort();
    elements.dedup();
    for element in elements {
        let initial = solution
            .element_totals_initial_mol
            .get(element)
            .copied()
            .unwrap_or(0.0);
        let final_total = solution
            .element_totals_final_mol
            .get(element)
            .copied()
            .unwrap_or(0.0);
        let _ = writeln!(
            out,
            "  {element}: initial {initial:.12e} mol | final {final_total:.12e} mol"
        );
    }
    let _ = writeln!(
        out,
        "  max element relative residual = {:.3e} | charge balance final-initial = {:.3e} mol e",
        solution.max_element_relative_residual, solution.charge_balance_mol
    );
    if solution.warnings.is_empty() {
        let _ = writeln!(out, "warnings: none");
    } else {
        let _ = writeln!(out, "warnings:");
        for warning in &solution.warnings {
            let _ = writeln!(out, "  - {warning}");
        }
    }
    let _ = writeln!(out, "states:");
    for state in &solution.states {
        let _ = writeln!(out, "time_s: {:.6e}", state.time_s);
        let _ = writeln!(
            out,
            "  {:<14} {:>14} {:>18} {:>18}",
            "species", "amount/mol", "conc_mol/m3", "rate_mol/s"
        );
        for (index, id) in solution.species_ids.iter().enumerate() {
            let amount = state.amounts_mol[index];
            let _ = writeln!(
                out,
                "  {:<14} {:>14.6e} {:>18.6e} {:>18.6e}",
                id,
                amount,
                amount / solution.volume_m3,
                state.rates_mol_per_s[index]
            );
        }
    }
    out
}
