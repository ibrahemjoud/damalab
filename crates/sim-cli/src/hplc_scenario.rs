//! Headless HPLC isocratic scenario parsing, simulation and JSON reporting.

use serde::{Deserialize, Serialize};
use sim_core::AccuracyLabel;
use sim_core::analytical::hplc::{
    BaselineNoise, Column, EfficiencyModel, GradientProgram, GradientSegment, HplcError,
    IsocraticAnalyte, IsocraticRun, LssRetention, PeakShape, dwell_time_s, gradient_retention_time,
    integrate_trapezoid, linear_gradient_retention_time_closed_form, measure_peak,
    simulate_isocratic, simulation_disclaimer,
};

/// HPLC scenario schema version.
pub const HPLC_SCENARIO_SCHEMA_VERSION: u32 = 1;

/// Efficiency specification in a scenario file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EfficiencyScenario {
    /// Direct plate count.
    PlateCount {
        /// Plate number.
        n: f64,
    },
    /// Van Deemter coefficients in SI units.
    VanDeemter {
        /// A term in metres.
        a_m: f64,
        /// B term in m^2/s.
        b_m2_per_s: f64,
        /// C term in seconds.
        c_s: f64,
    },
}

/// Column section of an HPLC scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnScenario {
    /// Column id.
    pub id: String,
    /// Column length in millimetres.
    pub length_mm: f64,
    /// Internal diameter in millimetres.
    pub internal_diameter_mm: f64,
    /// Particle diameter in micrometres.
    pub particle_diameter_um: f64,
    /// Total accessible porosity (0..1).
    pub porosity_total: f64,
    /// External/interparticle porosity (0..1).
    pub external_porosity: f64,
    /// Flow in mL/min.
    pub flow_ml_per_min: f64,
    /// Temperature in kelvin.
    pub temperature_k: f64,
    /// Efficiency model.
    pub efficiency: EfficiencyScenario,
    /// Optional valid temperature range `[min_k, max_k]`.
    #[serde(default)]
    pub valid_temperature_range_k: Option<(f64, f64)>,
    /// Optional pressure limit in pascals.
    #[serde(default)]
    pub max_pressure_pa: Option<f64>,
}

/// Isocratic run section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunScenario {
    /// Organic modifier volume fraction (0..1).
    pub mobile_phase_organic_fraction: f64,
    /// Total run duration in seconds.
    pub duration_s: f64,
    /// Sampling interval in seconds.
    pub sampling_interval_s: f64,
    /// Optional viscosity in Pa*s for pressure calculation.
    #[serde(default)]
    pub viscosity_pa_s: Option<f64>,
}

/// Baseline/noise imperfections section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ImperfectionsScenario {
    /// Constant baseline offset.
    #[serde(default)]
    pub baseline_offset: f64,
    /// Linear drift per second.
    #[serde(default)]
    pub drift_per_s: f64,
    /// Gaussian noise sigma.
    #[serde(default)]
    pub noise_sigma: f64,
    /// Seed for deterministic noise.
    #[serde(default)]
    pub seed: u64,
}

/// One analyte section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalyteScenario {
    /// Analyte id.
    pub id: String,
    /// Extrapolated log10 k at phi=0.
    pub log10_kw: f64,
    /// LSS slope S.
    pub s: f64,
    /// Minimum valid organic fraction.
    pub phi_min: f64,
    /// Maximum valid organic fraction.
    pub phi_max: f64,
    /// Injected amount in moles.
    pub injected_amount_mol: f64,
    /// Area response factor in signal*time per mole.
    pub response_factor_area_per_mol: f64,
    /// `gaussian` or `emg`.
    #[serde(default = "default_peak_shape")]
    pub peak_shape: String,
    /// EMG exponential tail time constant in seconds (required for EMG).
    #[serde(default)]
    pub emg_tau_s: Option<f64>,
    /// Extra-column variance in s^2.
    #[serde(default)]
    pub extra_column_variance_s2: f64,
    /// Optional overload/linear-range limit in moles.
    #[serde(default)]
    pub overload_limit_mol: Option<f64>,
}

fn default_peak_shape() -> String {
    "gaussian".to_owned()
}

/// Complete isocratic HPLC scenario TOML/JSON shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HplcIsocraticScenario {
    /// Schema version; must equal [`HPLC_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Human description/name.
    pub description: String,
    /// `synthetic_fixture`, `user_defined`, or another explicit provenance label.
    pub provenance: String,
    /// Column definition.
    pub column: ColumnScenario,
    /// Run settings.
    pub run: RunScenario,
    /// Imperfection settings.
    #[serde(default)]
    pub imperfections: ImperfectionsScenario,
    /// Analytes to elute.
    pub analytes: Vec<AnalyteScenario>,
}

/// Serialisable measured peak figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeasuredPeakJson {
    /// Measured apex retention time.
    pub retention_time_s: f64,
    /// Peak height above local baseline.
    pub height: f64,
    /// Half-height width.
    pub half_height_width_s: f64,
    /// 5% height width.
    pub five_percent_width_s: f64,
    /// Tailing factor.
    pub tailing_factor: f64,
    /// Apparent plate number from half-height width.
    pub plate_number: f64,
    /// Integrated signal over the measurement window.
    pub integrated_area: f64,
    /// Resolution to previous measured peak, when present.
    pub resolution_to_previous: Option<f64>,
}

/// Serialisable simulated peak record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HplcPeakJson {
    /// Analyte id.
    pub id: String,
    /// Model retention time tR = t0(1+k).
    pub retention_time_s: f64,
    /// Retention factor.
    pub retention_factor: f64,
    /// Effective Gaussian sigma.
    pub sigma_s: f64,
    /// Optional EMG tau.
    pub tau_s: Option<f64>,
    /// Model peak area.
    pub area: f64,
    /// Overload flag.
    pub overloaded: bool,
    /// Accuracy label.
    pub accuracy: String,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Measured figures from the generated signal, if measurable.
    pub measured: Option<MeasuredPeakJson>,
    /// Measurement warning/failure reason, if any.
    pub measurement_warning: Option<String>,
}

/// One sampled signal point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalPointJson {
    /// Time in seconds.
    pub time_s: f64,
    /// Signal value.
    pub signal: f64,
}

/// Computed HPLC report serialised to JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HplcReportJson {
    /// Report name.
    pub report: String,
    /// Mandatory disclaimer.
    pub disclaimer: String,
    /// Scenario description.
    pub description: String,
    /// Scenario provenance.
    pub provenance: String,
    /// Overall accuracy label.
    pub accuracy: String,
    /// Method description.
    pub method: String,
    /// Assumptions.
    pub assumptions: Vec<String>,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Optional backpressure in pascals.
    pub pressure_pa: Option<f64>,
    /// Simulated/measured peaks.
    pub peaks: Vec<HplcPeakJson>,
    /// Sampled detector signal (time series).
    pub time_series: Vec<SignalPointJson>,
}

/// Parse a scenario from TOML.
pub fn parse_hplc_scenario_toml(input: &str) -> Result<HplcIsocraticScenario, String> {
    toml::from_str(input).map_err(|error| format!("HPLC scenario parse error: {error}"))
}

/// Parse a scenario from JSON.
pub fn parse_hplc_scenario_json(input: &str) -> Result<HplcIsocraticScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("HPLC scenario parse error: {error}"))
}

fn map_error(error: HplcError) -> String {
    error.to_string()
}

fn accuracy_text(accuracy: AccuracyLabel) -> String {
    accuracy.as_str().to_owned()
}

/// Run one isocratic scenario and produce a JSON-ready report.
pub fn run_hplc_isocratic_scenario(
    scenario: &HplcIsocraticScenario,
) -> Result<HplcReportJson, String> {
    if scenario.schema_version != HPLC_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported HPLC scenario schema version {}; expected {}",
            scenario.schema_version, HPLC_SCENARIO_SCHEMA_VERSION
        ));
    }
    if scenario.description.trim().is_empty() || scenario.provenance.trim().is_empty() {
        return Err("description and provenance must not be empty".to_owned());
    }
    let column = Column {
        id: scenario.column.id.clone(),
        length_m: scenario.column.length_mm * 1.0e-3,
        internal_diameter_m: scenario.column.internal_diameter_mm * 1.0e-3,
        particle_diameter_m: scenario.column.particle_diameter_um * 1.0e-6,
        porosity_total: scenario.column.porosity_total,
        external_porosity: scenario.column.external_porosity,
        flow_m3_per_s: scenario.column.flow_ml_per_min * 1.0e-6 / 60.0,
        temperature_k: scenario.column.temperature_k,
        efficiency: match &scenario.column.efficiency {
            EfficiencyScenario::PlateCount { n } => EfficiencyModel::PlateCount { n: *n },
            EfficiencyScenario::VanDeemter {
                a_m,
                b_m2_per_s,
                c_s,
            } => EfficiencyModel::VanDeemter {
                a_m: *a_m,
                b_m2_per_s: *b_m2_per_s,
                c_s: *c_s,
            },
        },
        valid_temperature_range_k: scenario.column.valid_temperature_range_k,
        max_pressure_pa: scenario.column.max_pressure_pa,
    };
    let mut analytes = Vec::with_capacity(scenario.analytes.len());
    for analyte in &scenario.analytes {
        let shape = match analyte.peak_shape.as_str() {
            "gaussian" => PeakShape::Gaussian,
            "emg" => {
                let tau = analyte.emg_tau_s.ok_or_else(|| {
                    format!("analyte `{}` uses emg but lacks emg_tau_s", analyte.id)
                })?;
                PeakShape::Emg { tau_s: tau }
            }
            other => {
                return Err(format!(
                    "analyte `{}` has unknown peak_shape `{other}` (expected gaussian or emg)",
                    analyte.id
                ));
            }
        };
        analytes.push(IsocraticAnalyte {
            id: analyte.id.clone(),
            retention: LssRetention {
                log10_kw: analyte.log10_kw,
                s: analyte.s,
                phi_min: analyte.phi_min,
                phi_max: analyte.phi_max,
            },
            injected_amount_mol: analyte.injected_amount_mol,
            response_factor_area_per_mol: analyte.response_factor_area_per_mol,
            shape,
            extra_column_variance_s2: analyte.extra_column_variance_s2,
            overload_limit_mol: analyte.overload_limit_mol,
        });
    }
    let run = IsocraticRun {
        mobile_phase_organic_fraction: scenario.run.mobile_phase_organic_fraction,
        run_time_s: scenario.run.duration_s,
        sampling_interval_s: scenario.run.sampling_interval_s,
        viscosity_pa_s: scenario.run.viscosity_pa_s,
        imperfections: BaselineNoise {
            baseline_offset: scenario.imperfections.baseline_offset,
            drift_per_s: scenario.imperfections.drift_per_s,
            noise_sigma: scenario.imperfections.noise_sigma,
            seed: scenario.imperfections.seed,
        },
        accuracy_basis: AccuracyLabel::Estimated,
    };
    let chromatogram = simulate_isocratic(&column, &analytes, &run).map_err(map_error)?;
    let mut warnings = chromatogram.warnings.clone();
    if scenario.provenance.contains("synthetic") {
        warnings.push(
            "scenario parameters are a synthetic test fixture — not scientific data".to_owned(),
        );
    } else {
        warnings.push(
            "scenario parameters are user-defined unless separately cited; result is Estimated"
                .to_owned(),
        );
    }
    let mut order: Vec<usize> = (0..chromatogram.peaks.len()).collect();
    order.sort_by(|a, b| {
        chromatogram.peaks[*a]
            .retention_time_s
            .partial_cmp(&chromatogram.peaks[*b].retention_time_s)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut measured: Vec<Option<MeasuredPeakJson>> = vec![None; chromatogram.peaks.len()];
    let mut measurement_warnings: Vec<Option<String>> = vec![None; chromatogram.peaks.len()];
    for (position, index) in order.iter().enumerate() {
        let peak = &chromatogram.peaks[*index];
        let start = if position == 0 {
            0.0
        } else {
            let previous = &chromatogram.peaks[order[position - 1]];
            0.5 * (previous.retention_time_s + peak.retention_time_s)
        };
        let end = if position + 1 == order.len() {
            scenario.run.duration_s
        } else {
            let next = &chromatogram.peaks[order[position + 1]];
            0.5 * (peak.retention_time_s + next.retention_time_s)
        };
        match measure_peak(&chromatogram.time_s, &chromatogram.signal, start, end) {
            Ok(figures) => {
                let integrated =
                    integrate_trapezoid(&chromatogram.time_s, &chromatogram.signal, start, end)
                        .unwrap_or(f64::NAN);
                measured[*index] = Some(MeasuredPeakJson {
                    retention_time_s: figures.retention_time_s,
                    height: figures.height,
                    half_height_width_s: figures.half_height_width_s,
                    five_percent_width_s: figures.five_percent_width_s,
                    tailing_factor: figures.tailing_factor,
                    plate_number: figures.plate_number,
                    integrated_area: integrated,
                    resolution_to_previous: None,
                });
            }
            Err(error) => {
                let message = format!("peak measurement failed for {}: {error}", peak.id);
                warnings.push(message.clone());
                measurement_warnings[*index] = Some(message);
            }
        }
    }
    // Compute resolutions between adjacent measured peaks.
    for pair in order.windows(2) {
        let first = pair[0];
        let second = pair[1];
        if let (Some(first_measure), Some(second_measure)) =
            (&measured[first].clone(), &measured[second].clone())
        {
            let rs = 1.18
                * (second_measure.retention_time_s - first_measure.retention_time_s).abs()
                / (first_measure.half_height_width_s + second_measure.half_height_width_s);
            if let Some(second_mut) = measured[second].as_mut() {
                second_mut.resolution_to_previous = Some(rs);
            }
        }
    }
    let peaks = chromatogram
        .peaks
        .iter()
        .enumerate()
        .map(|(index, peak)| HplcPeakJson {
            id: peak.id.clone(),
            retention_time_s: peak.retention_time_s,
            retention_factor: peak.retention_factor,
            sigma_s: peak.sigma_s,
            tau_s: peak.tau_s,
            area: peak.area,
            overloaded: peak.overloaded,
            accuracy: accuracy_text(peak.accuracy),
            warnings: peak.warnings.clone(),
            measured: measured[index].clone(),
            measurement_warning: measurement_warnings[index].clone(),
        })
        .collect();
    let time_series = chromatogram
        .time_s
        .iter()
        .zip(&chromatogram.signal)
        .map(|(time_s, signal)| SignalPointJson {
            time_s: *time_s,
            signal: *signal,
        })
        .collect();
    Ok(HplcReportJson {
        report: "DamaLab HPLC isocratic simulation".to_owned(),
        disclaimer: simulation_disclaimer().to_owned(),
        description: scenario.description.clone(),
        provenance: scenario.provenance.clone(),
        accuracy: accuracy_text(chromatogram.accuracy),
        method: chromatogram.method,
        assumptions: chromatogram.assumptions,
        warnings,
        pressure_pa: chromatogram.pressure_pa,
        peaks,
        time_series,
    })
}

/// Format a report as pretty JSON.
pub fn format_hplc_json(report: &HplcReportJson) -> Result<String, String> {
    serde_json::to_string_pretty(report)
        .map_err(|error| format!("failed to serialise HPLC report: {error}"))
}

/// One gradient segment in a gradient scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradientSegmentScenario {
    /// Segment duration in seconds.
    pub duration_s: f64,
    /// Organic fraction at segment start.
    pub start_phi: f64,
    /// Organic fraction at segment end.
    pub end_phi: f64,
}

/// Gradient-run section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradientRunScenario {
    /// Dwell volume in millilitres.
    pub dwell_volume_ml: f64,
    /// Optional dynamic viscosity in Pa*s for pressure calculation.
    #[serde(default)]
    pub viscosity_pa_s: Option<f64>,
}

/// Analyte section for a gradient scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradientAnalyteScenario {
    /// Analyte id.
    pub id: String,
    /// Extrapolated log10 k at phi=0.
    pub log10_kw: f64,
    /// LSS slope S.
    pub s: f64,
    /// Minimum valid organic fraction.
    pub phi_min: f64,
    /// Maximum valid organic fraction.
    pub phi_max: f64,
}

/// Gradient HPLC scenario TOML/JSON shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HplcGradientScenario {
    /// Schema version; must equal [`HPLC_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Human description/name.
    pub description: String,
    /// Explicit provenance label (`synthetic_fixture`, `user_defined`, ...).
    pub provenance: String,
    /// Column definition.
    pub column: ColumnScenario,
    /// Gradient run settings.
    pub run: GradientRunScenario,
    /// Piecewise-linear gradient segments.
    pub gradient_segments: Vec<GradientSegmentScenario>,
    /// Analytes to calculate.
    pub analytes: Vec<GradientAnalyteScenario>,
}

/// Per-analyte gradient retention JSON record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientAnalyteJson {
    /// Analyte id.
    pub id: String,
    /// Numerical retention time in seconds.
    pub retention_time_s: f64,
    /// Numerical migration time `tR - t0`.
    pub migration_time_s: f64,
    /// Solver iterations/integration refinements.
    pub iterations: usize,
    /// Absolute integral residual.
    pub integral_residual: f64,
    /// Integration tolerance.
    pub integration_tolerance: f64,
    /// Optional closed-form reference when the program is one linear ramp and
    /// elution occurs during that ramp.
    pub closed_form_retention_time_s: Option<f64>,
    /// Method description.
    pub method: String,
}

/// Gradient HPLC report serialised to JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HplcGradientReportJson {
    /// Report name.
    pub report: String,
    /// Mandatory disclaimer.
    pub disclaimer: String,
    /// Scenario description.
    pub description: String,
    /// Scenario provenance.
    pub provenance: String,
    /// Overall accuracy label.
    pub accuracy: String,
    /// Method description.
    pub method: String,
    /// Assumptions.
    pub assumptions: Vec<String>,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Optional calculated backpressure in pascals.
    pub pressure_pa: Option<f64>,
    /// Dwell time used in seconds.
    pub dwell_time_s: f64,
    /// Per-analyte retention results.
    pub analytes: Vec<GradientAnalyteJson>,
}

/// Parse a gradient scenario from TOML.
pub fn parse_hplc_gradient_scenario_toml(input: &str) -> Result<HplcGradientScenario, String> {
    toml::from_str(input).map_err(|error| format!("HPLC gradient scenario parse error: {error}"))
}

/// Parse a gradient scenario from JSON.
pub fn parse_hplc_gradient_scenario_json(input: &str) -> Result<HplcGradientScenario, String> {
    serde_json::from_str(input)
        .map_err(|error| format!("HPLC gradient scenario parse error: {error}"))
}

fn build_column(scenario: &ColumnScenario) -> Result<Column, String> {
    Ok(Column {
        id: scenario.id.clone(),
        length_m: scenario.length_mm * 1.0e-3,
        internal_diameter_m: scenario.internal_diameter_mm * 1.0e-3,
        particle_diameter_m: scenario.particle_diameter_um * 1.0e-6,
        porosity_total: scenario.porosity_total,
        external_porosity: scenario.external_porosity,
        flow_m3_per_s: scenario.flow_ml_per_min * 1.0e-6 / 60.0,
        temperature_k: scenario.temperature_k,
        efficiency: match &scenario.efficiency {
            EfficiencyScenario::PlateCount { n } => EfficiencyModel::PlateCount { n: *n },
            EfficiencyScenario::VanDeemter {
                a_m,
                b_m2_per_s,
                c_s,
            } => EfficiencyModel::VanDeemter {
                a_m: *a_m,
                b_m2_per_s: *b_m2_per_s,
                c_s: *c_s,
            },
        },
        valid_temperature_range_k: scenario.valid_temperature_range_k,
        max_pressure_pa: scenario.max_pressure_pa,
    })
}

/// Run one gradient scenario and produce a JSON-ready report.
pub fn run_hplc_gradient_scenario(
    scenario: &HplcGradientScenario,
) -> Result<HplcGradientReportJson, String> {
    if scenario.schema_version != HPLC_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported HPLC scenario schema version {}; expected {}",
            scenario.schema_version, HPLC_SCENARIO_SCHEMA_VERSION
        ));
    }
    if scenario.description.trim().is_empty() || scenario.provenance.trim().is_empty() {
        return Err("description and provenance must not be empty".to_owned());
    }
    let column = build_column(&scenario.column)?;
    let program = GradientProgram {
        segments: scenario
            .gradient_segments
            .iter()
            .map(|segment| GradientSegment {
                duration_s: segment.duration_s,
                start_phi: segment.start_phi,
                end_phi: segment.end_phi,
            })
            .collect(),
    };
    program.validate().map_err(map_error)?;
    if !scenario.run.dwell_volume_ml.is_finite() || scenario.run.dwell_volume_ml < 0.0 {
        return Err("dwell_volume_ml must be finite and non-negative".to_owned());
    }
    let dwell_s =
        dwell_time_s(&column, scenario.run.dwell_volume_ml * 1.0e-6).map_err(map_error)?;
    let mut warnings = Vec::new();
    let mut accuracy = AccuracyLabel::Estimated;
    if scenario.provenance.contains("synthetic") {
        warnings.push(
            "scenario parameters are a synthetic test fixture — not scientific data".to_owned(),
        );
    } else {
        warnings.push(
            "scenario parameters are user-defined unless separately cited; result is Estimated"
                .to_owned(),
        );
    }
    let pressure_pa = if let Some(viscosity) = scenario.run.viscosity_pa_s {
        let pressure = column.pressure_drop_pa(viscosity).map_err(map_error)?;
        if let Some(limit) = column.max_pressure_pa
            && pressure > limit
        {
            warnings.push(format!(
                "calculated backpressure {pressure:.3e} Pa exceeds column limit {limit:.3e} Pa"
            ));
            accuracy = accuracy.weakest(AccuracyLabel::Estimated);
        }
        Some(pressure)
    } else {
        None
    };
    if scenario.analytes.is_empty() {
        return Err("gradient scenario requires at least one analyte".to_owned());
    }
    let single_linear = scenario.gradient_segments.len() == 1;
    let mut analytes = Vec::with_capacity(scenario.analytes.len());
    for analyte in &scenario.analytes {
        let retention = LssRetention {
            log10_kw: analyte.log10_kw,
            s: analyte.s,
            phi_min: analyte.phi_min,
            phi_max: analyte.phi_max,
        };
        let result =
            gradient_retention_time(&column, &retention, &program, dwell_s).map_err(map_error)?;
        let closed_form_retention_time_s = if single_linear {
            let segment = &scenario.gradient_segments[0];
            linear_gradient_retention_time_closed_form(
                &column,
                &retention,
                segment.start_phi,
                segment.end_phi,
                segment.duration_s,
                dwell_s,
            )
            .ok()
            .map(|result| result.retention_time_s)
        } else {
            None
        };
        if result.integral_residual > 1.0e-7 {
            warnings.push(format!(
                "{}: gradient integral residual {:.3e} exceeds 1e-7",
                analyte.id, result.integral_residual
            ));
            accuracy = accuracy.weakest(AccuracyLabel::Estimated);
        }
        analytes.push(GradientAnalyteJson {
            id: analyte.id.clone(),
            retention_time_s: result.retention_time_s,
            migration_time_s: result.migration_time_s,
            iterations: result.iterations,
            integral_residual: result.integral_residual,
            integration_tolerance: result.integration_tolerance,
            closed_form_retention_time_s,
            method: result.method,
        });
    }
    Ok(HplcGradientReportJson {
        report: "DamaLab HPLC gradient simulation".to_owned(),
        disclaimer: simulation_disclaimer().to_owned(),
        description: scenario.description.clone(),
        provenance: scenario.provenance.clone(),
        accuracy: accuracy_text(accuracy),
        method: "Gradient LSS retention: integral_0^(tR-t0) dt/(t0*k(phi_col(t))) = 1 with dwell delay; numerical composite Simpson + bisection".to_owned(),
        assumptions: vec![
            simulation_disclaimer().to_owned(),
            "constant flow and hold-up time; linear LSS segments; column composition delayed by dwell volume/flow".to_owned(),
            "no gradient-induced viscosity/flow change, column re-equilibration lag or extra-column delay beyond declared dwell".to_owned(),
        ],
        warnings,
        pressure_pa,
        dwell_time_s: dwell_s,
        analytes,
    })
}

/// Format a gradient report as pretty JSON.
pub fn format_hplc_gradient_json(report: &HplcGradientReportJson) -> Result<String, String> {
    serde_json::to_string_pretty(report)
        .map_err(|error| format!("failed to serialise HPLC gradient report: {error}"))
}
