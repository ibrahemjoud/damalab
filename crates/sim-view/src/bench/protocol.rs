//! Serializable engine requests and results shared by native and Web workers.

use serde::{Deserialize, Serialize};

/// One neutral reagent amount sent to the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReagentAddition {
    /// Neutral reagent formula.
    pub formula: String,
    /// Amount in moles.
    pub amount_mol: f64,
}

/// One gas component amount in the fixed headspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GasAmount {
    /// Gas component id (for example `co2_gas`).
    pub gas_id: String,
    /// Amount in moles.
    pub amount_mol: f64,
}

/// Cumulative physical input for one equilibrium calculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineInput {
    /// Solvent water mass in kilograms.
    pub water_mass_kg: f64,
    /// Neutral reagent additions with cumulative amounts in moles.
    pub additions: Vec<ReagentAddition>,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal.
    pub pressure_pa: f64,
    /// Fixed gas headspace volume in cubic metres (zero = no headspace).
    #[serde(default)]
    pub gas_volume_m3: f64,
    /// Initial gas-phase amounts in the headspace.
    #[serde(default)]
    pub initial_gases: Vec<GasAmount>,
}

/// Request sent to the solver worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineJob {
    /// Monotonic request sequence number.
    pub seq: u64,
    /// Only the embedded game pack is currently accepted by the worker.
    pub pack_key: String,
    /// Complete cumulative solver input.
    pub input: EngineInput,
    /// Also run engine acceptance checks for all shelf bottles (bootstrap).
    #[serde(default)]
    pub check_bottles: bool,
}

/// Worker response wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineReply {
    /// Request sequence number.
    pub seq: u64,
    /// Scientific outcome or an explicit engine refusal/failure.
    pub result: Result<EngineScience, String>,
    /// Wall-clock worker solve time in milliseconds, when measured.
    pub solve_ms: Option<f64>,
    /// Bottle acceptance checks when requested by the bootstrap job.
    #[serde(default)]
    pub bottle_checks: Vec<(String, Result<(), String>)>,
    /// Solid-jar acceptance checks when requested by the bootstrap job.
    #[serde(default)]
    pub solid_checks: Vec<(String, Result<(), String>)>,
}

/// One data source used by the active model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceDto {
    /// Source identifier.
    pub id: String,
    /// Human title.
    pub title: String,
    /// Source version.
    pub version: String,
    /// Licence string.
    pub licence: String,
    /// Required attribution.
    pub attribution: String,
}

/// One aqueous species result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeciesDto {
    /// Species identifier.
    pub id: String,
    /// Human name.
    pub name: String,
    /// Charge in elementary-charge units.
    pub charge: i32,
    /// Molality in mol/kg water.
    pub molality_mol_per_kg: f64,
    /// Activity coefficient.
    pub activity_coefficient: f64,
    /// Activity.
    pub activity: f64,
    /// Amount in moles in solution.
    pub amount_mol: f64,
}

/// One solid phase result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseDto {
    /// Phase identifier.
    pub id: String,
    /// Human name.
    pub name: String,
    /// Formula.
    pub formula: String,
    /// Initial amount in moles.
    pub initial_amount_mol: f64,
    /// Equilibrium amount in moles.
    pub final_amount_mol: f64,
    /// Net change in moles.
    pub change_mol: f64,
    /// Saturation index, when defined.
    pub saturation_index: Option<f64>,
}

/// One gas component result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GasComponentDto {
    /// Gas identifier.
    pub id: String,
    /// Human name.
    pub name: String,
    /// Formula.
    pub formula: String,
    /// Initial amount in moles.
    pub initial_amount_mol: f64,
    /// Equilibrium amount in moles.
    pub final_amount_mol: f64,
    /// Equilibrium partial pressure in pascal.
    pub partial_pressure_pa: f64,
}

/// Fixed-volume gas phase result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GasPhaseDto {
    /// Headspace volume in cubic metres.
    pub volume_m3: f64,
    /// Total pressure in pascal.
    pub total_pressure_pa: f64,
    /// Components.
    pub components: Vec<GasComponentDto>,
}

/// Reaction heat result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeatDto {
    /// Enthalpy change in joules.
    pub delta_h_j: f64,
    /// Heat released at constant temperature in joules.
    pub heat_released_isothermal_j: f64,
    /// Estimated final temperature in kelvin, when available.
    pub estimated_final_temperature_k: Option<f64>,
    /// Heat accuracy label.
    pub accuracy: String,
    /// Availability/assumption note.
    pub note: Option<String>,
    /// Enthalpy source note.
    pub enthalpy_source_note: Option<String>,
}

/// One element-balance residual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementBalanceDto {
    /// Element symbol.
    pub element: String,
    /// Input amount in moles.
    pub input_mol: f64,
    /// Calculated amount in moles.
    pub calculated_mol: f64,
    /// Signed residual in moles.
    pub residual_mol: f64,
    /// Relative residual.
    pub relative_residual: f64,
}

/// Solver convergence and conservation diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResidualsDto {
    /// Whether all solver tolerances were met.
    pub converged: bool,
    /// Maximum aqueous mass-action residual in log10 units.
    pub max_mass_action_log10_residual: f64,
    /// Maximum phase equilibrium residual in log10 units.
    pub max_phase_equilibrium_log10_residual: f64,
    /// Maximum gas equilibrium residual in log10 units.
    pub max_gas_equilibrium_log10_residual: f64,
    /// Maximum relative element-balance residual.
    pub max_element_relative_residual: f64,
    /// Charge-balance residual in moles of elementary charge.
    pub charge_balance_mol: f64,
    /// Relative charge residual.
    pub charge_relative_residual: f64,
    /// Per-element balances.
    pub element_balances: Vec<ElementBalanceDto>,
}

/// Complete solver result needed by the game scene, inspector and science view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineScience {
    /// Data pack id.
    pub pack_id: String,
    /// Data pack name.
    pub pack_name: String,
    /// Data pack version.
    pub pack_version: String,
    /// Data pack licence.
    pub pack_licence: String,
    /// Source summaries.
    pub sources: Vec<SourceDto>,
    /// Solver input water mass in kilograms.
    pub water_mass_kg: f64,
    /// Solver input temperature in kelvin.
    pub temperature_k: f64,
    /// Solver input pressure in pascal.
    pub pressure_pa: f64,
    /// Computed pH.
    pub ph: Option<f64>,
    /// Result-level accuracy label.
    pub accuracy: String,
    /// Ionic strength in mol/kg.
    pub ionic_strength_mol_per_kg: f64,
    /// Water activity.
    pub water_activity: f64,
    /// Solvent amount in moles.
    pub solvent_amount_mol: f64,
    /// Active aqueous species.
    pub species: Vec<SpeciesDto>,
    /// All declared solid phases.
    pub phases: Vec<PhaseDto>,
    /// Gas phase, when present.
    pub gas_phase: Option<GasPhaseDto>,
    /// Reaction heat, when available.
    pub heat: Option<HeatDto>,
    /// Why heat is unavailable.
    pub heat_unavailable_reason: Option<String>,
    /// Species excluded because an element total is zero.
    pub excluded_species: Vec<String>,
    /// Relative Gibbs energy.
    pub gibbs_energy_over_rt: f64,
    /// Newton iterations.
    pub iterations: usize,
    /// Active-set iterations.
    pub active_set_iterations: usize,
    /// Solver method name.
    pub method: String,
    /// Activity model name.
    pub activity_model: String,
    /// Standard-state convention note.
    pub standard_state_note: String,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Convergence and conservation diagnostics.
    pub residuals: ResidualsDto,
    /// Intersection of declared model temperature ranges, when non-empty.
    pub valid_temperature_range_k: Option<(f64, f64)>,
}

impl EngineScience {
    /// Total solid amount in moles.
    #[must_use]
    pub fn total_solid_mol(&self) -> f64 {
        self.phases.iter().map(|phase| phase.final_amount_mol).sum()
    }

    /// Total gas amount in moles.
    #[must_use]
    pub fn total_gas_mol(&self) -> f64 {
        self.gas_phase.as_ref().map_or(0.0, |gas| {
            gas.components.iter().map(|c| c.final_amount_mol).sum()
        })
    }
}

/// Engine constants shared by native and worker code.
pub const SUPPORTED_PROTOCOL_VERSION: u32 = 1;
