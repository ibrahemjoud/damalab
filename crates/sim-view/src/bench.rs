//! Interactive 2D full virtual lab bench (M6).
//!
//! One persistent vessel uses the combined M6 curated lab model: free-form
//! reagent dosing, acid/base, precipitation, CO2 gas/heat and Fe/O2 redox all
//! operate in the same beaker or flask. Guided recipes are optional shortcuts
//! loaded from the Experiments view; they never switch away from the lab model.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{
    Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};
use sim_core::equilibrium::{EquilibriumSolution, HeatMode};
use sim_data::{
    DataPack, EquilibriumSourceSummary, PreparedEquilibrium, build_aqueous_input_for_pack,
    prepare_equilibrium_pack,
};

use crate::inspector::{AccuracyInspector, InspectorEntry};
pub use crate::vessel::VesselKind;
use crate::vessel::{VesselScene, draw_vessel, illustrative_liquid_color};

/// Fixed validated equilibrium temperature for curated M3/M4/M6 packs.
pub const BENCH_TEMPERATURE_K: f64 = 298.15;
/// Fixed pressure condition (1 bar).
pub const BENCH_PRESSURE_PA: f64 = 100_000.0;

/// Optional guided recipe that can be loaded into the same full lab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LabExample {
    /// AgNO3 + NaCl -> AgCl(s) precipitation.
    SilverChloride,
    /// Acetic acid with NaOH additions.
    AceticAcidTitration,
    /// Fixed-volume CO2 gas headspace with optional heat estimate.
    CarbonDioxideGasHeat,
    /// FeCl2 with O2 headspace (Fe/O2 redox).
    IronOxygenRedox,
}

impl LabExample {
    /// All guided recipes in display order.
    pub const ALL: [Self; 4] = [
        Self::SilverChloride,
        Self::AceticAcidTitration,
        Self::CarbonDioxideGasHeat,
        Self::IronOxygenRedox,
    ];

    /// Short display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SilverChloride => "AgCl precipitation",
            Self::AceticAcidTitration => "Acetic acid + NaOH",
            Self::CarbonDioxideGasHeat => "CO2 gas + heat",
            Self::IronOxygenRedox => "FeCl2 + O2 redox",
        }
    }

    /// Recipe description.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::SilverChloride => {
                "Recipe: 0.001 mol AgNO3 + 0.001 mol NaCl in 1 kg water. Computed AgCl(s) appears as a white illustrative precipitate."
            }
            Self::AceticAcidTitration => {
                "Recipe: 0.1 mol CH3COOH in 1 kg water. Add NaOH doses to follow the pH history in the same lab."
            }
            Self::CarbonDioxideGasHeat => {
                "Recipe: pure water with 0.01 mol CO2 gas in a 1 L headspace. Try the adiabatic heat estimate (heat figures labelled estimated)."
            }
            Self::IronOxygenRedox => {
                "Recipe: 0.001 mol FeCl2 with 0.001 mol O2 gas in a 0.1 L headspace; Fe/O2 redox equilibrium (timing Unknown)."
            }
        }
    }
}

/// Reagent dosing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoseMode {
    /// Enter amount directly in moles.
    Amount,
    /// Enter concentration (mol/L) and delivered volume (mL).
    Concentration,
}

/// Heat mode choice for bench runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchHeatMode {
    /// Isothermal equilibrium at 298.15 K.
    Isothermal,
    /// Ask the M4 heat model for an adiabatic temperature estimate where data permit.
    Adiabatic,
}

impl BenchHeatMode {
    /// Label for selector.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Isothermal => "Fixed temperature",
            Self::Adiabatic => "Adiabatic estimate",
        }
    }
}

/// One reagent dose in the bench recipe.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchDose {
    /// Neutral reagent formula.
    pub formula: String,
    /// Amount in moles.
    pub amount_mol: f64,
}

/// Complete full-lab solve request.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchRequest {
    /// Water mass in kilograms.
    pub water_mass_kg: f64,
    /// Reagent doses in order.
    pub doses: Vec<BenchDose>,
    /// Gas headspace volume in m3 (zero means no gas phase).
    pub headspace_volume_m3: f64,
    /// Initial CO2 gas amount in mol.
    pub initial_co2_gas_mol: f64,
    /// Initial O2 gas amount in mol.
    pub initial_o2_gas_mol: f64,
    /// Additional initial gas components keyed by model gas id (mol).
    pub extra_initial_gases_mol: BTreeMap<String, f64>,
    /// Initial pure solid-phase amounts keyed by model phase id (mol).
    pub initial_solids_mol: BTreeMap<String, f64>,
    /// Stirrer speed in rpm (operating/display record; equilibrium assumes complete mixing).
    pub stirring_rpm: f64,
    /// Heat mode choice.
    pub heat_mode: BenchHeatMode,
    /// Heater enabled state.
    pub heater_on: bool,
    /// Heater setpoint in kelvin (used when heater is enabled; must be inside model range).
    pub heater_setpoint_k: f64,
}

/// Bench result snapshot.
#[derive(Debug, Clone)]
pub struct BenchSnapshot {
    /// Pack id.
    pub pack_id: String,
    /// Pack name.
    pub pack_name: String,
    /// Pack licence.
    pub pack_licence: String,
    /// Source summaries.
    pub sources: Vec<EquilibriumSourceSummary>,
    /// Water mass in kg.
    pub water_mass_kg: f64,
    /// Reagent doses used.
    pub doses: Vec<BenchDose>,
    /// Heat mode used.
    pub heat_mode: BenchHeatMode,
    /// Gas headspace volume in m3.
    pub headspace_volume_m3: f64,
    /// Initial CO2 gas moles.
    pub initial_co2_gas_mol: f64,
    /// Initial O2 gas moles.
    pub initial_o2_gas_mol: f64,
    /// Additional initial gas components.
    pub extra_initial_gases_mol: BTreeMap<String, f64>,
    /// Initial pure solid-phase amounts.
    pub initial_solids_mol: BTreeMap<String, f64>,
    /// Stirrer speed used (rpm; display/operating record).
    pub stirring_rpm: f64,
    /// Requested isothermal temperature (K).
    pub requested_temperature_k: f64,
    /// Solver solution.
    pub solution: EquilibriumSolution,
    /// Solvent species id.
    pub solvent_species: String,
}

impl BenchSnapshot {
    /// Computed pH.
    #[must_use]
    pub fn ph(&self) -> Option<f64> {
        self.solution.ph
    }

    /// Total final solid-phase amount in moles.
    #[must_use]
    pub fn precipitate_mol(&self) -> f64 {
        self.solution
            .phases
            .iter()
            .map(|phase| phase.final_amount_mol)
            .sum()
    }

    /// True when a solid phase has positive final amount.
    #[must_use]
    pub fn has_precipitate(&self) -> bool {
        self.precipitate_mol() > 1.0e-12
    }

    /// Total gas-phase amount in moles.
    #[must_use]
    pub fn gas_mol(&self) -> f64 {
        self.solution
            .gas_phase
            .as_ref()
            .map(|gas| gas.components.iter().map(|c| c.final_amount_mol).sum())
            .unwrap_or(0.0)
    }

    /// True when the computed gas amount is large enough to show bubbles
    /// schematically (above trace equilibrium amounts).
    #[must_use]
    pub fn has_bubbles(&self) -> bool {
        self.gas_mol() > 1.0e-7
    }

    /// Total gas pressure in Pa, when a gas phase is present.
    #[must_use]
    pub fn gas_pressure_pa(&self) -> Option<f64> {
        self.solution
            .gas_phase
            .as_ref()
            .map(|gas| gas.total_pressure_pa)
    }

    /// Estimated final temperature in K from the M4 heat model, when available.
    #[must_use]
    pub fn estimated_temperature_k(&self) -> Option<f64> {
        self.solution
            .heat
            .as_ref()
            .and_then(|heat| heat.estimated_final_temperature_k)
    }

    /// Equilibrium heat result, when available.
    #[must_use]
    pub fn heat_result(&self) -> Option<&sim_core::equilibrium::HeatResult> {
        self.solution.heat.as_ref()
    }

    fn source_text(&self) -> String {
        self.sources
            .iter()
            .map(|source| {
                format!(
                    "{} (version {}; licence {})\nAttribution: {}",
                    source.title, source.version, source.licence, source.attribution
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn warnings_text(&self) -> String {
        if self.solution.warnings.is_empty() {
            "none".to_owned()
        } else {
            self.solution.warnings.join("; ")
        }
    }

    fn method_text(&self) -> String {
        format!(
            "{}; activity model: {}",
            self.solution.method, self.solution.activity_model
        )
    }

    fn assumptions_text(&self) -> String {
        let temperature = self.solution.temperature_k;
        let extrapolation = if (temperature - BENCH_TEMPERATURE_K).abs() > 1.0e-6 {
            " Temperature differs from the 298.15 K validated reference; equilibrium uses the model's declared temperature expressions/ranges and IAPWS-derived activity parameters where applicable; source logK records without enthalpy held constant in T are an estimated approximation (see pack/model notes)."
        } else {
            ""
        };
        let stirring = if self.stirring_rpm > 0.0 {
            format!(
                " Stirrer speed {:.0} rpm is an operating/display record; equilibrium assumes complete mixing and no mixing-rate model.",
                self.stirring_rpm
            )
        } else {
            " Stirrer is off; equilibrium still assumes complete mixing; no unstirred/diffusion-limited model is available.".to_owned()
        };
        format!(
            "{} Conditions: {:.2} K ({:.2} °C), 1 bar.{} {} Organic carbon in CH3COOH/CH3COO- is conserved as separate C_org component while carbon redox is disabled (metadata) where present. Solid and gas phases use active-set pure-solid/ideal-gas equilibrium. Illustrative colours, particles, bubbles, vortex and glow are schematic and not measured data. Heat figures are estimated and do not re-equilibrate at shifted temperature.",
            self.solution.standard_state_note,
            temperature,
            temperature - 273.15,
            extrapolation,
            stirring
        )
    }

    fn ph_inspector_entry(&self) -> InspectorEntry {
        InspectorEntry {
            title: "pH probe".to_owned(),
            value: match self.ph() {
                Some(ph) => format!("pH = {ph:.4}"),
                None => "pH unavailable".to_owned(),
            },
            accuracy: self.solution.accuracy.as_str().to_owned(),
            method: self.method_text(),
            assumptions: format!("{} pH = -log10(a_H+).", self.assumptions_text()),
            sources: self.source_text(),
            warnings: self.warnings_text(),
        }
    }

    fn temperature_inspector_entry(&self) -> InspectorEntry {
        let value = match (self.heat_mode, self.estimated_temperature_k()) {
            (BenchHeatMode::Adiabatic, Some(temperature)) => format!(
                "T_est = {temperature:.4} K ({:.4} °C) [estimated]; reaction equilibrium condition {:.2} K",
                temperature - 273.15,
                self.solution.temperature_k
            ),
            _ => format!(
                "T = {:.4} K ({:.2} °C) [{}]",
                self.solution.temperature_k,
                self.solution.temperature_k - 273.15,
                if (self.solution.temperature_k - BENCH_TEMPERATURE_K).abs() > 1.0e-6 {
                    "estimated extrapolation"
                } else {
                    "calculated condition"
                }
            ),
        };
        let accuracy = match (self.heat_mode, self.heat_result()) {
            (BenchHeatMode::Adiabatic, Some(heat)) => heat.accuracy.as_str().to_owned(),
            _ => self.solution.accuracy.as_str().to_owned(),
        };
        let assumptions = match &self.solution.heat {
            Some(heat) => format!(
                "{} Heat mode {:?}; delta H = {:.6} J [{}]; heat capacity = {:?} J/K. Solute heat capacities are not included. Enthalpy sources: {}.",
                self.assumptions_text(),
                heat.mode,
                heat.delta_h_j,
                heat.accuracy.as_str(),
                heat.heat_capacity_j_per_k,
                heat.enthalpy_source_note.as_deref().unwrap_or("not stated")
            ),
            None => format!(
                "{} Heat calculation unavailable: {}",
                self.assumptions_text(),
                self.solution
                    .heat_unavailable_reason
                    .as_deref()
                    .unwrap_or("thermochemical data incomplete")
            ),
        };
        InspectorEntry {
            title: "Thermometer".to_owned(),
            value,
            accuracy,
            method: "Equilibrium temperature condition; M4 enthalpy/solvent heat-capacity estimate where available".to_owned(),
            assumptions,
            sources: self.source_text(),
            warnings: self.warnings_text(),
        }
    }

    fn heat_inspector_entry(&self) -> Option<InspectorEntry> {
        let heat = self.heat_result()?;
        Some(InspectorEntry {
            title: "Reaction heat".to_owned(),
            value: format!(
                "delta H = {:.6} J; heat released at constant T = {:.6} J; estimated final T = {:?} K",
                heat.delta_h_j, heat.heat_released_isothermal_j, heat.estimated_final_temperature_k
            ),
            accuracy: heat.accuracy.as_str().to_owned(),
            method: "M4 reaction enthalpy + solvent heat capacity; isothermal/adiabatic estimate"
                .to_owned(),
            assumptions: format!(
                "{} Heat assumptions: constant reaction enthalpy and solvent-only heat capacity at 298.15 K; solute partial molar heat capacities are not included; adiabatic/lossy estimates do not re-solve equilibrium at the shifted temperature. Enthalpy sources: {}.",
                self.assumptions_text(),
                heat.enthalpy_source_note.as_deref().unwrap_or("not stated")
            ),
            sources: self.source_text(),
            warnings: self.warnings_text(),
        })
    }

    fn precipitate_inspector_entry(&self) -> Option<InspectorEntry> {
        if self.solution.phases.is_empty() {
            return None;
        }
        let text = self
            .solution
            .phases
            .iter()
            .map(|phase| {
                format!(
                    "{} [{}]: {:.6e} mol (change {:+.6e}, SI {})",
                    phase.name,
                    phase.id,
                    phase.final_amount_mol,
                    phase.change_mol,
                    phase
                        .saturation_index
                        .map(|si| format!("{si:+.3}"))
                        .unwrap_or_else(|| "n/a".to_owned())
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        Some(InspectorEntry {
            title: "Solid phase".to_owned(),
            value: text,
            accuracy: self.solution.accuracy.as_str().to_owned(),
            method: "M4 Gibbs equilibrium with active-set pure solid phases (unit solid activity)"
                .to_owned(),
            assumptions: self.assumptions_text(),
            sources: self.source_text(),
            warnings: self.warnings_text(),
        })
    }

    fn gas_inspector_entry(&self) -> Option<InspectorEntry> {
        let gas = self.solution.gas_phase.as_ref()?;
        let components = gas
            .components
            .iter()
            .map(|component| {
                format!(
                    "{}: {:.6e} mol, {:.6e} Pa",
                    component.id, component.final_amount_mol, component.partial_pressure_pa
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        Some(InspectorEntry {
            title: "Gas phase".to_owned(),
            value: format!(
                "total pressure = {:.6e} Pa; {}",
                gas.total_pressure_pa, components
            ),
            accuracy: self.solution.accuracy.as_str().to_owned(),
            method: "Ideal gas at fixed volume, fugacity f = p/(1 bar); no Peng-Robinson nonideality or water vapour".to_owned(),
            assumptions: self.assumptions_text(),
            sources: self.source_text(),
            warnings: self.warnings_text(),
        })
    }

    fn species_inspector_entry(&self, id: &str) -> Option<InspectorEntry> {
        let species = self.solution.species.iter().find(|item| item.id == id)?;
        Some(InspectorEntry {
            title: format!("Species {id}"),
            value: format!(
                "molality = {:.6e} mol/kg; activity = {:.6e}; gamma = {:.6}; amount = {:.6e} mol",
                species.molality_mol_per_kg,
                species.activity,
                species.activity_coefficient,
                species.amount_mol
            ),
            accuracy: self.solution.accuracy.as_str().to_owned(),
            method: self.method_text(),
            assumptions: self.assumptions_text(),
            sources: self.source_text(),
            warnings: self.warnings_text(),
        })
    }
}

fn requested_temperature_k(request: &BenchRequest) -> Result<f64, String> {
    if !request.heater_on {
        return Ok(BENCH_TEMPERATURE_K);
    }
    if !request.heater_setpoint_k.is_finite() || request.heater_setpoint_k <= 0.0 {
        return Err("heater setpoint must be a finite positive temperature".to_owned());
    }
    Ok(request.heater_setpoint_k)
}

fn model_temperature_range(prepared: &PreparedEquilibrium) -> (f64, f64) {
    let (mut lower, mut upper) = prepared.activity.valid_temperature_range();
    for reaction in &prepared.model.reactions {
        lower = lower.max(reaction.temperature_range.0);
        upper = upper.min(reaction.temperature_range.1);
    }
    for phase in &prepared.model.phases {
        lower = lower.max(phase.temperature_range.0);
        upper = upper.min(phase.temperature_range.1);
    }
    for gas in &prepared.model.gases {
        lower = lower.max(gas.temperature_range.0);
        upper = upper.min(gas.temperature_range.1);
    }
    (lower, upper)
}

fn validate_heater(request: &BenchRequest, prepared: &PreparedEquilibrium) -> Result<f64, String> {
    let temperature_k = requested_temperature_k(request)?;
    let (lower, upper) = model_temperature_range(prepared);
    if temperature_k < lower - 1.0e-9 || temperature_k > upper + 1.0e-9 || lower > upper {
        let narrow = (upper - lower) < 0.1
            && lower <= BENCH_TEMPERATURE_K + 1.0e-9
            && upper >= BENCH_TEMPERATURE_K - 1.0e-9;
        return Err(format!(
            "Temperature {temperature_k:.2} K ({:.2} °C) is outside the active model's declared valid range [{lower:.2}, {upper:.2}] K.{} Use the heater within the declared model range or load a different model.",
            temperature_k - 273.15,
            if narrow {
                " Curated legacy data and single-value Pitzer parameters are valid at 298.15 K (25 °C) only."
            } else {
                " The declared range may be narrower than 273.15–372.7 K; automatic aqueous models declare 273.15–372.7 K (capped below the 0.1 MPa boiling point) using IAPWS-derived activity parameters."
            }
        ));
    }
    Ok(temperature_k)
}

/// Run one full-lab experiment against the prepared combined lab model.
pub fn run_bench_experiment(
    pack: &DataPack,
    prepared: &PreparedEquilibrium,
    request: &BenchRequest,
) -> Result<BenchSnapshot, String> {
    let temperature_k = validate_heater(request, prepared)?;
    if !request.water_mass_kg.is_finite() || request.water_mass_kg <= 0.0 {
        return Err("water mass must be finite and positive".to_owned());
    }
    if !request.headspace_volume_m3.is_finite() || request.headspace_volume_m3 < 0.0 {
        return Err("headspace volume must be finite and non-negative".to_owned());
    }
    if !request.initial_co2_gas_mol.is_finite() || request.initial_co2_gas_mol < 0.0 {
        return Err("initial CO2 gas amount must be finite and non-negative".to_owned());
    }
    if !request.initial_o2_gas_mol.is_finite() || request.initial_o2_gas_mol < 0.0 {
        return Err("initial O2 gas amount must be finite and non-negative".to_owned());
    }
    if !request.stirring_rpm.is_finite() || request.stirring_rpm < 0.0 {
        return Err("stirring rpm must be finite and non-negative".to_owned());
    }
    let additions: Vec<(String, f64)> = request
        .doses
        .iter()
        .filter(|dose| dose.amount_mol > 0.0)
        .map(|dose| (dose.formula.clone(), dose.amount_mol))
        .collect();
    for dose in &request.doses {
        if !dose.amount_mol.is_finite() || dose.amount_mol < 0.0 {
            return Err(format!(
                "dose `{}` amount must be finite and non-negative",
                dose.formula
            ));
        }
        if dose.formula.trim().is_empty() {
            return Err("dose formula must not be empty".to_owned());
        }
    }
    let mut initial_gases = Vec::new();
    if request.initial_co2_gas_mol > 0.0 {
        initial_gases.push(("co2_gas".to_owned(), request.initial_co2_gas_mol));
    }
    if request.initial_o2_gas_mol > 0.0 {
        initial_gases.push(("o2_gas".to_owned(), request.initial_o2_gas_mol));
    }
    for (gas, amount) in &request.extra_initial_gases_mol {
        if !amount.is_finite() || *amount < 0.0 {
            return Err(format!(
                "initial gas `{gas}` amount must be finite and non-negative"
            ));
        }
        if *amount > 0.0 {
            initial_gases.push((gas.clone(), *amount));
        }
    }
    let mut initial_solids = Vec::new();
    for (phase, amount) in &request.initial_solids_mol {
        if !amount.is_finite() || *amount < 0.0 {
            return Err(format!(
                "initial solid `{phase}` amount must be finite and non-negative"
            ));
        }
        if *amount > 0.0 {
            initial_solids.push((phase.clone(), *amount));
        }
    }
    let mut input = build_aqueous_input_for_pack(
        pack,
        temperature_k,
        BENCH_PRESSURE_PA,
        request.water_mass_kg,
        &additions,
        &initial_solids,
        request.headspace_volume_m3,
        &initial_gases,
    )?;
    if request.heat_mode == BenchHeatMode::Adiabatic {
        input.heat_mode = HeatMode::Adiabatic;
    }
    let solution = sim_core::equilibrium::solve_equilibrium(
        &prepared.model,
        prepared.activity.as_ref(),
        &input,
    )
    .map_err(|error| format!("equilibrium calculation failed: {error}"))?;
    let solvent_species = prepared
        .model
        .species
        .get(prepared.model.solvent_index)
        .map(|species| species.id.clone())
        .unwrap_or_else(|| "solvent".to_owned());
    Ok(BenchSnapshot {
        pack_id: prepared.pack_id.clone(),
        pack_name: prepared.pack_name.clone(),
        pack_licence: prepared.pack_licence.clone(),
        sources: prepared.sources.clone(),
        water_mass_kg: request.water_mass_kg,
        doses: request.doses.clone(),
        heat_mode: request.heat_mode,
        headspace_volume_m3: request.headspace_volume_m3,
        initial_co2_gas_mol: request.initial_co2_gas_mol,
        initial_o2_gas_mol: request.initial_o2_gas_mol,
        extra_initial_gases_mol: request.extra_initial_gases_mol.clone(),
        initial_solids_mol: request.initial_solids_mol.clone(),
        stirring_rpm: request.stirring_rpm,
        requested_temperature_k: temperature_k,
        solution,
        solvent_species,
    })
}

/// Compute reagent moles for the current dose mode.
pub fn compute_dose_mol(
    mode: DoseMode,
    amount_text: &str,
    concentration_text: &str,
    dose_volume_ml_text: &str,
) -> Result<f64, String> {
    match mode {
        DoseMode::Amount => {
            let amount = amount_text
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("amount `{amount_text}` is not a number"))?;
            if !amount.is_finite() || amount <= 0.0 {
                return Err("amount must be finite and positive".to_owned());
            }
            Ok(amount)
        }
        DoseMode::Concentration => {
            let concentration = concentration_text
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("concentration `{concentration_text}` is not a number"))?;
            let volume_ml = dose_volume_ml_text
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("dose volume `{dose_volume_ml_text}` is not a number"))?;
            if !concentration.is_finite() || concentration <= 0.0 {
                return Err("concentration must be finite and positive".to_owned());
            }
            if !volume_ml.is_finite() || volume_ml <= 0.0 {
                return Err("dose volume must be finite and positive".to_owned());
            }
            let amount = concentration * volume_ml * 1.0e-3;
            if !amount.is_finite() || amount <= 0.0 {
                return Err("derived amount is not finite and positive".to_owned());
            }
            Ok(amount)
        }
    }
}

/// One point in the bench history graph.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchHistoryPoint {
    /// Observation step number.
    pub x: f64,
    /// X-axis label.
    pub x_label: String,
    /// Point label.
    pub observation: String,
    /// Computed pH.
    pub ph: Option<f64>,
    /// Estimated temperature in K when available.
    pub estimated_temperature_k: Option<f64>,
    /// Solid phase amount in mol.
    pub precipitate_mol: f64,
    /// Gas phase amount in mol.
    pub gas_mol: f64,
}

impl BenchHistoryPoint {
    fn value_for(&self, metric: HistoryMetric) -> Option<f64> {
        match metric {
            HistoryMetric::Ph => self.ph,
            HistoryMetric::Temperature => self.estimated_temperature_k,
            HistoryMetric::Precipitate => Some(self.precipitate_mol),
            HistoryMetric::Gas => Some(self.gas_mol),
        }
    }
}

/// Graph metric selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryMetric {
    /// pH.
    Ph,
    /// Estimated temperature (K) when heat available.
    Temperature,
    /// Solid phase amount (mol).
    Precipitate,
    /// Gas phase amount (mol).
    Gas,
}

impl HistoryMetric {
    const ALL: [Self; 4] = [Self::Ph, Self::Temperature, Self::Precipitate, Self::Gas];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ph => "pH",
            Self::Temperature => "T_est (K)",
            Self::Precipitate => "solid (mol)",
            Self::Gas => "gas (mol)",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Ph => "pH",
            Self::Temperature => "T_est / K",
            Self::Precipitate => "solid / mol",
            Self::Gas => "gas / mol",
        }
    }
}

/// State for the full virtual lab Bench tab.
#[derive(Debug)]
pub struct BenchState {
    pack: Option<Arc<DataPack>>,
    prepared: Option<PreparedEquilibrium>,
    load_error: Option<String>,
    pub vessel: VesselKind,
    water_mass_text: String,
    reagent_formula: String,
    dose_mode: DoseMode,
    amount_text: String,
    concentration_text: String,
    dose_volume_ml_text: String,
    doses: Vec<BenchDose>,
    headspace_text: String,
    co2_initial_gas_text: String,
    o2_initial_gas_text: String,
    pub heat_mode: BenchHeatMode,
    pub stirring: bool,
    pub stirring_rpm: f32,
    pub heater_on: bool,
    heater_setpoint_c_text: String,
    solid_phase_id: String,
    solid_amount_text: String,
    initial_solids_mol: BTreeMap<String, f64>,
    extra_gas_id: String,
    extra_gas_amount_text: String,
    extra_initial_gases_mol: BTreeMap<String, f64>,
    effects_enabled: bool,
    result: Option<Result<BenchSnapshot, String>>,
    history: Vec<BenchHistoryPoint>,
    pub history_metric: HistoryMetric,
    inspector: AccuracyInspector,
    species_filter: String,
}

impl BenchState {
    /// Create bench state from the combined full-lab pack.
    #[must_use]
    pub fn new(pack: Option<Arc<DataPack>>, mut load_error: Option<String>) -> Self {
        let mut prepared = None;
        if load_error.is_none()
            && let Some(pack) = &pack
        {
            match prepare_equilibrium_pack(pack) {
                Ok(model) => prepared = Some(model),
                Err(error) => {
                    load_error = Some(format!("full-lab model preparation failed: {error}"))
                }
            }
        }
        let mut state = Self {
            pack,
            prepared,
            load_error,
            vessel: VesselKind::Beaker,
            water_mass_text: "1.0".to_owned(),
            reagent_formula: "HCl".to_owned(),
            dose_mode: DoseMode::Amount,
            amount_text: "0.001".to_owned(),
            concentration_text: "1.0".to_owned(),
            dose_volume_ml_text: "1.0".to_owned(),
            doses: Vec::new(),
            headspace_text: "0.001".to_owned(),
            co2_initial_gas_text: "0.0".to_owned(),
            o2_initial_gas_text: "0.0".to_owned(),
            heat_mode: BenchHeatMode::Isothermal,
            stirring: true,
            stirring_rpm: 600.0,
            heater_on: false,
            heater_setpoint_c_text: "25.0".to_owned(),
            solid_phase_id: String::new(),
            solid_amount_text: "0.001".to_owned(),
            initial_solids_mol: BTreeMap::new(),
            extra_gas_id: String::new(),
            extra_gas_amount_text: "0.0".to_owned(),
            extra_initial_gases_mol: BTreeMap::new(),
            effects_enabled: true,
            result: None,
            history: Vec::new(),
            history_metric: HistoryMetric::Ph,
            inspector: AccuracyInspector::new(),
            species_filter: String::new(),
        };
        state.reset_lab(true);
        state
    }

    /// Replace the active lab data pack (for example with an automatically
    /// assembled model from the Universal Lab) and reset the vessel.
    pub fn set_pack(&mut self, pack: Arc<DataPack>) {
        self.pack = Some(Arc::clone(&pack));
        match prepare_equilibrium_pack(&pack) {
            Ok(model) => {
                self.prepared = Some(model);
                self.load_error = None;
            }
            Err(error) => {
                self.prepared = None;
                self.load_error = Some(format!("full-lab model preparation failed: {error}"));
            }
        }
        self.reset_lab(true);
    }

    /// Latest successful snapshot, if any.
    #[must_use]
    pub fn snapshot(&self) -> Option<&BenchSnapshot> {
        self.result.as_ref().and_then(|result| result.as_ref().ok())
    }

    /// Toggle illustrative effects (Settings).
    pub fn set_effects_enabled(&mut self, enabled: bool) {
        self.effects_enabled = enabled;
    }

    /// Whether illustrative effects are enabled.
    #[must_use]
    pub fn effects_enabled(&self) -> bool {
        self.effects_enabled
    }

    /// Reset the vessel to 1 kg pure water with a 1 L empty headspace.
    pub fn reset_lab(&mut self, run_immediately: bool) {
        self.vessel = VesselKind::Beaker;
        self.water_mass_text = "1.0".to_owned();
        self.reagent_formula = "HCl".to_owned();
        self.dose_mode = DoseMode::Amount;
        self.amount_text = "0.001".to_owned();
        self.concentration_text = "1.0".to_owned();
        self.dose_volume_ml_text = "1.0".to_owned();
        self.doses.clear();
        self.headspace_text = "0.001".to_owned();
        self.co2_initial_gas_text = "0.0".to_owned();
        self.o2_initial_gas_text = "0.0".to_owned();
        self.heat_mode = BenchHeatMode::Isothermal;
        self.stirring = true;
        self.stirring_rpm = 600.0;
        self.heater_on = false;
        self.heater_setpoint_c_text = "25.0".to_owned();
        self.initial_solids_mol.clear();
        self.extra_initial_gases_mol.clear();
        self.solid_phase_id.clear();
        self.extra_gas_id.clear();
        self.solid_amount_text = "0.001".to_owned();
        self.extra_gas_amount_text = "0.0".to_owned();
        self.result = None;
        self.history.clear();
        self.species_filter.clear();
        self.inspector.clear();
        if run_immediately {
            self.run_current();
        }
    }

    /// Load an optional guided recipe into the same full lab.
    pub fn load_example(&mut self, example: LabExample, run_immediately: bool) {
        self.reset_lab(false);
        match example {
            LabExample::SilverChloride => {
                self.reagent_formula = "AgNO3".to_owned();
                self.amount_text = "0.001".to_owned();
                self.doses = vec![
                    BenchDose {
                        formula: "AgNO3".to_owned(),
                        amount_mol: 0.001,
                    },
                    BenchDose {
                        formula: "NaCl".to_owned(),
                        amount_mol: 0.001,
                    },
                ];
            }
            LabExample::AceticAcidTitration => {
                self.reagent_formula = "NaOH".to_owned();
                self.amount_text = "0.01".to_owned();
                self.doses = vec![BenchDose {
                    formula: "CH3COOH".to_owned(),
                    amount_mol: 0.1,
                }];
            }
            LabExample::CarbonDioxideGasHeat => {
                self.reagent_formula = "CO2".to_owned();
                self.headspace_text = "0.001".to_owned();
                self.co2_initial_gas_text = "0.01".to_owned();
            }
            LabExample::IronOxygenRedox => {
                self.reagent_formula = "FeCl2".to_owned();
                self.amount_text = "0.001".to_owned();
                self.doses = vec![BenchDose {
                    formula: "FeCl2".to_owned(),
                    amount_mol: 0.001,
                }];
                self.headspace_text = "0.0001".to_owned();
                self.o2_initial_gas_text = "0.001".to_owned();
            }
        }
        if run_immediately {
            self.run_current();
        }
    }

    /// Build the current request from UI fields.
    pub fn build_request(&self) -> Result<BenchRequest, String> {
        let parse = |text: &str, label: &str| -> Result<f64, String> {
            text.trim()
                .parse::<f64>()
                .map_err(|_| format!("{label} `{text}` is not a number"))
        };
        let water_mass_kg = parse(&self.water_mass_text, "water mass")?;
        if !water_mass_kg.is_finite() || water_mass_kg <= 0.0 {
            return Err("water mass must be finite and positive".to_owned());
        }
        let heater_setpoint_c = parse(&self.heater_setpoint_c_text, "heater setpoint")?;
        if !heater_setpoint_c.is_finite() || heater_setpoint_c < -273.15 {
            return Err("heater setpoint must be a finite temperature".to_owned());
        }
        let headspace_volume_m3 = parse(&self.headspace_text, "headspace volume")?;
        if !headspace_volume_m3.is_finite() || headspace_volume_m3 < 0.0 {
            return Err("headspace volume must be finite and non-negative".to_owned());
        }
        let initial_co2_gas_mol = parse(&self.co2_initial_gas_text, "initial CO2 gas amount")?;
        let initial_o2_gas_mol = parse(&self.o2_initial_gas_text, "initial O2 gas amount")?;
        if !initial_co2_gas_mol.is_finite() || initial_co2_gas_mol < 0.0 {
            return Err("initial CO2 gas amount must be finite and non-negative".to_owned());
        }
        if !initial_o2_gas_mol.is_finite() || initial_o2_gas_mol < 0.0 {
            return Err("initial O2 gas amount must be finite and non-negative".to_owned());
        }
        if !self.stirring_rpm.is_finite() || self.stirring_rpm < 0.0 {
            return Err("stirring rpm must be finite and non-negative".to_owned());
        }
        Ok(BenchRequest {
            water_mass_kg,
            doses: self.doses.clone(),
            headspace_volume_m3,
            initial_co2_gas_mol,
            initial_o2_gas_mol,
            extra_initial_gases_mol: self.extra_initial_gases_mol.clone(),
            initial_solids_mol: self.initial_solids_mol.clone(),
            stirring_rpm: f64::from(self.stirring_rpm),
            heat_mode: self.heat_mode,
            heater_on: self.heater_on,
            heater_setpoint_k: heater_setpoint_c + 273.15,
        })
    }

    /// Run the current recipe and append a history point on success.
    pub fn run_current(&mut self) {
        let Some(pack) = self.pack.as_ref().map(Arc::clone) else {
            self.result = Some(Err("full-lab data pack is not loaded".to_owned()));
            return;
        };
        let Some(prepared) = self.prepared.as_ref() else {
            self.result = Some(Err(
                "full-lab model is not prepared; check data errors".to_owned()
            ));
            return;
        };
        let request = match self.build_request() {
            Ok(request) => request,
            Err(error) => {
                self.result = Some(Err(error));
                return;
            }
        };
        match run_bench_experiment(&pack, prepared, &request) {
            Ok(snapshot) => {
                let point = BenchHistoryPoint {
                    x: (self.history.len() + 1) as f64,
                    x_label: "Observation step (equilibrium; timing Unknown)".to_owned(),
                    observation: format!("run {}", self.history.len() + 1),
                    ph: snapshot.ph(),
                    estimated_temperature_k: snapshot
                        .estimated_temperature_k()
                        .or(Some(snapshot.solution.temperature_k)),
                    precipitate_mol: snapshot.precipitate_mol(),
                    gas_mol: snapshot.gas_mol(),
                };
                self.history.push(point);
                self.inspector.select(snapshot.ph_inspector_entry());
                self.result = Some(Ok(snapshot));
            }
            Err(error) => {
                self.result = Some(Err(error));
            }
        }
    }

    /// Parse current dose fields, validate the formula, and add to the recipe.
    pub fn add_current_dose(&mut self, run_after: bool) {
        let formula = self.reagent_formula.trim();
        if formula.is_empty() {
            self.result = Some(Err("enter a reagent formula".to_owned()));
            return;
        }
        if let Err(error) = sim_data::Formula::parse(formula) {
            self.result = Some(Err(format!(
                "reagent formula `{formula}` is invalid: {error}"
            )));
            return;
        }
        if let Some(pack) = &self.pack
            && let Err(error) = build_aqueous_input_for_pack(
                pack,
                BENCH_TEMPERATURE_K,
                BENCH_PRESSURE_PA,
                1.0,
                &[(formula.to_owned(), 1.0)],
                &[],
                0.0,
                &[],
            )
        {
            self.result = Some(Err(error));
            return;
        }
        let amount_mol = match compute_dose_mol(
            self.dose_mode,
            &self.amount_text,
            &self.concentration_text,
            &self.dose_volume_ml_text,
        ) {
            Ok(amount) => amount,
            Err(error) => {
                self.result = Some(Err(error));
                return;
            }
        };
        self.doses.push(BenchDose {
            formula: formula.to_owned(),
            amount_mol,
        });
        if run_after {
            self.run_current();
        }
    }

    /// Remove the last dose; does not auto-run.
    pub fn undo_last_dose(&mut self) {
        self.doses.pop();
        self.result = None;
    }

    /// Remove all doses and reset result/history for the current vessel.
    pub fn clear_recipe(&mut self) {
        self.doses.clear();
        self.result = None;
        self.history.clear();
        self.inspector.clear();
    }

    /// Draw the Bench tab.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Lab / Bench");
        wrapped_small(
            ui,
            "One persistent vessel with free-form reagent dosing over the active model (acid/base, precipitation, gases and redox where present). Results are calculated; schematic colours, particles, bubbles and glow are illustrative only.",
        );
        wrapped_small(
            ui,
            "Coverage is finite: unsupported elements, phases or oxidation pools return an explicit unavailable/data error instead of guessed values.",
        );
        if let Some(pack) = &self.pack {
            egui::CollapsingHeader::new(format!(
                "Active data pack · {} species · {} phases · {} gases",
                pack.species.len(),
                pack.equilibrium.as_ref().map_or(0, |eq| eq.phases.len()),
                pack.equilibrium.as_ref().map_or(0, |eq| eq.gases.len())
            ))
            .id_salt("bench_pack_details")
            .show(ui, |ui| {
                wrapped_small(
                    ui,
                    &format!(
                        "Data pack: {} v{} · licence {} · origin {:?}",
                        pack.pack.id, pack.pack.version, pack.pack.licence, pack.pack.origin
                    ),
                );
                if let Some(equilibrium) = &pack.equilibrium {
                    let phases = equilibrium
                        .phases
                        .iter()
                        .map(|phase| format!("{} [{}]", phase.name, phase.id))
                        .collect::<Vec<_>>();
                    let gases = equilibrium
                        .gases
                        .iter()
                        .map(|gas| gas.id.as_str())
                        .collect::<Vec<_>>();
                    wrapped_small(
                        ui,
                        &format!(
                            "Model: {} reactions · {} basis components · {} solid phases [{}] · {} gas components [{}]",
                            pack.reactions.len(),
                            equilibrium.basis_species.len(),
                            phases.len(),
                            phases.join(", "),
                            gases.len(),
                            gases.join(", ")
                        ),
                    );
                }
                for source in &pack.sources {
                    wrapped_small(
                        ui,
                        &format!(
                            "Source: {} · licence: {} · version: {}",
                            source.title, source.licence, source.version
                        ),
                    );
                }
            });
        }
        if let Some(error) = &self.load_error {
            wrapped_colored(
                ui,
                Color32::from_rgb(220, 80, 80),
                &format!("Data error: {error}"),
            );
            return;
        }
        if self.prepared.is_none() {
            ui.label("Full-lab equilibrium model is not available.");
            return;
        }

        self.show_lab_controls(ui);

        let wide = ui.available_width() >= 760.0;
        let snapshot = self.snapshot().cloned();
        let has_error = self.result.as_ref().is_some_and(|result| result.is_err());
        if let Some(snapshot) = snapshot.as_ref() {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Data pack: {}", snapshot.pack_id)).strong());
                ui.label(format!("licence: {}", snapshot.pack_licence));
                ui.label(format!("accuracy: {}", snapshot.solution.accuracy.as_str()));
                ui.label(format!(
                    "converged: {}",
                    snapshot.solution.residuals.converged
                ));
            });
            self.show_panels(ui, snapshot, wide);
        } else if !has_error {
            ui.separator();
            ui.label("Run the experiment to compute the vessel state and panels.");
        }
    }

    /// Draw the interactive 2D lab controls, vessel and phase summary only.
    ///
    /// Used inside the Universal Lab so automatically assembled aqueous models
    /// get the same interactive 2D vessel, stirring/heating, dosing and phase
    /// feedback as the Bench tab.
    pub fn show_embedded(&mut self, ui: &mut Ui) {
        if let Some(error) = &self.load_error {
            wrapped_colored(
                ui,
                Color32::from_rgb(220, 80, 80),
                &format!("Data error: {error}"),
            );
            return;
        }
        if self.prepared.is_none() {
            ui.label("Interactive aqueous model is not available.");
            return;
        }
        self.show_lab_controls(ui);
    }

    fn show_lab_controls(&mut self, ui: &mut Ui) {
        ui.separator();

        // Equipment: vessel, stirrer/hotplate and thermal mode.
        ui.label(RichText::new("Equipment & vessel").strong().size(15.0));
        let phase_choices: Vec<(String, String)> = self
            .prepared
            .as_ref()
            .map(|prepared| {
                prepared
                    .model
                    .phases
                    .iter()
                    .map(|phase| (phase.id.clone(), phase.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let gas_choices: Vec<(String, String)> = self
            .prepared
            .as_ref()
            .map(|prepared| {
                prepared
                    .model
                    .gases
                    .iter()
                    .filter(|gas| !matches!(gas.id.as_str(), "co2_gas" | "o2_gas"))
                    .map(|gas| (gas.id.clone(), gas.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let declared_range_c = self.prepared.as_ref().map(|prepared| {
            let (lower, upper) = model_temperature_range(prepared);
            (lower - 273.15, upper - 273.15)
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Vessel:");
                for vessel in VesselKind::ALL {
                    if ui
                        .selectable_label(self.vessel == vessel, vessel.label())
                        .clicked()
                    {
                        self.vessel = vessel;
                    }
                }
                if ui.button("Reset to pure water").clicked() {
                    self.reset_lab(true);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.stirring, "Stirrer / hotplate");
                ui.add_enabled(
                    self.stirring,
                    egui::Slider::new(&mut self.stirring_rpm, 0.0..=1500.0)
                        .text("rpm")
                        .integer(),
                );
                if self.stirring && self.stirring_rpm <= 0.0 {
                    wrapped_colored(
                        ui,
                        Color32::from_rgb(220, 150, 40),
                        "Stirrer is on at 0 rpm; equilibrium still assumes complete mixing.",
                    );
                }
                if !self.stirring {
                    ui.small("Stirrer off (equilibrium still assumes complete mixing; no unstirred model).");
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.heater_on, "Heater");
                let (min_c, max_c) = declared_range_c.unwrap_or((25.0, 25.0));
                let has_heating_range = max_c - min_c > 0.01;
                if has_heating_range {
                    let mut setpoint = self
                        .heater_setpoint_c_text
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(25.0)
                        .clamp(min_c as f32, max_c as f32);
                    let slider = ui.add_enabled(
                        self.heater_on,
                        egui::Slider::new(&mut setpoint, min_c as f32..=max_c as f32)
                            .text("setpoint °C")
                            .fixed_decimals(1),
                    );
                    if slider.changed() {
                        self.heater_setpoint_c_text = format!("{setpoint:.1}");
                    }
                    ui.label("or type:");
                    ui.add(
                        TextEdit::singleline(&mut self.heater_setpoint_c_text).desired_width(56.0),
                    );
                    ui.label("°C");
                } else {
                    if self.heater_on {
                        self.heater_setpoint_c_text = format!("{min_c:.1}");
                    }
                    ui.label(format!(
                        "Declared model range: {min_c:.1} °C only — heating not available"
                    ));
                }
                ui.separator();
                ui.label("Thermal mode:");
                for mode in [BenchHeatMode::Isothermal, BenchHeatMode::Adiabatic] {
                    if ui
                        .selectable_label(self.heat_mode == mode, mode.label())
                        .clicked()
                    {
                        self.heat_mode = mode;
                    }
                }
            });
            if let Some((min_c, max_c)) = declared_range_c {
                if max_c - min_c > 0.01 {
                    wrapped_small(
                        ui,
                        &format!(
                            "Declared model range: {min_c:.1}–{max_c:.1} °C. Heater setpoint is the equilibrium temperature when enabled and is strictly limited to this declared range."
                        ),
                    );
                } else {
                    wrapped_small(
                        ui,
                        &format!(
                            "Declared model range: {min_c:.1} °C only (single-value Pitzer parameters or curated 298.15 K source data); heating outside this range is not available."
                        ),
                    );
                }
            }
            if self.heater_on {
                let temp = self
                    .heater_setpoint_c_text
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(25.0);
                let (min_c, max_c) = declared_range_c.unwrap_or((25.0, 25.0));
                if temp < min_c - 0.05 || temp > max_c + 0.05 {
                    wrapped_colored(
                        ui,
                        Color32::from_rgb(220, 150, 40),
                        &format!(
                            "Heater setpoint {temp:.1} °C is outside the declared model range [{min_c:.1}, {max_c:.1}] °C; runs return an explicit range error."
                        ),
                    );
                } else if (temp - 25.0).abs() > 1.0e-6 {
                    wrapped_small(
                        ui,
                        "Heating re-solves equilibrium at the setpoint within the declared model range. Automatic Davies models use IAPWS-derived A(T); source logK expressions/van't Hoff where available are used, and missing-enthalpy logK held constant in T is an estimated approximation. Adiabatic mode adds a reaction-heat temperature estimate only.",
                    );
                }
                wrapped_small(
                    ui,
                    "Adiabatic mode adds a reaction-heat temperature estimate; it does not re-equilibrate at the shifted temperature.",
                );
            } else {
                wrapped_small(
                    ui,
                    "Heater off: equilibrium temperature is 25 °C (298.15 K). Stirring speed is an operating/display record; the solver assumes complete mixing.",
                );
            }
        });
        ui.add_space(4.0);

        // Water and gas headspace controls.
        ui.label(RichText::new("Liquid & gas headspace").strong().size(15.0));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Water mass (kg):");
                ui.add(TextEdit::singleline(&mut self.water_mass_text).desired_width(72.0));
                ui.separator();
                ui.label("Headspace volume (m3, 0 = none):");
                ui.add(TextEdit::singleline(&mut self.headspace_text).desired_width(76.0));
                ui.label("Initial CO2(g) (mol):");
                ui.add(TextEdit::singleline(&mut self.co2_initial_gas_text).desired_width(72.0));
                ui.label("Initial O2(g) (mol):");
                ui.add(TextEdit::singleline(&mut self.o2_initial_gas_text).desired_width(72.0));
            });
            if !gas_choices.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Other gas:");
                    if self.extra_gas_id.is_empty()
                        || !gas_choices.iter().any(|(id, _)| id == &self.extra_gas_id)
                    {
                        self.extra_gas_id = gas_choices[0].0.clone();
                    }
                    egui::ComboBox::from_id_salt("bench_extra_gas")
                        .selected_text(
                            gas_choices
                                .iter()
                                .find(|(id, _)| id == &self.extra_gas_id)
                                .map(|(_, name)| name.as_str())
                                .unwrap_or("gas"),
                        )
                        .show_ui(ui, |ui| {
                            for (id, name) in &gas_choices {
                                ui.selectable_value(&mut self.extra_gas_id, id.clone(), name);
                            }
                        });
                    ui.label("mol:");
                    ui.add(
                        TextEdit::singleline(&mut self.extra_gas_amount_text).desired_width(68.0),
                    );
                    if ui.button("Add gas").clicked() {
                        if let Ok(amount) = self.extra_gas_amount_text.trim().parse::<f64>()
                            && amount.is_finite()
                            && amount >= 0.0
                        {
                            *self
                                .extra_initial_gases_mol
                                .entry(self.extra_gas_id.clone())
                                .or_insert(0.0) += amount;
                        } else {
                            self.result =
                                Some(Err("gas amount must be a finite non-negative number".to_owned()));
                        }
                    }
                });
            }
            if !self.extra_initial_gases_mol.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let items: Vec<(String, f64)> = self
                        .extra_initial_gases_mol
                        .iter()
                        .map(|(id, amount)| (id.clone(), *amount))
                        .collect();
                    for (id, amount) in items {
                        ui.small(format!("{id} = {amount:.4e} mol"));
                        if ui.small_button("remove").clicked() {
                            self.extra_initial_gases_mol.remove(&id);
                        }
                    }
                });
            }
            wrapped_small(
                ui,
                "Closed fixed-volume ideal gas phase: f = p/(1 bar); no Peng-Robinson nonideality or water-vapour model. For gas-evolving reactions set a positive headspace volume.",
            );
        });
        ui.add_space(4.0);

        // Reagent dosing.
        ui.label(RichText::new("Reagent dosing").strong().size(15.0));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Quick formula:");
                for formula in [
                    "HCl", "NaOH", "KOH", "Ca(OH)2", "HF", "NaCl", "NaF", "CaCl2", "AgNO3",
                    "CH3COOH", "CO2", "FeCl2", "FeCl3",
                ] {
                    if ui.button(formula).clicked() {
                        self.reagent_formula = formula.to_owned();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Reagent:");
                ui.add(TextEdit::singleline(&mut self.reagent_formula).desired_width(84.0));
                ui.separator();
                ui.selectable_value(&mut self.dose_mode, DoseMode::Amount, "Amount (mol)");
                ui.selectable_value(
                    &mut self.dose_mode,
                    DoseMode::Concentration,
                    "Concentration",
                );
                match self.dose_mode {
                    DoseMode::Amount => {
                        ui.label("mol:");
                        ui.add(TextEdit::singleline(&mut self.amount_text).desired_width(76.0));
                    }
                    DoseMode::Concentration => {
                        ui.label("mol/L:");
                        ui.add(
                            TextEdit::singleline(&mut self.concentration_text).desired_width(72.0),
                        );
                        ui.label("dose mL:");
                        ui.add(
                            TextEdit::singleline(&mut self.dose_volume_ml_text)
                                .desired_width(64.0),
                        );
                    }
                }
                if ui.button("Add to recipe").clicked() {
                    self.add_current_dose(false);
                }
                if ui.button("Add & run").clicked() {
                    self.add_current_dose(true);
                }
                if ui.button("Run experiment").clicked() {
                    self.run_current();
                }
            });
            if self.dose_mode == DoseMode::Concentration {
                wrapped_small(
                    ui,
                    "Concentration dosing computes moles = concentration (mol/L) × delivered volume (L); delivered solvent volume is not added to model water mass.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                let recipe = if self.doses.is_empty() {
                    "recipe: none".to_owned()
                } else {
                    format!(
                        "recipe: {}",
                        self.doses
                            .iter()
                            .map(|dose| format!("{:.6e} mol {}", dose.amount_mol, dose.formula))
                            .collect::<Vec<_>>()
                            .join(" + ")
                    )
                };
                wrapped_small(ui, &recipe);
                if !self.doses.is_empty() {
                    if ui.button("Undo last").clicked() {
                        self.undo_last_dose();
                    }
                    if ui.button("Clear doses").clicked() {
                        self.clear_recipe();
                    }
                }
            });
        });
        ui.add_space(4.0);

        // Solid phase dosing.
        ui.label(RichText::new("Solid phase inventory").strong().size(15.0));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            if phase_choices.is_empty() {
                ui.small("This model declares no pure solid phases.");
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Pure solid:");
                    if self.solid_phase_id.is_empty()
                        || !phase_choices.iter().any(|(id, _)| id == &self.solid_phase_id)
                    {
                        self.solid_phase_id = phase_choices[0].0.clone();
                    }
                    egui::ComboBox::from_id_salt("bench_solid_phase")
                        .selected_text(
                            phase_choices
                                .iter()
                                .find(|(id, _)| id == &self.solid_phase_id)
                                .map(|(_, name)| name.as_str())
                                .unwrap_or("solid"),
                        )
                        .show_ui(ui, |ui| {
                            for (id, name) in &phase_choices {
                                ui.selectable_value(&mut self.solid_phase_id, id.clone(), name);
                            }
                        });
                    ui.label("amount (mol):");
                    ui.add(
                        TextEdit::singleline(&mut self.solid_amount_text).desired_width(72.0),
                    );
                    if ui.button("Add solid").clicked() {
                        match self.solid_amount_text.trim().parse::<f64>() {
                            Ok(amount) if amount.is_finite() && amount >= 0.0 => {
                                *self
                                    .initial_solids_mol
                                    .entry(self.solid_phase_id.clone())
                                    .or_insert(0.0) += amount;
                            }
                            _ => {
                                self.result = Some(Err(
                                    "solid amount must be a finite non-negative number".to_owned(),
                                ));
                            }
                        }
                    }
                });
            }
            if !self.initial_solids_mol.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let items: Vec<(String, f64)> = self
                        .initial_solids_mol
                        .iter()
                        .map(|(id, amount)| (id.clone(), *amount))
                        .collect();
                    for (id, amount) in items {
                        let label = phase_choices
                            .iter()
                            .find(|(candidate, _)| candidate == &id)
                            .map(|(_, name)| name.clone())
                            .unwrap_or_else(|| id.clone());
                        ui.small(format!("{label}: {amount:.4e} mol"));
                        if ui.small_button("remove").clicked() {
                            self.initial_solids_mol.remove(&id);
                        }
                    }
                });
            }
            wrapped_small(
                ui,
                "Added pure solids start in the vessel and may dissolve or grow; phases may also precipitate from solution at equilibrium.",
            );
        });
        ui.separator();

        let snapshot = self
            .result
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .cloned();
        let error = self
            .result
            .as_ref()
            .and_then(|result| result.as_ref().err())
            .cloned();

        let wide = ui.available_width() >= 760.0;
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(380.0, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        self.show_vessel_panel(ui, snapshot.as_ref());
                    },
                );
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_width(260.0);
                    self.inspector.show(ui);
                });
            });
        } else {
            self.show_vessel_panel(ui, snapshot.as_ref());
            ui.separator();
            self.inspector.show(ui);
        }
        if let Some(snapshot) = snapshot.as_ref() {
            self.show_phase_summary(ui, snapshot);
        }

        if let Some(error) = error {
            ui.separator();
            wrapped_colored(
                ui,
                Color32::from_rgb(220, 80, 80),
                &format!("Bench error: {error}"),
            );
        }
    }

    fn show_vessel_panel(&mut self, ui: &mut Ui, snapshot: Option<&BenchSnapshot>) {
        let mut scene = VesselScene::new(self.vessel);
        scene.stirring = self.stirring;
        scene.stirring_rpm = self.stirring_rpm;
        scene.heater_on = self.heater_on;
        scene.effects_enabled = self.effects_enabled;
        if let Some(snapshot) = snapshot {
            scene.water_mass_kg = snapshot.water_mass_kg as f32;
            scene.liquid_color = illustrative_liquid_color(snapshot.ph());
            scene.solid_mol = snapshot.precipitate_mol();
            scene.gas_mol = snapshot.gas_mol();
            scene.gas_pressure_pa = snapshot.gas_pressure_pa();
            scene.temperature_k = Some(snapshot.solution.temperature_k);
            scene.footer = Some(if snapshot.has_precipitate() {
                format!("precipitate {:.3e} mol", snapshot.precipitate_mol())
            } else if snapshot.has_bubbles() {
                format!("gas {:.3e} mol", snapshot.gas_mol())
            } else {
                "clear solution".to_owned()
            });
            scene.hover_text = Some(format!(
                "Calculated state [{}]: pH {}, gas {:.3e} mol, solid {:.3e} mol, T {:.2} K, water {:.3} kg",
                snapshot.solution.accuracy.as_str(),
                snapshot
                    .ph()
                    .map(|ph| format!("{ph:.4}"))
                    .unwrap_or_else(|| "unavailable".to_owned()),
                snapshot.gas_mol(),
                snapshot.precipitate_mol(),
                snapshot.solution.temperature_k,
                snapshot.water_mass_kg
            ));
        }
        draw_vessel(ui, &scene);
        ui.horizontal_wrapped(|ui| {
            wrapped_small(
                ui,
                &format!(
                    "{} · stirrer {} rpm{} · heater {} · {}",
                    self.vessel.label(),
                    if self.stirring {
                        self.stirring_rpm as u32
                    } else {
                        0
                    },
                    if self.stirring {
                        if self.stirring_rpm > 0.0 {
                            ""
                        } else {
                            " (0 rpm warning)"
                        }
                    } else {
                        " (off; equilibrium assumes complete mixing)"
                    },
                    if self.heater_on {
                        format!("{} °C setpoint", self.heater_setpoint_c_text.trim())
                    } else {
                        "off".to_owned()
                    },
                    self.heat_mode.label()
                ),
            );
        });
        wrapped_small(
            ui,
            "Schematic effects: liquid colour follows computed pH (illustrative only); white particles = computed solid phase; bubbles = computed gas phase; glow = heater enabled. Not scientific data.",
        );
        if let Some(snapshot) = snapshot {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let ph_text = match snapshot.ph() {
                    Some(ph) => format!(
                        "pH probe: {ph:.4} [{}]",
                        snapshot.solution.accuracy.as_str()
                    ),
                    None => "pH probe: unavailable".to_owned(),
                };
                if ui.button(ph_text).clicked() {
                    self.inspector.select(snapshot.ph_inspector_entry());
                }
                let temp_text = match (
                    snapshot.heat_mode,
                    snapshot.estimated_temperature_k(),
                    snapshot.heat_result(),
                ) {
                    (BenchHeatMode::Adiabatic, Some(temperature), Some(heat)) => format!(
                        "Thermometer: {temperature:.4} K [{}] (condition 298.15 K)",
                        heat.accuracy.as_str()
                    ),
                    _ => "Thermometer: 298.15 K [fixed condition]".to_owned(),
                };
                if ui.button(temp_text).clicked() {
                    self.inspector
                        .select(snapshot.temperature_inspector_entry());
                }
                if let Some(pressure) = snapshot.gas_pressure_pa()
                    && ui
                        .button(format!(
                            "Gas pressure: {pressure:.4e} Pa [{}]",
                            snapshot.solution.accuracy.as_str()
                        ))
                        .clicked()
                    && let Some(entry) = snapshot.gas_inspector_entry()
                {
                    self.inspector.select(entry);
                }
                if snapshot.has_precipitate()
                    && let Some(entry) = snapshot.precipitate_inspector_entry()
                    && ui
                        .button(format!(
                            "Solid: {:.4e} mol [{}]",
                            snapshot.precipitate_mol(),
                            snapshot.solution.accuracy.as_str()
                        ))
                        .clicked()
                {
                    self.inspector.select(entry);
                }
                if let (Some(heat), Some(entry)) =
                    (snapshot.heat_result(), snapshot.heat_inspector_entry())
                    && ui
                        .button(format!(
                            "Heat: ΔH = {:.4} J [{}]",
                            heat.delta_h_j,
                            heat.accuracy.as_str()
                        ))
                        .clicked()
                {
                    self.inspector.select(entry);
                }
            });
            if snapshot.heat_result().is_none() {
                wrapped_small(
                    ui,
                    &format!(
                        "Heat estimate unavailable: {}",
                        snapshot
                            .solution
                            .heat_unavailable_reason
                            .as_deref()
                            .unwrap_or("thermochemical data incomplete")
                    ),
                );
            }
            for warning in &snapshot.solution.warnings {
                wrapped_colored(
                    ui,
                    Color32::from_rgb(220, 150, 40),
                    &format!("Warning: {warning}"),
                );
            }
        }
    }

    fn show_phase_summary(&self, ui: &mut Ui, snapshot: &BenchSnapshot) {
        ui.separator();
        ui.label(RichText::new("Phase simulation summary").strong());
        egui::Frame::group(ui.style()).show(ui, |ui| {
            wrapped_small(
                ui,
                &format!(
                    "Liquid: {:.3} kg water · {} aqueous species · pH {} · I = {:.4} mol/kg",
                    snapshot.water_mass_kg,
                    snapshot.solution.species.len(),
                    snapshot
                        .ph()
                        .map(|ph| format!("{ph:.4}"))
                        .unwrap_or_else(|| "unavailable".to_owned()),
                    snapshot.solution.ionic_strength_mol_per_kg
                ),
            );
            match &snapshot.solution.gas_phase {
                Some(gas) => {
                    let components = gas
                        .components
                        .iter()
                        .map(|component| {
                            format!(
                                "{} {:.4e} mol ({:.4e} Pa)",
                                component.id,
                                component.final_amount_mol,
                                component.partial_pressure_pa
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    wrapped_small(
                        ui,
                        &format!(
                            "Gas (V = {:.4e} m3): P_total = {:.4e} Pa · {components}",
                            gas.volume_m3, gas.total_pressure_pa
                        ),
                    );
                }
                None => wrapped_small(ui, "Gas: no fixed-volume headspace (V = 0)"),
            }
            if snapshot.solution.phases.is_empty() {
                wrapped_small(ui, "Solid: no pure solid phases declared by active model");
            } else {
                let phases = snapshot
                    .solution
                    .phases
                    .iter()
                    .map(|phase| {
                        format!(
                            "{} [{}]: initial {:.4e} → final {:.4e} mol (Δ {:+.4e}, SI {})",
                            phase.name, phase.id,
                            phase.initial_amount_mol,
                            phase.final_amount_mol,
                            phase.change_mol,
                            phase
                                .saturation_index
                                .map(|si| format!("{si:+.3}"))
                                .unwrap_or_else(|| "n/a".to_owned())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                wrapped_small(ui, &format!("Solids: {phases}"));
            }
            wrapped_small(
                ui,
                &format!(
                    "Conditions: {:.2} K ({:.2} °C) · stirring {:.0} rpm · equilibrium assumes complete mixing",
                    snapshot.solution.temperature_k,
                    snapshot.solution.temperature_k - 273.15,
                    snapshot.stirring_rpm
                ),
            );
        });
    }

    fn show_panels(&mut self, ui: &mut Ui, snapshot: &BenchSnapshot, wide: bool) {
        if wide {
            ui.columns(2, |columns| {
                self.show_species_table(&mut columns[0], snapshot);
                self.show_history_graph(&mut columns[1]);
            });
        } else {
            self.show_species_table(ui, snapshot);
            ui.separator();
            self.show_history_graph(ui);
        }
    }

    fn show_species_table(&mut self, ui: &mut Ui, snapshot: &BenchSnapshot) {
        ui.label(RichText::new("Species table").strong());
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(
                TextEdit::singleline(&mut self.species_filter)
                    .hint_text("species id")
                    .desired_width(140.0),
            );
        });
        let filter = self.species_filter.trim().to_ascii_lowercase();
        let rows: Vec<&sim_core::equilibrium::SpeciesResult> = snapshot
            .solution
            .species
            .iter()
            .filter(|species| {
                filter.is_empty() || species.id.to_ascii_lowercase().contains(&filter)
            })
            .collect();
        let mut clicked: Option<String> = None;
        ScrollArea::vertical()
            .id_salt("bench_species_table")
            .max_height(230.0)
            .show(ui, |ui| {
                egui::Grid::new("bench_species_grid")
                    .num_columns(6)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Species");
                        ui.strong("z");
                        ui.strong("molality");
                        ui.strong("gamma");
                        ui.strong("activity");
                        ui.strong("amount/mol");
                        ui.end_row();
                        for species in rows {
                            if ui
                                .selectable_label(false, RichText::new(&species.id).monospace())
                                .clicked()
                            {
                                clicked = Some(species.id.clone());
                            }
                            ui.monospace(format!("{}", species.charge));
                            if species.id == snapshot.solvent_species {
                                ui.monospace("solvent");
                            } else {
                                ui.monospace(format!("{:.5e}", species.molality_mol_per_kg));
                            }
                            ui.monospace(format!("{:.5}", species.activity_coefficient));
                            ui.monospace(format!("{:.5e}", species.activity));
                            ui.monospace(format!("{:.5e}", species.amount_mol));
                            ui.end_row();
                        }
                    });
            });
        if let Some(id) = clicked
            && let Some(entry) = snapshot.species_inspector_entry(&id)
        {
            self.inspector.select(entry);
        }
        if !snapshot.solution.phases.is_empty() {
            for phase in &snapshot.solution.phases {
                ui.small(format!(
                    "Solid {} [{}]: initial {:.6e} mol, final {:.6e} mol, change {:+.6e} mol, SI {}",
                    phase.name,
                    phase.id,
                    phase.initial_amount_mol,
                    phase.final_amount_mol,
                    phase.change_mol,
                    phase
                        .saturation_index
                        .map(|si| format!("{si:+.4}"))
                        .unwrap_or_else(|| "n/a".to_owned())
                ));
            }
        }
        if !snapshot.solution.excluded_species.is_empty() {
            wrapped_small(
                ui,
                &format!(
                    "Excluded (zero element total): {}",
                    snapshot.solution.excluded_species.join(", ")
                ),
            );
        }
        ui.small(format!(
            "Residuals: mass action {:.2e} log10 | phase {:.2e} | gas {:.2e} | max element {:.2e} | charge {:.2e} mol",
            snapshot.solution.residuals.max_mass_action_log10_residual,
            snapshot.solution.residuals.max_phase_equilibrium_log10_residual,
            snapshot.solution.residuals.max_gas_equilibrium_log10_residual,
            snapshot.solution.residuals.max_element_relative_residual,
            snapshot.solution.residuals.charge_balance_mol
        ));
    }

    fn show_history_graph(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Graphs / experiment history").strong());
        ui.horizontal_wrapped(|ui| {
            ui.label("Metric:");
            for metric in HistoryMetric::ALL {
                if ui
                    .selectable_label(self.history_metric == metric, metric.label())
                    .clicked()
                {
                    self.history_metric = metric;
                }
            }
        });
        if self.history.is_empty() {
            ui.label("Run one or more experiments to populate the graph.");
            return;
        }
        draw_history_graph(ui, &self.history, self.history_metric);
        wrapped_small(
            ui,
            &format!(
                "{} observation(s); x-axis: observation step (equilibrium state; physical timing Unknown for equilibrium packs).",
                self.history.len()
            ),
        );
    }
}

fn wrapped_small(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small()).wrap());
}

fn wrapped_colored(ui: &mut Ui, color: Color32, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

fn draw_history_graph(ui: &mut Ui, history: &[BenchHistoryPoint], metric: HistoryMetric) {
    let points: Vec<(f64, f64)> = history
        .iter()
        .filter_map(|point| point.value_for(metric).map(|y| (point.x, y)))
        .collect();
    let width = ui.available_width().clamp(240.0, 520.0);
    let (response, painter) = ui.allocate_painter(vec2(width, 190.0), Sense::hover());
    let rect = response.rect;
    let plot = Rect::from_min_max(
        pos2(rect.left() + 52.0, rect.top() + 12.0),
        pos2(rect.right() - 12.0, rect.bottom() - 30.0),
    );
    painter.rect_filled(rect, 4.0, Color32::from_rgb(30, 34, 40));
    painter.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0, Color32::from_gray(110)),
        StrokeKind::Inside,
    );
    if points.is_empty() {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "no values for this metric yet",
            FontId::proportional(12.0),
            Color32::from_gray(160),
        );
        return;
    }
    let x_min = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let x_max = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let y_min = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let y_max = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let x_span = if (x_max - x_min).abs() < 1.0e-12 {
        1.0
    } else {
        x_max - x_min
    };
    let y_span = if (y_max - y_min).abs() < 1.0e-12 {
        y_max.abs().max(1.0) * 0.1
    } else {
        y_max - y_min
    };
    let x_pad = x_span * 0.05;
    let y_pad = y_span * 0.08;
    let x0 = x_min - x_pad;
    let x1 = x_max + x_pad;
    let y0 = y_min - y_pad;
    let y1 = y_max + y_pad;
    let map_x = |x: f64| -> f32 { plot.left() + ((x - x0) / (x1 - x0)) as f32 * plot.width() };
    let map_y = |y: f64| -> f32 { plot.bottom() - ((y - y0) / (y1 - y0)) as f32 * plot.height() };
    // Grid lines
    for index in 0..=4 {
        let f = index as f32 / 4.0;
        let y = plot.bottom() - f * plot.height();
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 130, 145, 70)),
        );
        let value = y0 + f as f64 * (y1 - y0);
        painter.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{value:.4e}"),
            FontId::monospace(10.0),
            Color32::from_gray(180),
        );
    }
    // Line
    let line_color = match metric {
        HistoryMetric::Ph => Color32::from_rgb(110, 200, 255),
        HistoryMetric::Temperature => Color32::from_rgb(255, 180, 90),
        HistoryMetric::Precipitate => Color32::from_rgb(235, 235, 220),
        HistoryMetric::Gas => Color32::from_rgb(140, 230, 170),
    };
    for pair in points.windows(2) {
        painter.line_segment(
            [
                pos2(map_x(pair[0].0), map_y(pair[0].1)),
                pos2(map_x(pair[1].0), map_y(pair[1].1)),
            ],
            Stroke::new(2.0, line_color),
        );
    }
    for &(x, y) in &points {
        painter.circle_filled(pos2(map_x(x), map_y(y)), 3.2, line_color);
    }
    painter.text(
        pos2(plot.center().x, rect.bottom() - 4.0),
        Align2::CENTER_BOTTOM,
        history
            .last()
            .map(|point| point.x_label.as_str())
            .unwrap_or("x"),
        FontId::proportional(10.5),
        Color32::from_gray(185),
    );
    painter.text(
        pos2(rect.left() + 4.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        metric.short_label(),
        FontId::proportional(11.0),
        Color32::from_gray(200),
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::packs::{M6_LAB_PACK_KEY, embedded_pack};
    use sim_core::AccuracyLabel;
    use sim_data::load_json;

    fn lab_pack() -> DataPack {
        let descriptor = embedded_pack(M6_LAB_PACK_KEY).unwrap();
        load_json(descriptor.json).unwrap()
    }

    fn prepared(pack: &DataPack) -> PreparedEquilibrium {
        prepare_equilibrium_pack(pack).unwrap()
    }

    fn base_request() -> BenchRequest {
        BenchRequest {
            water_mass_kg: 1.0,
            doses: Vec::new(),
            headspace_volume_m3: 0.001,
            initial_co2_gas_mol: 0.0,
            initial_o2_gas_mol: 0.0,
            extra_initial_gases_mol: BTreeMap::new(),
            initial_solids_mol: BTreeMap::new(),
            stirring_rpm: 600.0,
            heat_mode: BenchHeatMode::Isothermal,
            heater_on: false,
            heater_setpoint_k: 298.15,
        }
    }

    fn bench_state() -> BenchState {
        let pack = lab_pack();
        BenchState::new(Some(Arc::new(pack)), None)
    }

    fn dose(formula: &str, amount_mol: f64) -> BenchDose {
        BenchDose {
            formula: formula.to_owned(),
            amount_mol,
        }
    }

    #[test]
    fn full_lab_agcl_recipe_produces_precipitate_and_ph() {
        let pack = lab_pack();
        let model = prepared(&pack);
        let mut request = base_request();
        request.doses = vec![dose("AgNO3", 0.001), dose("NaCl", 0.001)];
        let snapshot = run_bench_experiment(&pack, &model, &request).unwrap();
        assert!(snapshot.solution.residuals.converged);
        assert!(snapshot.has_precipitate());
        assert!((snapshot.precipitate_mol() - 9.858_434e-4).abs() < 1.0e-9);
        let ph = snapshot.ph().unwrap();
        assert!((ph - 7.02).abs() < 0.05, "pH = {ph}");
        assert_eq!(
            snapshot.precipitate_inspector_entry().unwrap().accuracy,
            "calculated"
        );
    }

    #[test]
    fn full_lab_free_mixture_combines_acid_precipitation_co2_and_redox() {
        let pack = lab_pack();
        let model = prepared(&pack);
        let mut request = base_request();
        request.doses = vec![
            dose("CH3COOH", 0.01),
            dose("AgNO3", 0.001),
            dose("NaCl", 0.001),
            dose("FeCl2", 0.0001),
        ];
        request.initial_co2_gas_mol = 0.005;
        request.initial_o2_gas_mol = 0.0002;
        request.headspace_volume_m3 = 0.001;
        let snapshot = run_bench_experiment(&pack, &model, &request).unwrap();
        assert!(snapshot.solution.residuals.converged);
        assert!(snapshot.has_precipitate());
        // Organic carbon remains in the acetic acid/acetate family, not in
        // inorganic carbon: the C_org pool must close to 0.01*2 mol C atoms.
        let organic_c: f64 = snapshot
            .solution
            .species
            .iter()
            .filter(|item| matches!(item.id.as_str(), "CH3COOH" | "CH3COO-"))
            .map(|item| item.amount_mol * 2.0)
            .sum();
        assert!((organic_c - 0.02).abs() < 1.0e-8, "organic C = {organic_c}");
        // Acetic acid is a weak acid; pH should be less than 7 and > 2.
        let ph = snapshot.ph().unwrap();
        assert!(ph > 2.0 && ph < 7.0, "pH = {ph}");
        assert!(snapshot.gas_pressure_pa().unwrap() > 0.0);
        // Element balances include separate C and C_org components.
        for element in ["C", "C_org", "Ag", "Fe"] {
            let balance = snapshot
                .solution
                .residuals
                .element_balances
                .get(element)
                .unwrap_or_else(|| panic!("missing balance {element}"));
            assert!(balance.relative_residual < 1.0e-9, "{element}: {balance:?}");
        }
    }

    #[test]
    fn full_lab_titration_recipe_and_history_use_same_vessel() {
        let mut state = bench_state();
        state.load_example(LabExample::AceticAcidTitration, true);
        assert_eq!(state.history.len(), 1);
        let initial_ph = state.snapshot().unwrap().ph().unwrap();
        assert!((initial_ph - 2.88).abs() < 0.05, "acid pH = {initial_ph}");
        state.reagent_formula = "NaOH".to_owned();
        state.amount_text = "0.05".to_owned();
        state.add_current_dose(true);
        assert_eq!(state.history.len(), 2);
        assert!(state.history[1].ph.unwrap() > initial_ph + 1.0);
        state.amount_text = "0.05".to_owned();
        state.add_current_dose(true);
        assert!(state.snapshot().unwrap().ph().unwrap() > state.history[1].ph.unwrap());
    }

    #[test]
    fn full_lab_co2_and_oxygen_heat_modes_and_bubbles() {
        let pack = lab_pack();
        let model = prepared(&pack);
        let mut request = base_request();
        request.initial_co2_gas_mol = 0.01;
        let isothermal = run_bench_experiment(&pack, &model, &request).unwrap();
        assert!(isothermal.has_bubbles());
        assert!((isothermal.ph().unwrap() - 4.3467).abs() < 0.01);
        let heat = isothermal.heat_result().unwrap();
        assert_eq!(heat.accuracy, AccuracyLabel::Estimated);
        assert!((heat.delta_h_j - (-91.512_4)).abs() < 0.01);
        assert!((isothermal.gas_pressure_pa().unwrap() - 13_385.78).abs() < 1.0);

        request.heat_mode = BenchHeatMode::Adiabatic;
        let adiabatic = run_bench_experiment(&pack, &model, &request).unwrap();
        let temperature = adiabatic.estimated_temperature_k().unwrap();
        assert!(
            (temperature - 298.171_88).abs() < 1.0e-3,
            "T = {temperature}"
        );
        assert_eq!(
            adiabatic.temperature_inspector_entry().accuracy,
            "estimated"
        );

        // Fe/O2 redox recipe runs in the same unified lab model.
        let mut fe_request = base_request();
        fe_request.heat_mode = BenchHeatMode::Isothermal;
        fe_request.doses = vec![dose("FeCl2", 0.001)];
        fe_request.headspace_volume_m3 = 0.0001;
        fe_request.initial_co2_gas_mol = 0.0;
        fe_request.initial_o2_gas_mol = 0.001;
        let fe = run_bench_experiment(&pack, &model, &fe_request).unwrap();
        assert!(fe.solution.residuals.converged);
        let ph = fe.ph().unwrap();
        assert!((ph - 3.45).abs() < 0.01, "Fe/O2 pH = {ph}");
        let fe3 = fe
            .solution
            .species
            .iter()
            .find(|item| item.id == "Fe+3")
            .unwrap()
            .molality_mol_per_kg;
        assert!((fe3 - 3.79e-5).abs() / 3.79e-5 < 0.05, "Fe+3 = {fe3}");
    }

    #[test]
    fn full_lab_calcium_hydroxide_potassium_hydroxide_and_hf_are_available() {
        let pack = lab_pack();
        let model = prepared(&pack);

        let mut ca_request = base_request();
        ca_request.doses = vec![dose("Ca(OH)2", 0.01)];
        let calcium = run_bench_experiment(&pack, &model, &ca_request).unwrap();
        assert!(calcium.solution.residuals.converged);
        let ph = calcium.ph().unwrap();
        assert!((ph - 12.1965).abs() < 0.01, "Ca(OH)2 pH = {ph}");
        let caoh = calcium
            .solution
            .species
            .iter()
            .find(|item| item.id == "CaOH+")
            .unwrap();
        assert!(
            (caoh.molality_mol_per_kg - 1.402_665e-3).abs() / 1.402_665e-3 < 0.02,
            "CaOH+ = {}",
            caoh.molality_mol_per_kg
        );

        let mut k_request = base_request();
        k_request.doses = vec![dose("KOH", 0.01)];
        let potassium = run_bench_experiment(&pack, &model, &k_request).unwrap();
        assert!(potassium.solution.residuals.converged);
        let ph = potassium.ph().unwrap();
        assert!((ph - 11.9502).abs() < 0.01, "KOH pH = {ph}");
        let k_plus = potassium
            .solution
            .species
            .iter()
            .find(|item| item.id == "K+")
            .unwrap();
        assert!((k_plus.molality_mol_per_kg - 0.01).abs() < 1.0e-6);

        let mut hf_request = base_request();
        hf_request.doses = vec![dose("HF", 0.1)];
        let fluoride = run_bench_experiment(&pack, &model, &hf_request).unwrap();
        assert!(fluoride.solution.residuals.converged);
        let ph = fluoride.ph().unwrap();
        assert!((ph - 2.0534).abs() < 0.01, "HF pH = {ph}");
        let hf = fluoride
            .solution
            .species
            .iter()
            .find(|item| item.id == "HF")
            .unwrap();
        assert!((hf.molality_mol_per_kg - 0.087_739_78).abs() < 5.0e-4);
        let hf2 = fluoride
            .solution
            .species
            .iter()
            .find(|item| item.id == "HF2-")
            .unwrap();
        assert!((hf2.molality_mol_per_kg - 2.466_640e-3).abs() < 5.0e-5);
    }

    #[test]
    fn full_lab_calcite_and_fluorite_phases_are_available() {
        let pack = lab_pack();
        let model = prepared(&pack);

        // 0.01 mol CaCl2 + 0.02 mol NaF is also a regression case for the
        // solver retrying alternate initial guesses after a singular Jacobian.
        let mut fluorite_request = base_request();
        fluorite_request.doses = vec![dose("CaCl2", 0.01), dose("NaF", 0.02)];
        let fluorite = run_bench_experiment(&pack, &model, &fluorite_request).unwrap();
        assert!(fluorite.solution.residuals.converged);
        let phase = fluorite
            .solution
            .phases
            .iter()
            .find(|phase| phase.id == "fluorite")
            .unwrap();
        assert!(
            (phase.final_amount_mol - 9.754_289e-3).abs() < 1.0e-5,
            "fluorite = {}",
            phase.final_amount_mol
        );

        let mut calcite_request = base_request();
        calcite_request.doses = vec![dose("CaCl2", 0.01), dose("Na2CO3", 0.01)];
        let calcite = run_bench_experiment(&pack, &model, &calcite_request).unwrap();
        assert!(calcite.solution.residuals.converged);
        let phase = calcite
            .solution
            .phases
            .iter()
            .find(|phase| phase.id == "calcite")
            .unwrap();
        assert!(
            (phase.final_amount_mol - 9.831_428e-3).abs() < 1.0e-5,
            "calcite = {}",
            phase.final_amount_mol
        );
    }

    #[test]
    fn full_lab_rejects_unsupported_elements_and_carbon_species_explicitly() {
        let mut state = bench_state();
        state.reagent_formula = "H2SO4".to_owned();
        state.amount_text = "0.01".to_owned();
        state.add_current_dose(true);
        let error = state
            .result
            .as_ref()
            .and_then(|result| result.as_ref().err())
            .unwrap();
        assert!(error.contains("no approved thermodynamic data"), "{error}");
        assert!(error.contains('S'), "{error}");
        assert!(state.doses.is_empty());
        assert!(state.snapshot().is_none());

        state.reagent_formula = "C6H12O6".to_owned();
        state.add_current_dose(true);
        let error = state
            .result
            .as_ref()
            .and_then(|result| result.as_ref().err())
            .unwrap();
        assert!(error.contains("carbon-bearing reagent"), "{error}");
        assert!(state.doses.is_empty());
    }

    fn auto_pack(catalog_key: &str, elements: &[&str]) -> DataPack {
        let descriptor = crate::packs::EMBEDDED_CATALOGS
            .iter()
            .find(|catalog| catalog.key == catalog_key)
            .unwrap();
        let catalog = crate::packs::load_embedded_catalog(descriptor).unwrap();
        let elements: Vec<String> = elements.iter().map(|value| (*value).to_owned()).collect();
        sim_data::build_model_from_catalog(
            &catalog,
            &elements,
            &sim_data::ModelBuildOptions::default(),
        )
        .unwrap()
        .pack
    }

    #[test]
    fn full_lab_interactive_heating_solids_gases_and_stirring() {
        let pack = auto_pack("catalog-phreeqc", &["H", "O", "Ca", "C", "Cl"]);
        let model = prepared(&pack);

        // Heating above 25 C works on automatically assembled Davies models as
        // an explicit estimated extrapolation over the declared 273.15-372.7 K
        // range (capped below the 0.1 MPa boiling point).
        let mut hot = base_request();
        hot.heater_on = true;
        hot.heater_setpoint_k = 323.15;
        hot.stirring_rpm = 1200.0;
        let hot_snapshot = run_bench_experiment(&pack, &model, &hot).unwrap();
        assert!(hot_snapshot.solution.residuals.converged);
        assert!((hot_snapshot.solution.temperature_k - 323.15).abs() < 1.0e-9);
        assert!((hot_snapshot.requested_temperature_k - 323.15).abs() < 1.0e-9);
        assert_eq!(hot_snapshot.stirring_rpm, 1200.0);
        let ph = hot_snapshot.ph().unwrap();
        assert!(ph > 6.0 && ph < 7.0, "heated water pH = {ph}");
        assert!(
            hot_snapshot
                .assumptions_text()
                .contains("IAPWS-derived activity parameters")
        );
        assert!(hot_snapshot.assumptions_text().contains("1200 rpm"));

        // Solid dosing plus acid generates CO2 into a fixed-volume headspace.
        let calcite = model
            .model
            .phases
            .iter()
            .find(|phase| phase.name == "Calcite")
            .unwrap();
        let mut reaction = base_request();
        reaction.doses = vec![dose("HCl", 0.002)];
        reaction
            .initial_solids_mol
            .insert(calcite.id.clone(), 0.001);
        reaction.headspace_volume_m3 = 0.001;
        let snapshot = run_bench_experiment(&pack, &model, &reaction).unwrap();
        assert!(snapshot.solution.residuals.converged);
        assert!(snapshot.gas_mol() > 1.0e-4, "gas = {}", snapshot.gas_mol());
        let gas = snapshot.solution.gas_phase.as_ref().unwrap();
        let co2 = gas
            .components
            .iter()
            .find(|component| component.id == "co2_gas")
            .unwrap();
        assert!(
            co2.final_amount_mol > 1.0e-4,
            "CO2 = {}",
            co2.final_amount_mol
        );
        let calcite_after = snapshot
            .solution
            .phases
            .iter()
            .find(|phase| phase.name == "Calcite")
            .unwrap();
        assert!(calcite_after.final_amount_mol < 0.0002);
        assert!(calcite_after.change_mol < -0.0008);

        // Pitzer parameters are restricted to 298.15 K and return an explicit
        // range error when heated in the bench.
        let pitzer_pack = auto_pack("catalog-pitzer", &["H", "O", "Na", "Cl"]);
        let pitzer_model = prepared(&pitzer_pack);
        let error = run_bench_experiment(&pitzer_pack, &pitzer_model, &hot).unwrap_err();
        assert!(
            error.contains("temperature") || error.contains("Temperature"),
            "{error}"
        );
        assert!(error.contains("298.15"), "{error}");
    }

    #[test]
    fn full_lab_dosing_heater_and_invalid_formula_validation() {
        let amount = compute_dose_mol(DoseMode::Concentration, "0", "1.0", "2.0").unwrap();
        assert!((amount - 0.002).abs() < 1.0e-15);
        let direct = compute_dose_mol(DoseMode::Amount, "0.001", "0", "0").unwrap();
        assert!((direct - 0.001).abs() < 1.0e-15);
        assert!(compute_dose_mol(DoseMode::Amount, "-1", "0", "0").is_err());
        assert!(compute_dose_mol(DoseMode::Concentration, "0", "1.0", "0").is_err());

        let pack = lab_pack();
        let model = prepared(&pack);
        let mut request = base_request();
        request.heater_on = true;
        request.heater_setpoint_k = 303.15;
        let error = run_bench_experiment(&pack, &model, &request).unwrap_err();
        assert!(error.contains("valid at 298.15 K"), "{error}");
        request.heater_setpoint_k = 298.15;
        assert!(run_bench_experiment(&pack, &model, &request).is_ok());

        let mut state = bench_state();
        state.reagent_formula = "not a formula".to_owned();
        state.add_current_dose(false);
        assert!(
            state
                .result
                .as_ref()
                .and_then(|result| result.as_ref().err())
                .unwrap()
                .contains("invalid")
        );
        state.reagent_formula = "Xx".to_owned();
        state.add_current_dose(true);
        assert!(state.snapshot().is_none());
        assert!(
            state
                .result
                .as_ref()
                .and_then(|result| result.as_ref().err())
                .is_some()
        );
    }
}
