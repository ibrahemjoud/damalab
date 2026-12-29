//! Synchronous equilibrium evaluation used inside the solver worker and in
//! headless tests. No UI or graphics types are allowed here.

use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use sim_core::equilibrium::EquilibriumSolution;
use sim_data::{
    DataPack, PreparedEquilibrium, build_aqueous_input_for_pack, prepare_equilibrium_pack,
};

use super::data::{GAME_PACK_KEY, GameData};
use super::protocol::{
    ElementBalanceDto, EngineInput, EngineJob, EngineReply, EngineScience, GasComponentDto,
    GasPhaseDto, HeatDto, PhaseDto, ResidualsDto, SourceDto, SpeciesDto,
};

/// Loaded equilibrium pack and prepared model.
pub struct SolverEngine {
    pack: Arc<DataPack>,
    prepared: Box<PreparedEquilibrium>,
}

impl std::fmt::Debug for SolverEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SolverEngine")
            .field("pack", &self.prepared.pack_id)
            .finish()
    }
}

impl SolverEngine {
    /// Load the embedded curated game pack and prepare its solver model.
    pub fn load_embedded() -> Result<Self, String> {
        let descriptor = crate::packs::embedded_pack(GAME_PACK_KEY)
            .ok_or_else(|| format!("embedded game pack `{GAME_PACK_KEY}` not found"))?;
        let pack = crate::packs::load_embedded_pack(descriptor)
            .map_err(|error| format!("embedded game pack failed to load: {error}"))?;
        let prepared = prepare_equilibrium_pack(&pack)
            .map_err(|error| format!("embedded game pack failed to prepare: {error}"))?;
        Ok(Self {
            pack: Arc::new(pack),
            prepared: Box::new(prepared),
        })
    }

    /// Data-pack id.
    #[must_use]
    pub fn pack_id(&self) -> &str {
        &self.prepared.pack_id
    }

    /// Solve one complete input.
    pub fn solve(&self, input: &EngineInput) -> Result<EngineScience, String> {
        validate_input(input)?;
        let additions: Vec<(String, f64)> = input
            .additions
            .iter()
            .filter(|addition| addition.amount_mol > 0.0)
            .map(|addition| (addition.formula.clone(), addition.amount_mol))
            .collect();
        let initial_gases: Vec<(String, f64)> = input
            .initial_gases
            .iter()
            .filter(|gas| gas.amount_mol > 0.0)
            .map(|gas| (gas.gas_id.clone(), gas.amount_mol))
            .collect();
        let core_input = build_aqueous_input_for_pack(
            &self.pack,
            input.temperature_k,
            input.pressure_pa,
            input.water_mass_kg,
            &additions,
            &[],
            input.gas_volume_m3,
            &initial_gases,
        )
        .map_err(|error| format!("engine input rejected: {error}"))?;
        let solution = sim_core::equilibrium::solve_equilibrium(
            &self.prepared.model,
            self.prepared.activity.as_ref(),
            &core_input,
        )
        .map_err(|error| format!("equilibrium calculation failed: {error}"))?;
        Ok(self.science_from_solution(input, &solution))
    }

    /// Check every bottle recipe against the actual engine.
    ///
    /// A bottle is usable only if the engine accepts a small trial addition.
    /// The returned refusal is the engine's own error text.
    pub fn check_bottles(&self, data: &GameData) -> Vec<(String, Result<(), String>)> {
        data.bottles
            .iter()
            .map(|bottle| {
                let trial = EngineInput {
                    water_mass_kg: 1.0,
                    additions: vec![super::protocol::ReagentAddition {
                        formula: bottle.formula.clone(),
                        amount_mol: 1.0e-6,
                    }],
                    temperature_k: data.bench_temperature_k,
                    pressure_pa: data.bench_pressure_pa,
                    gas_volume_m3: 0.0,
                    initial_gases: Vec::new(),
                };
                let outcome = self.solve(&trial).map(|_| ());
                (bottle.id.clone(), outcome)
            })
            .collect()
    }

    /// Check every solid jar recipe against the actual engine.
    pub fn check_solids(&self, data: &GameData) -> Vec<(String, Result<(), String>)> {
        data.solids
            .iter()
            .map(|solid| {
                let trial = EngineInput {
                    water_mass_kg: 1.0,
                    additions: vec![super::protocol::ReagentAddition {
                        formula: solid.formula.clone(),
                        amount_mol: 1.0e-6,
                    }],
                    temperature_k: data.bench_temperature_k,
                    pressure_pa: data.bench_pressure_pa,
                    gas_volume_m3: 0.0,
                    initial_gases: Vec::new(),
                };
                let outcome = self.solve(&trial).map(|_| ());
                (solid.id.clone(), outcome)
            })
            .collect()
    }

    fn science_from_solution(
        &self,
        input: &EngineInput,
        solution: &EquilibriumSolution,
    ) -> EngineScience {
        let sources = self
            .prepared
            .sources
            .iter()
            .map(|source| SourceDto {
                id: source.id.clone(),
                title: source.title.clone(),
                version: source.version.clone(),
                licence: source.licence.clone(),
                attribution: source.attribution.clone(),
            })
            .collect();
        let species = solution
            .species
            .iter()
            .map(|species| SpeciesDto {
                id: species.id.clone(),
                name: species.name.clone(),
                charge: species.charge,
                molality_mol_per_kg: species.molality_mol_per_kg,
                activity_coefficient: species.activity_coefficient,
                activity: species.activity,
                amount_mol: species.amount_mol,
            })
            .collect();
        let phases = solution
            .phases
            .iter()
            .map(|phase| PhaseDto {
                id: phase.id.clone(),
                name: phase.name.clone(),
                formula: phase.formula.clone(),
                initial_amount_mol: phase.initial_amount_mol,
                final_amount_mol: phase.final_amount_mol,
                change_mol: phase.change_mol,
                saturation_index: phase.saturation_index,
            })
            .collect();
        let gas_phase = solution.gas_phase.as_ref().map(|gas| GasPhaseDto {
            volume_m3: gas.volume_m3,
            total_pressure_pa: gas.total_pressure_pa,
            components: gas
                .components
                .iter()
                .map(|component| GasComponentDto {
                    id: component.id.clone(),
                    name: component.name.clone(),
                    formula: component.formula.clone(),
                    initial_amount_mol: component.initial_amount_mol,
                    final_amount_mol: component.final_amount_mol,
                    partial_pressure_pa: component.partial_pressure_pa,
                })
                .collect(),
        });
        let heat = solution.heat.as_ref().map(|heat| HeatDto {
            delta_h_j: heat.delta_h_j,
            heat_released_isothermal_j: heat.heat_released_isothermal_j,
            estimated_final_temperature_k: heat.estimated_final_temperature_k,
            accuracy: heat.accuracy.as_str().to_owned(),
            note: heat.note.clone(),
            enthalpy_source_note: heat.enthalpy_source_note.clone(),
        });
        let residuals = ResidualsDto {
            converged: solution.residuals.converged,
            max_mass_action_log10_residual: solution.residuals.max_mass_action_log10_residual,
            max_phase_equilibrium_log10_residual: solution
                .residuals
                .max_phase_equilibrium_log10_residual,
            max_gas_equilibrium_log10_residual: solution
                .residuals
                .max_gas_equilibrium_log10_residual,
            max_element_relative_residual: solution.residuals.max_element_relative_residual,
            charge_balance_mol: solution.residuals.charge_balance_mol,
            charge_relative_residual: solution.residuals.charge_relative_residual,
            element_balances: solution
                .residuals
                .element_balances
                .iter()
                .map(|(element, balance)| ElementBalanceDto {
                    element: element.clone(),
                    input_mol: balance.input_mol,
                    calculated_mol: balance.calculated_mol,
                    residual_mol: balance.residual_mol,
                    relative_residual: balance.relative_residual,
                })
                .collect(),
        };
        EngineScience {
            pack_id: self.prepared.pack_id.clone(),
            pack_name: self.prepared.pack_name.clone(),
            pack_version: self.prepared.pack_version.clone(),
            pack_licence: self.prepared.pack_licence.clone(),
            sources,
            water_mass_kg: input.water_mass_kg,
            temperature_k: solution.temperature_k,
            pressure_pa: solution.pressure_pa,
            ph: solution.ph,
            accuracy: solution.accuracy.as_str().to_owned(),
            ionic_strength_mol_per_kg: solution.ionic_strength_mol_per_kg,
            water_activity: solution.water_activity,
            solvent_amount_mol: solution.solvent_amount_mol,
            species,
            phases,
            gas_phase,
            heat,
            heat_unavailable_reason: solution.heat_unavailable_reason.clone(),
            excluded_species: solution.excluded_species.clone(),
            gibbs_energy_over_rt: solution.gibbs_energy_over_rt,
            iterations: solution.iterations,
            active_set_iterations: solution.active_set_iterations,
            method: solution.method.to_owned(),
            activity_model: solution.activity_model.clone(),
            standard_state_note: solution.standard_state_note.clone(),
            warnings: solution.warnings.clone(),
            residuals,
            valid_temperature_range_k: valid_temperature_range(&self.prepared),
        }
    }
}

fn validate_input(input: &EngineInput) -> Result<(), String> {
    if !input.water_mass_kg.is_finite() || input.water_mass_kg <= 0.0 {
        return Err("engine input water mass must be finite and positive".to_owned());
    }
    if !input.temperature_k.is_finite() || input.temperature_k <= 0.0 {
        return Err("engine input temperature must be finite and positive".to_owned());
    }
    if !input.pressure_pa.is_finite() || input.pressure_pa <= 0.0 {
        return Err("engine input pressure must be finite and positive".to_owned());
    }
    if !input.gas_volume_m3.is_finite() || input.gas_volume_m3 < 0.0 {
        return Err("engine input gas volume must be finite and non-negative".to_owned());
    }
    for gas in &input.initial_gases {
        if gas.gas_id.trim().is_empty() {
            return Err("engine input contains an empty gas id".to_owned());
        }
        if !gas.amount_mol.is_finite() || gas.amount_mol < 0.0 {
            return Err(format!(
                "engine input gas `{}` has an invalid amount",
                gas.gas_id
            ));
        }
    }
    for addition in &input.additions {
        if addition.formula.trim().is_empty() {
            return Err("engine input contains an empty reagent formula".to_owned());
        }
        if !addition.amount_mol.is_finite() || addition.amount_mol < 0.0 {
            return Err(format!(
                "engine input reagent `{}` has an invalid amount",
                addition.formula
            ));
        }
    }
    Ok(())
}

fn valid_temperature_range(prepared: &PreparedEquilibrium) -> Option<(f64, f64)> {
    let mut lower = f64::NEG_INFINITY;
    let mut upper = f64::INFINITY;
    let mut constrain = |(min_k, max_k): (f64, f64)| {
        lower = lower.max(min_k);
        upper = upper.min(max_k);
    };
    constrain(prepared.activity.valid_temperature_range());
    for reaction in &prepared.model.reactions {
        constrain(reaction.temperature_range);
    }
    for phase in &prepared.model.phases {
        constrain(phase.temperature_range);
    }
    for gas in &prepared.model.gases {
        constrain(gas.temperature_range);
    }
    if lower.is_finite() && upper.is_finite() && lower <= upper {
        Some((lower, upper))
    } else {
        None
    }
}

/// Evaluate one job synchronously and wrap it with timing information.
pub fn run_job(engine: &SolverEngine, job: &EngineJob) -> EngineReply {
    if job.pack_key != GAME_PACK_KEY {
        return EngineReply {
            seq: job.seq,
            result: Err(format!(
                "worker has `{}` loaded; requested pack `{}` is unavailable",
                engine.pack_id(),
                job.pack_key
            )),
            solve_ms: None,
            bottle_checks: Vec::new(),
            solid_checks: Vec::new(),
        };
    }
    // `std::time::Instant` is not implemented on wasm32-unknown-unknown.
    // Native worker replies carry wall-clock solve time; the Web Worker
    // reply reports None instead of panicking on a clock that does not exist.
    #[cfg(not(target_arch = "wasm32"))]
    let started = Instant::now();
    let result = engine.solve(&job.input);
    #[cfg(not(target_arch = "wasm32"))]
    let solve_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
    #[cfg(target_arch = "wasm32")]
    let solve_ms = None;
    let (bottle_checks, solid_checks) = if job.check_bottles {
        match GameData::load_embedded() {
            Ok(data) => (engine.check_bottles(&data), engine.check_solids(&data)),
            Err(error) => (
                vec![("_data".to_owned(), Err(error.clone()))],
                vec![("_data".to_owned(), Err(error))],
            ),
        }
    } else {
        (Vec::new(), Vec::new())
    };
    EngineReply {
        seq: job.seq,
        result,
        solve_ms,
        bottle_checks,
        solid_checks,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::protocol::ReagentAddition;

    pub(crate) fn input(additions: &[(&str, f64)]) -> EngineInput {
        EngineInput {
            water_mass_kg: 0.1,
            additions: additions
                .iter()
                .map(|(formula, amount)| ReagentAddition {
                    formula: (*formula).to_owned(),
                    amount_mol: *amount,
                })
                .collect(),
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            gas_volume_m3: 0.0,
            initial_gases: Vec::new(),
        }
    }

    #[test]
    fn engine_accepts_supported_bottles_and_refuses_sulfur_with_its_reason() {
        let engine = SolverEngine::load_embedded().unwrap();
        let data = GameData::load_embedded().unwrap();
        let checks = engine.check_bottles(&data);
        for (id, outcome) in checks {
            if id == "h2so4_0_1" {
                let reason = outcome.unwrap_err();
                assert!(
                    reason.to_ascii_lowercase().contains('s')
                        && (reason.contains("unavailable")
                            || reason.contains("no model")
                            || reason.contains("missing")),
                    "unexpected sulfur refusal: {reason}"
                );
            } else {
                assert!(
                    outcome.is_ok(),
                    "bottle {id} was unexpectedly locked: {outcome:?}"
                );
            }
        }
    }

    #[test]
    fn neutralisation_engine_result_has_accuracy_and_residuals() {
        let engine = SolverEngine::load_embedded().unwrap();
        let science = engine
            .solve(&input(&[("HCl", 0.01), ("NaOH", 0.01)]))
            .unwrap();
        let ph = science.ph.unwrap();
        assert!((ph - 7.0).abs() < 0.1, "pH {ph}");
        assert!(!science.accuracy.is_empty());
        assert!(science.residuals.converged);
        assert_eq!(science.valid_temperature_range_k, Some((298.15, 298.15)));
    }

    #[test]
    fn heater_temperature_request_outside_curated_range_is_refused_by_engine() {
        let engine = SolverEngine::load_embedded().unwrap();
        let mut hot = input(&[]);
        hot.temperature_k = 303.15;
        let error = engine.solve(&hot).unwrap_err();
        assert!(
            error.contains("range") || error.contains("outside"),
            "{error}"
        );
        assert!(error.contains("298.15"), "{error}");
        let science = engine.solve(&input(&[])).unwrap();
        assert_eq!(science.valid_temperature_range_k, Some((298.15, 298.15)));
    }

    #[test]
    fn acid_and_base_titration_moves_ph_in_the_expected_direction() {
        let engine = SolverEngine::load_embedded().unwrap();
        let acid = engine.solve(&input(&[("HCl", 0.01)])).unwrap();
        let half = engine
            .solve(&input(&[("HCl", 0.01), ("NaOH", 0.005)]))
            .unwrap();
        let neutral = engine
            .solve(&input(&[("HCl", 0.01), ("NaOH", 0.01)]))
            .unwrap();
        let base = engine
            .solve(&input(&[("HCl", 0.01), ("NaOH", 0.0101)]))
            .unwrap();
        assert!(acid.ph.unwrap() < half.ph.unwrap());
        assert!(half.ph.unwrap() < neutral.ph.unwrap());
        assert!(neutral.ph.unwrap() < base.ph.unwrap());
    }
}
