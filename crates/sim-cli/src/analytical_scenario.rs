//! Analytical titration scenarios and report formatting for the CLI.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sim_core::analytical::{
    EndpointObservation, GravimetricInput, GravimetricResult, IndicatorState, Measurement,
    TitrationCurve, TitrationSettings, calculate_gravimetric_mass, endpoint_volume_from_ph_curve,
    indicator_speciation_by_id, infer_unknown_concentration, simulate_titration,
    stoichiometric_equivalence_volume,
};
use sim_core::equilibrium::solve_equilibrium;
use sim_data::{DataPack, build_aqueous_input_for_pack, prepare_equilibrium_pack};

/// Analytical titration scenario schema version.
pub const ANALYTICAL_SCENARIO_SCHEMA_VERSION: u32 = 1;

/// Hidden simulation truth. This is used only to prepare the true sample;
/// it is never supplied to the inference function.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenTrueSample {
    /// Analyte formula (for example `HCl` or `CH3COOH`).
    pub analyte_formula: String,
    /// Hidden true analyte concentration in mol/L.
    pub concentration_mol_per_l: f64,
    /// Balanced stoichiometric ratio `n(analyte) / n(titrant)` (1 for HCl + NaOH).
    pub analyte_mol_per_titrant_mol: f64,
}

/// Titrant specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitrantSpec {
    /// Titrant formula (for example `NaOH`).
    pub formula: String,
    /// Standardized titrant concentration in mol/L.
    pub concentration_mol_per_l: f64,
    /// User-defined solvent water mass per litre of titrant, when tracked.
    /// If omitted, titrant-solvent dilution is neglected and reported.
    #[serde(default)]
    pub solvent_water_kg_per_l: Option<f64>,
    /// Optional titrant-concentration standard uncertainty in mol/L.
    #[serde(default)]
    pub concentration_uncertainty_mol_per_l: Option<f64>,
}

/// Headless acid–base/potentiometric titration scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalyticalTitrationScenario {
    /// Schema version; must equal [`ANALYTICAL_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal.
    pub pressure_pa: f64,
    /// Initial solvent water mass in kilograms.
    pub initial_water_mass_kg: f64,
    /// Sample aliquot volume in millilitres.
    pub sample_volume_ml: f64,
    /// Optional sample-volume standard uncertainty in millilitres.
    #[serde(default)]
    pub sample_volume_uncertainty_ml: Option<f64>,
    /// Hidden true sample used to create the simulated sample.
    pub hidden_true: HiddenTrueSample,
    /// Titrant identity/concentration.
    pub titrant: TitrantSpec,
    /// Maximum dispensed titrant volume in millilitres.
    pub max_volume_ml: f64,
    /// Titration volume step in millilitres.
    pub step_volume_ml: f64,
    /// Standard deviation of simulated pH-electrode noise (pH units).
    #[serde(default)]
    pub ph_noise_sigma: f64,
    /// Seed for deterministic pH-electrode noise.
    #[serde(default)]
    pub seed: u64,
    /// Optional indicator id requested for endpoint observation. No indicator
    /// is approved yet, so any requested id is reported as Unknown.
    #[serde(default)]
    pub indicator: Option<String>,
}

/// Complete headless titration result.
#[derive(Debug, Clone, PartialEq)]
pub struct TitrationReport {
    /// Simulated curve.
    pub curve: TitrationCurve,
    /// Potentiometric endpoint observation, if analysis succeeded.
    pub endpoint: Result<EndpointObservation, String>,
    /// Inferred unknown concentration from the endpoint only.
    pub inferred: Result<Measurement, String>,
    /// Independent stoichiometric equivalence volume from the hidden true
    /// sample, reported separately from endpoint/inference.
    pub equivalence_volume_ml: Result<f64, String>,
    /// Requested indicator state (Unknown when unsourced).
    pub indicator: Option<IndicatorState>,
    /// Hidden simulation truth, kept separate from inferred result.
    pub hidden_true_concentration_mol_per_l: f64,
    /// Extra warnings collected by the CLI adapter.
    pub warnings: Vec<String>,
}

/// Parse a titration scenario from TOML.
pub fn parse_analytical_scenario_toml(input: &str) -> Result<AnalyticalTitrationScenario, String> {
    toml::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

/// Parse a titration scenario from JSON.
pub fn parse_analytical_scenario_json(input: &str) -> Result<AnalyticalTitrationScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

/// Run one titration scenario against a prepared equilibrium data pack.
pub fn run_titration_scenario(
    scenario: &AnalyticalTitrationScenario,
    pack: &DataPack,
) -> Result<TitrationReport, String> {
    if scenario.schema_version != ANALYTICAL_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported analytical scenario schema version {}; expected {}",
            scenario.schema_version, ANALYTICAL_SCENARIO_SCHEMA_VERSION
        ));
    }
    if !scenario.hidden_true.concentration_mol_per_l.is_finite()
        || scenario.hidden_true.concentration_mol_per_l < 0.0
    {
        return Err(
            "hidden_true.concentration_mol_per_l must be finite and non-negative".to_owned(),
        );
    }
    if scenario.hidden_true.analyte_formula.trim().is_empty()
        || scenario.titrant.formula.trim().is_empty()
    {
        return Err("analyte and titrant formulas must not be empty".to_owned());
    }
    if let Some(water) = scenario.titrant.solvent_water_kg_per_l
        && (!water.is_finite() || water < 0.0)
    {
        return Err("titrant.solvent_water_kg_per_l must be finite and non-negative".to_owned());
    }
    let prepared = prepare_equilibrium_pack(pack)?;
    let sample_moles =
        scenario.hidden_true.concentration_mol_per_l * scenario.sample_volume_ml / 1000.0;
    let titrant_concentration = scenario.titrant.concentration_mol_per_l;
    let initial_water = scenario.initial_water_mass_kg;
    let solvent_per_l = scenario.titrant.solvent_water_kg_per_l;
    let mut build = |volume_ml: f64| {
        let titrant_moles = titrant_concentration * volume_ml / 1000.0;
        let mut additions = Vec::new();
        if sample_moles > 0.0 {
            additions.push((scenario.hidden_true.analyte_formula.clone(), sample_moles));
        }
        if titrant_moles > 0.0 {
            additions.push((scenario.titrant.formula.clone(), titrant_moles));
        }
        let water_mass_kg = initial_water + solvent_per_l.unwrap_or(0.0) * volume_ml / 1000.0;
        build_aqueous_input_for_pack(
            pack,
            scenario.temperature_k,
            scenario.pressure_pa,
            water_mass_kg,
            &additions,
            &[],
            0.0,
            &[],
        )
    };
    let settings = TitrationSettings {
        titrant_concentration_mol_per_l: titrant_concentration,
        initial_sample_volume_ml: scenario.sample_volume_ml,
        max_volume_ml: scenario.max_volume_ml,
        step_volume_ml: scenario.step_volume_ml,
        ph_noise_sigma: scenario.ph_noise_sigma,
        noise_seed: scenario.seed,
    };
    let mut curve = simulate_titration(
        &prepared.model,
        prepared.activity.as_ref(),
        &settings,
        &mut build,
    )
    .map_err(|error| error.to_string())?;
    let mut warnings = Vec::new();
    if solvent_per_l.is_none() {
        warnings.push(
            "titrant solvent water mass per litre was not supplied; dilution by titrant solvent was neglected (Estimated)."
                .to_owned(),
        );
        curve.warnings.push(
            "titrant solvent water mass per litre was not supplied; dilution by titrant solvent was neglected (Estimated)."
                .to_owned(),
        );
    }
    let endpoint = endpoint_volume_from_ph_curve(&curve).map_err(|error| error.to_string());
    let inferred = endpoint
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|endpoint| {
            infer_unknown_concentration(
                endpoint,
                titrant_concentration,
                scenario.sample_volume_ml,
                scenario.hidden_true.analyte_mol_per_titrant_mol,
                scenario.titrant.concentration_uncertainty_mol_per_l,
                scenario.sample_volume_uncertainty_ml,
            )
            .map_err(|error| error.to_string())
        });
    let equivalence_volume_ml = stoichiometric_equivalence_volume(
        sample_moles,
        titrant_concentration,
        scenario.hidden_true.analyte_mol_per_titrant_mol,
    )
    .map_err(|error| error.to_string());
    let endpoint_ph = endpoint.as_ref().ok().and_then(|endpoint| {
        curve
            .points
            .iter()
            .min_by(|a, b| {
                (a.volume_ml - endpoint.endpoint_volume_ml)
                    .abs()
                    .partial_cmp(&(b.volume_ml - endpoint.endpoint_volume_ml).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|point| point.observed_ph)
    });
    let indicator = scenario
        .indicator
        .as_ref()
        .map(|id| indicator_speciation_by_id(&[], id, endpoint_ph.unwrap_or(7.0)));
    Ok(TitrationReport {
        curve,
        endpoint,
        inferred,
        equivalence_volume_ml,
        indicator,
        hidden_true_concentration_mol_per_l: scenario.hidden_true.concentration_mol_per_l,
        warnings,
    })
}

/// Format a headless titration report.
pub fn format_titration_report(
    pack: &DataPack,
    scenario_path: &str,
    scenario: &AnalyticalTitrationScenario,
    report: &TitrationReport,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab analytical titration report");
    let _ = writeln!(out, "scenario: {scenario_path}");
    let _ = writeln!(out, "data pack: {} ({})", pack.pack.id, pack.pack.licence);
    let _ = writeln!(out, "method: {}", report.curve.method);
    let _ = writeln!(
        out,
        "conditions: T={} K, P={} Pa; sample={} mL; titrant={} M {}; dispensed step={} mL, max={} mL",
        scenario.temperature_k,
        scenario.pressure_pa,
        scenario.sample_volume_ml,
        scenario.titrant.concentration_mol_per_l,
        scenario.titrant.formula,
        scenario.step_volume_ml,
        scenario.max_volume_ml
    );
    let _ = writeln!(
        out,
        "accuracy: {} | converged: {} | max element residual: {:.3e} | max charge residual: {:.3e} mol",
        report.curve.accuracy.as_str(),
        report.curve.all_converged,
        report.curve.max_element_relative_residual,
        report.curve.max_charge_balance_mol
    );
    let _ = writeln!(out, "points: {}", report.curve.points.len());
    for point in &report.curve.points {
        let _ = writeln!(
            out,
            "  V={:.6} mL  true_pH={:.6}  observed_pH={:.6}  accuracy={}  converged={}  element_res={:.2e}  charge_res={:.2e} mol  iterations={}",
            point.volume_ml,
            point.true_ph,
            point.observed_ph,
            point.accuracy.as_str(),
            point.converged,
            point.max_element_relative_residual,
            point.charge_balance_mol,
            point.iterations
        );
    }
    match &report.endpoint {
        Ok(endpoint) => {
            let _ = writeln!(
                out,
                "endpoint: {:.6} mL (uncertainty {} mL, accuracy {}) — {}",
                endpoint.endpoint_volume_ml,
                endpoint
                    .volume_uncertainty_ml
                    .map_or_else(|| "Unknown".to_owned(), |u| format!("±{u:.6}")),
                endpoint.accuracy.as_str(),
                endpoint.method
            );
            for warning in &endpoint.warnings {
                let _ = writeln!(out, "endpoint warning: {warning}");
            }
        }
        Err(error) => {
            let _ = writeln!(out, "endpoint: Unknown ({error})");
        }
    }
    match &report.equivalence_volume_ml {
        Ok(volume) => {
            let _ = writeln!(
                out,
                "equivalence (independent stoichiometry, hidden truth): {volume:.6} mL"
            );
        }
        Err(error) => {
            let _ = writeln!(out, "equivalence: Unknown ({error})");
        }
    }
    match &report.inferred {
        Ok(measurement) => {
            let _ = writeln!(
                out,
                "inferred concentration (from endpoint only): {} {} ± {} [{}]",
                measurement
                    .value
                    .map_or_else(|| "Unknown".to_owned(), |v| format!("{v:.9}")),
                measurement.unit,
                measurement
                    .uncertainty
                    .map_or_else(|| "Unknown".to_owned(), |u| format!("{u:.9}")),
                measurement.accuracy.as_str()
            );
            for assumption in &measurement.assumptions {
                let _ = writeln!(out, "inference assumption: {assumption}");
            }
            for warning in &measurement.warnings {
                let _ = writeln!(out, "inference warning: {warning}");
            }
        }
        Err(error) => {
            let _ = writeln!(out, "inferred concentration: Unknown ({error})");
        }
    }
    let _ = writeln!(
        out,
        "hidden true concentration (simulation truth, not used in inference): {:.9} mol/L",
        report.hidden_true_concentration_mol_per_l
    );
    match &report.indicator {
        None => {
            let _ = writeln!(out, "indicator: not requested");
        }
        Some(IndicatorState::Known {
            indicator_id,
            ph,
            fractions,
            status,
            source,
            accuracy,
        }) => {
            let fractions_text = fractions
                .iter()
                .map(|fraction| format!("f{}={:.4}", fraction.form, fraction.fraction))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "indicator {indicator_id} at pH {ph:.6}: {fractions_text} [{status:?}, {accuracy}, source: {source}]"
            );
        }
        Some(IndicatorState::Unknown {
            indicator_id,
            reason,
        }) => {
            let _ = writeln!(out, "indicator {indicator_id}: Unknown ({reason})");
        }
    }
    for warning in &report.curve.warnings {
        let _ = writeln!(out, "warning: {warning}");
    }
    for warning in &report.warnings {
        let _ = writeln!(out, "warning: {warning}");
    }
    for assumption in &report.curve.assumptions {
        let _ = writeln!(out, "assumption: {assumption}");
    }
    out
}

/// One reagent addition for a gravimetric precipitation scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GravimetryReagent {
    /// Neutral reagent formula.
    pub formula: String,
    /// Added amount in moles.
    pub amount_mol: f64,
}

/// Headless precipitation + gravimetric analysis scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GravimetryScenario {
    /// Schema version; must equal [`ANALYTICAL_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal.
    pub pressure_pa: f64,
    /// Solvent water mass in kilograms.
    pub water_mass_kg: f64,
    /// Neutral reagent additions forming the sample.
    pub additions: Vec<GravimetryReagent>,
    /// Solid phase identifier to weigh.
    pub phase_id: String,
    /// Molar mass of the weighed phase in kg/mol (user/sourced record).
    pub molar_mass_kg_per_mol: f64,
    /// Optional molar-mass standard uncertainty in kg/mol.
    #[serde(default)]
    pub molar_mass_uncertainty_kg_per_mol: Option<f64>,
    /// Solid lost by dissolution in filtrate/wash, in moles.
    #[serde(default)]
    pub soluble_loss_mol: f64,
    /// Fraction transferred to the weighing vessel (0..=1).
    #[serde(default = "default_transfer_recovery")]
    pub transfer_recovery_fraction: f64,
    /// Co-precipitated/occluded impurity mass in kg.
    #[serde(default)]
    pub coprecipitated_mass_kg: f64,
    /// Residual moisture/volatile mass after drying in kg.
    #[serde(default)]
    pub residual_moisture_mass_kg: f64,
    /// Fraction of target solid lost/decomposed during drying (0..=1).
    #[serde(default)]
    pub drying_decomposition_fraction: f64,
    /// Optional balance resolution in kg.
    #[serde(default)]
    pub balance_resolution_kg: Option<f64>,
    /// Optional balance standard uncertainty in kg.
    #[serde(default)]
    pub balance_uncertainty_kg: Option<f64>,
}

fn default_transfer_recovery() -> f64 {
    1.0
}

/// Complete precipitation/gravimetry result.
#[derive(Debug, Clone, PartialEq)]
pub struct GravimetryReport {
    /// Equilibrium solid amount in moles, if the phase exists in the model.
    pub precipitate_mol: f64,
    /// Equilibrium saturation index of the target phase, if available.
    pub saturation_index: Option<f64>,
    /// Gravimetric calculation result.
    pub gravimetric: GravimetricResult,
    /// Converged equilibrium solve.
    pub converged: bool,
    /// Maximum relative element residual.
    pub max_element_relative_residual: f64,
    /// Charge-balance residual in moles of elementary charge.
    pub charge_balance_mol: f64,
    /// Total solid amount reported by the equilibrium solve.
    pub total_solid_mol: f64,
    /// Additional warnings from the CLI adapter.
    pub warnings: Vec<String>,
}

/// Parse a gravimetry scenario from TOML.
pub fn parse_gravimetry_scenario_toml(input: &str) -> Result<GravimetryScenario, String> {
    toml::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

/// Parse a gravimetry scenario from JSON.
pub fn parse_gravimetry_scenario_json(input: &str) -> Result<GravimetryScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("scenario parse error: {error}"))
}

/// Run a precipitation equilibrium solve followed by gravimetric mass
/// calculation.
pub fn run_gravimetry_scenario(
    scenario: &GravimetryScenario,
    pack: &DataPack,
) -> Result<GravimetryReport, String> {
    if scenario.schema_version != ANALYTICAL_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported analytical scenario schema version {}; expected {}",
            scenario.schema_version, ANALYTICAL_SCENARIO_SCHEMA_VERSION
        ));
    }
    if scenario.additions.is_empty() {
        return Err("gravimetry scenario requires at least one reagent addition".to_owned());
    }
    let additions: Vec<(String, f64)> = scenario
        .additions
        .iter()
        .map(|addition| (addition.formula.clone(), addition.amount_mol))
        .collect();
    let prepared = prepare_equilibrium_pack(pack)?;
    let input = build_aqueous_input_for_pack(
        pack,
        scenario.temperature_k,
        scenario.pressure_pa,
        scenario.water_mass_kg,
        &additions,
        &[],
        0.0,
        &[],
    )?;
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input)
        .map_err(|error| format!("equilibrium calculation failed: {error}"))?;
    let phase = solution
        .phases
        .iter()
        .find(|phase| phase.id == scenario.phase_id)
        .ok_or_else(|| {
            format!(
                "phase `{}` is not declared in the prepared equilibrium model",
                scenario.phase_id
            )
        })?;
    let total_solid_mol = solution
        .phases
        .iter()
        .map(|phase| phase.final_amount_mol)
        .sum();
    let gravimetric = calculate_gravimetric_mass(&GravimetricInput {
        phase_id: scenario.phase_id.clone(),
        precipitate_mol: phase.final_amount_mol,
        molar_mass_kg_per_mol: scenario.molar_mass_kg_per_mol,
        molar_mass_uncertainty_kg_per_mol: scenario.molar_mass_uncertainty_kg_per_mol,
        soluble_loss_mol: scenario.soluble_loss_mol,
        transfer_recovery_fraction: scenario.transfer_recovery_fraction,
        coprecipitated_mass_kg: scenario.coprecipitated_mass_kg,
        residual_moisture_mass_kg: scenario.residual_moisture_mass_kg,
        drying_decomposition_fraction: scenario.drying_decomposition_fraction,
        balance_resolution_kg: scenario.balance_resolution_kg,
        balance_uncertainty_kg: scenario.balance_uncertainty_kg,
    })
    .map_err(|error| error.to_string())?;
    let mut warnings = Vec::new();
    if phase.final_amount_mol <= 0.0 {
        warnings.push(
            "target phase has zero equilibrium amount; gravimetric mass is zero/absent rather than a positive precipitate."
                .to_owned(),
        );
    }
    if scenario.soluble_loss_mol == 0.0
        && scenario.coprecipitated_mass_kg == 0.0
        && scenario.residual_moisture_mass_kg == 0.0
        && scenario.drying_decomposition_fraction == 0.0
    {
        warnings.push(
            "no soluble loss, co-precipitation, residual moisture or drying decomposition supplied; reported mass is an ideal estimate."
                .to_owned(),
        );
    }
    Ok(GravimetryReport {
        precipitate_mol: phase.final_amount_mol,
        saturation_index: phase.saturation_index,
        gravimetric,
        converged: solution.residuals.converged,
        max_element_relative_residual: solution.residuals.max_element_relative_residual,
        charge_balance_mol: solution.residuals.charge_balance_mol,
        total_solid_mol,
        warnings,
    })
}

/// Format a gravimetry report.
pub fn format_gravimetry_report(
    pack: &DataPack,
    scenario_path: &str,
    scenario: &GravimetryScenario,
    report: &GravimetryReport,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab analytical gravimetry report");
    let _ = writeln!(out, "scenario: {scenario_path}");
    let _ = writeln!(out, "data pack: {} ({})", pack.pack.id, pack.pack.licence);
    let _ = writeln!(out, "method: {}", report.gravimetric.method);
    let _ = writeln!(
        out,
        "conditions: T={} K, P={} Pa; water={} kg; additions={:?}",
        scenario.temperature_k,
        scenario.pressure_pa,
        scenario.water_mass_kg,
        scenario
            .additions
            .iter()
            .map(|a| format!("{}={} mol", a.formula, a.amount_mol))
            .collect::<Vec<_>>()
    );
    let _ = writeln!(
        out,
        "equilibrium: converged={} | phase {} = {:.9e} mol | saturation index {} | total solid={:.9e} mol | max element residual={:.3e} | charge residual={:.3e} mol",
        report.converged,
        scenario.phase_id,
        report.precipitate_mol,
        report
            .saturation_index
            .map_or_else(|| "Unknown".to_owned(), |si| format!("{si:.6}")),
        report.total_solid_mol,
        report.max_element_relative_residual,
        report.charge_balance_mol
    );
    let _ = writeln!(
        out,
        "ideal mass: {:.9} g | collected pure mass: {:.9} g | final dry mass: {:.9} g",
        report.gravimetric.ideal_mass_kg * 1000.0,
        report.gravimetric.collected_pure_mass_kg * 1000.0,
        report.gravimetric.final_mass_kg * 1000.0
    );
    let _ = writeln!(
        out,
        "uncertainty: {} | accuracy: {} | balance resolution: {}",
        report
            .gravimetric
            .uncertainty_kg
            .map_or_else(|| "Unknown".to_owned(), |u| format!("{:.9} g", u * 1000.0)),
        report.gravimetric.accuracy.as_str(),
        report
            .gravimetric
            .balance_resolution_kg
            .map_or_else(|| "Unknown".to_owned(), |r| format!("{:.9} g", r * 1000.0))
    );
    for warning in &report.warnings {
        let _ = writeln!(out, "warning: {warning}");
    }
    for warning in &report.gravimetric.warnings {
        let _ = writeln!(out, "warning: {warning}");
    }
    for assumption in &report.gravimetric.assumptions {
        let _ = writeln!(out, "assumption: {assumption}");
    }
    out
}
