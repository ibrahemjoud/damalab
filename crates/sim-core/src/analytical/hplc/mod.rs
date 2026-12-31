//! Isocratic HPLC forward models (Milestone H1).
//!
//! This module computes retention, peak profiles, a sampled detector signal
//! and basic measured peak figures from user-defined/synthetic parameters.
//! The result is a simulation of a typical method, not a prediction of a
//! specific real column.

pub mod column;
pub mod detector;
pub mod faults;
pub mod gradient;
pub mod imperfections;
pub mod peak;
pub mod ph_retention;
pub mod processing;
pub mod retention;
pub mod sequence;

use crate::accuracy::AccuracyLabel;
use crate::analytical::AnalyticalError;
use crate::analytical::chromatography::retention_time_s;
use crate::analytical::rng::{SeededRng, derive_stream_seed};

pub use column::{Column, EfficiencyModel};
pub use detector::{UvDetectorSettings, apply_detector_time_constant, detector_absorbance};
pub use faults::{
    BubbleFault, aged_column, aged_plate_number, apply_bubble_baseline, pressure_with_blockage,
};
pub use gradient::{
    GradientProgram, GradientRetentionResult, GradientSegment, dwell_time_s,
    gradient_retention_time, linear_gradient_retention_time_closed_form,
};
pub use imperfections::BaselineNoise;
pub use peak::{PeakShape, emg_signal, erfc_approx, gaussian_signal, peak_sigma_s};
pub use ph_retention::{IonisableRetention, IonisationType, observed_retention_from_equilibrium};
pub use processing::{
    PeakMeasurement, integrate_trapezoid, integrate_with_linear_baseline, measure_peak,
    resolution_half_height,
};
pub use retention::{LssRetention, plate_selectivity_resolution, selectivity};
pub use sequence::{
    CalibrationFit, CalibrationPoint, InferredSample, SequenceEntry, SequenceResult,
    SequenceSampleKind, fit_calibration, run_sequence, validate_hplc_runs,
};

/// HPLC model error, distinct from generic analytical input errors where useful.
#[derive(Debug, Clone, PartialEq)]
pub enum HplcError {
    /// Invalid or non-finite input.
    InvalidInput(String),
    /// Input is outside a declared parameter validity range.
    OutOfRange(String),
    /// A required parameter is missing.
    MissingParameter(String),
    /// A numerical/model solve failed.
    Solver(String),
}

impl std::fmt::Display for HplcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(message) => write!(f, "invalid HPLC input: {message}"),
            Self::OutOfRange(message) => write!(f, "HPLC parameter out of range: {message}"),
            Self::MissingParameter(message) => write!(f, "missing HPLC parameter: {message}"),
            Self::Solver(message) => write!(f, "HPLC solver failed: {message}"),
        }
    }
}

impl std::error::Error for HplcError {}

impl From<AnalyticalError> for HplcError {
    fn from(error: AnalyticalError) -> Self {
        match error {
            AnalyticalError::MissingParameter(message) => Self::MissingParameter(message),
            AnalyticalError::InvalidInput(message) => Self::InvalidInput(message),
            AnalyticalError::Solver(message) => Self::Solver(message),
            AnalyticalError::UnsourcedIndicator(message) => Self::MissingParameter(message),
        }
    }
}

/// One analyte in an isocratic run.
#[derive(Debug, Clone, PartialEq)]
pub struct IsocraticAnalyte {
    /// Analyte/peak identifier.
    pub id: String,
    /// LSS retention parameters and validity interval.
    pub retention: LssRetention,
    /// Injected amount in moles (the sample truth for this simulation).
    pub injected_amount_mol: f64,
    /// Detector area response factor in signal*time per mole.
    pub response_factor_area_per_mol: f64,
    /// Peak shape (Gaussian or EMG).
    pub shape: PeakShape,
    /// Additional extra-column variance in s^2.
    pub extra_column_variance_s2: f64,
    /// Optional linear-range limit in moles; above it the peak is flagged.
    pub overload_limit_mol: Option<f64>,
}

/// Isocratic run settings.
#[derive(Debug, Clone, PartialEq)]
pub struct IsocraticRun {
    /// Organic modifier volume fraction (0..1).
    pub mobile_phase_organic_fraction: f64,
    /// Total simulated run time in seconds.
    pub run_time_s: f64,
    /// Sampling interval in seconds.
    pub sampling_interval_s: f64,
    /// Optional dynamic viscosity in Pa*s for backpressure calculation.
    pub viscosity_pa_s: Option<f64>,
    /// Baseline/noise imperfection settings.
    pub imperfections: BaselineNoise,
    /// Accuracy basis for the input parameter set; `Measured` is downgraded.
    pub accuracy_basis: AccuracyLabel,
}

/// One simulated peak definition/result before sampling.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulatedPeak {
    /// Analyte/peak identifier.
    pub id: String,
    /// Retention time from the retention model (tR = t0(1+k)).
    pub retention_time_s: f64,
    /// Retention factor k.
    pub retention_factor: f64,
    /// Effective Gaussian sigma in seconds.
    pub sigma_s: f64,
    /// EMG exponential time constant in seconds, when EMG is used.
    pub tau_s: Option<f64>,
    /// Peak area (signal * time) from detector response factor.
    pub area: f64,
    /// True when injected amount exceeds the declared linear range.
    pub overloaded: bool,
    /// Accuracy label for this peak.
    pub accuracy: AccuracyLabel,
    /// Warnings for this peak.
    pub warnings: Vec<String>,
}

/// Complete isocratic simulation result.
#[derive(Debug, Clone, PartialEq)]
pub struct IsocraticChromatogram {
    /// Uniform sample times in seconds.
    pub time_s: Vec<f64>,
    /// Detector signal samples.
    pub signal: Vec<f64>,
    /// Peak definitions/results.
    pub peaks: Vec<SimulatedPeak>,
    /// Optional calculated backpressure in pascals.
    pub pressure_pa: Option<f64>,
    /// Overall warnings.
    pub warnings: Vec<String>,
    /// Assumptions used.
    pub assumptions: Vec<String>,
    /// Result accuracy label.
    pub accuracy: AccuracyLabel,
    /// Method description.
    pub method: String,
}

const SIMULATION_DISCLAIMER: &str =
    "simulated model of a typical method; not a prediction of a specific real column";

fn finite(value: f64, label: &str) -> Result<(), HplcError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(HplcError::InvalidInput(format!("{label} must be finite")))
    }
}

fn positive(value: f64, label: &str) -> Result<(), HplcError> {
    finite(value, label)?;
    if value <= 0.0 {
        Err(HplcError::InvalidInput(format!("{label} must be positive")))
    } else {
        Ok(())
    }
}

/// Simulate one isocratic HPLC run.
///
/// The signal is the sum of analyte peaks plus the declared baseline, drift
/// and seeded detector noise. No stock chromatogram or lookup table is used.
pub fn simulate_isocratic(
    column: &Column,
    analytes: &[IsocraticAnalyte],
    run: &IsocraticRun,
) -> Result<IsocraticChromatogram, HplcError> {
    column.validate()?;
    if analytes.is_empty() {
        return Err(HplcError::MissingParameter("analytes".to_owned()));
    }
    finite(
        run.mobile_phase_organic_fraction,
        "mobile_phase_organic_fraction",
    )?;
    if !(0.0..=1.0).contains(&run.mobile_phase_organic_fraction) {
        return Err(HplcError::OutOfRange(
            "mobile_phase_organic_fraction must be in 0..=1".to_owned(),
        ));
    }
    positive(run.run_time_s, "run_time_s")?;
    positive(run.sampling_interval_s, "sampling_interval_s")?;
    if run.sampling_interval_s > run.run_time_s {
        return Err(HplcError::InvalidInput(
            "sampling_interval_s must not exceed run_time_s".to_owned(),
        ));
    }
    run.imperfections.validate()?;
    let t0 = column.hold_up_time_s()?;
    let plate_number = column.plate_number()?;
    let mut warnings = Vec::new();
    let mut accuracy = run.accuracy_basis;
    if accuracy == AccuracyLabel::Measured {
        accuracy = AccuracyLabel::Calculated;
    }
    if accuracy == AccuracyLabel::Scripted {
        accuracy = AccuracyLabel::Estimated;
    }
    let mut simulated_peaks = Vec::with_capacity(analytes.len());
    for analyte in analytes {
        if analyte.id.trim().is_empty() {
            return Err(HplcError::InvalidInput(
                "analyte id must not be empty".to_owned(),
            ));
        }
        finite(analyte.injected_amount_mol, "injected_amount_mol")?;
        if analyte.injected_amount_mol < 0.0 {
            return Err(HplcError::InvalidInput(
                "injected_amount_mol must be non-negative".to_owned(),
            ));
        }
        positive(
            analyte.response_factor_area_per_mol,
            "response_factor_area_per_mol",
        )?;
        finite(analyte.extra_column_variance_s2, "extra_column_variance_s2")?;
        if analyte.extra_column_variance_s2 < 0.0 {
            return Err(HplcError::InvalidInput(
                "extra_column_variance_s2 must be non-negative".to_owned(),
            ));
        }
        let k = analyte
            .retention
            .retention_factor(run.mobile_phase_organic_fraction)?;
        let t_r = retention_time_s(t0, k)?;
        let sigma_s = peak_sigma_s(t_r, plate_number, analyte.extra_column_variance_s2)?;
        let tau_s = match &analyte.shape {
            PeakShape::Gaussian => None,
            PeakShape::Emg { tau_s } => {
                positive(*tau_s, "peak_shape.tau_s")?;
                Some(*tau_s)
            }
        };
        let area = analyte.injected_amount_mol * analyte.response_factor_area_per_mol;
        let overloaded = analyte
            .overload_limit_mol
            .is_some_and(|limit| analyte.injected_amount_mol > limit);
        let mut peak_warnings = Vec::new();
        let mut peak_accuracy = accuracy;
        if overloaded {
            peak_warnings.push(format!(
                "{}: injected amount {:.6e} mol exceeds declared linear range; overload peak-shape model is not implemented, result marked Estimated",
                analyte.id, analyte.injected_amount_mol
            ));
            peak_accuracy = peak_accuracy.weakest(AccuracyLabel::Estimated);
        }
        let expected_end = match tau_s {
            Some(tau) => t_r + 8.0 * sigma_s + 8.0 * tau,
            None => t_r + 8.0 * sigma_s,
        };
        if expected_end > run.run_time_s {
            peak_warnings.push(format!(
                "{}: run window {:.3} s may truncate peak expected through {:.3} s",
                analyte.id, run.run_time_s, expected_end
            ));
            peak_accuracy = peak_accuracy.weakest(AccuracyLabel::Estimated);
        }
        if !peak_warnings.is_empty() {
            warnings.extend(peak_warnings.iter().cloned());
        }
        accuracy = accuracy.weakest(peak_accuracy);
        simulated_peaks.push(SimulatedPeak {
            id: analyte.id.clone(),
            retention_time_s: t_r,
            retention_factor: k,
            sigma_s,
            tau_s,
            area,
            overloaded,
            accuracy: peak_accuracy,
            warnings: peak_warnings,
        });
    }
    let mut pressure_pa = None;
    if let Some(viscosity) = run.viscosity_pa_s {
        let pressure = column.pressure_drop_pa(viscosity)?;
        pressure_pa = Some(pressure);
        if let Some(limit) = column.max_pressure_pa
            && pressure > limit
        {
            warnings.push(format!(
                "calculated backpressure {pressure:.3e} Pa exceeds column limit {limit:.3e} Pa"
            ));
            accuracy = accuracy.weakest(AccuracyLabel::Estimated);
        }
    }
    let count = ((run.run_time_s / run.sampling_interval_s).floor() as usize) + 1;
    if count > 2_000_000 {
        return Err(HplcError::InvalidInput(
            "run would exceed 2,000,000 samples; increase sampling_interval_s".to_owned(),
        ));
    }
    let mut time_s = Vec::with_capacity(count);
    let mut signal = Vec::with_capacity(count);
    for index in 0..count {
        let t = index as f64 * run.sampling_interval_s;
        time_s.push(t);
        let mut value = run.imperfections.baseline_offset + run.imperfections.drift_per_s * t;
        for (analyte, peak) in analytes.iter().zip(&simulated_peaks) {
            value += match &analyte.shape {
                PeakShape::Gaussian => {
                    gaussian_signal(t, peak.area, peak.retention_time_s, peak.sigma_s)
                }
                PeakShape::Emg { tau_s } => {
                    emg_signal(t, peak.area, peak.retention_time_s, peak.sigma_s, *tau_s)?
                }
            };
        }
        if run.imperfections.noise_sigma > 0.0 {
            let seed = derive_stream_seed(
                run.imperfections.seed,
                "hplc.detector",
                0,
                index as u64,
                "noise",
            );
            let mut rng = SeededRng::new(seed);
            value += rng.normal(0.0, run.imperfections.noise_sigma);
        }
        signal.push(value);
    }
    Ok(IsocraticChromatogram {
        time_s,
        signal,
        peaks: simulated_peaks,
        pressure_pa,
        warnings,
        assumptions: vec![
            SIMULATION_DISCLAIMER.to_owned(),
            "isocratic constant mobile-phase composition, temperature and flow".to_owned(),
            "linear LSS retention inside each analyte's declared phi interval".to_owned(),
            "Gaussian/EMG peak shapes with declared plate/efficiency and extra-column variance".to_owned(),
            "detector response is linear area-per-mole response; UV absorbance model and detailed faults are later milestones".to_owned(),
        ],
        accuracy,
        method: "Isocratic HPLC: t0=V0/F; tR=t0(1+k); LSS log10 k=log10 kw-S*phi; N=5.54(tR/w_half)^2; Gaussian/EMG peaks; seeded detector baseline/noise".to_owned(),
    })
}

/// The required mandatory disclaimer for every HPLC result/report.
#[must_use]
pub fn simulation_disclaimer() -> &'static str {
    SIMULATION_DISCLAIMER
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn synthetic_column() -> Column {
        Column {
            id: "synthetic-column".to_owned(),
            length_m: 0.1,
            internal_diameter_m: 0.0046,
            particle_diameter_m: 5.0e-6,
            porosity_total: 0.65,
            external_porosity: 0.40,
            flow_m3_per_s: 1.0e-7,
            temperature_k: 298.15,
            efficiency: EfficiencyModel::PlateCount { n: 10_000.0 },
            valid_temperature_range_k: Some((288.15, 308.15)),
            max_pressure_pa: Some(40_000_000.0),
        }
    }

    fn synthetic_analyte(id: &str, log10_kw: f64, s: f64, amount: f64) -> IsocraticAnalyte {
        IsocraticAnalyte {
            id: id.to_owned(),
            retention: LssRetention {
                log10_kw,
                s,
                phi_min: 0.1,
                phi_max: 0.8,
            },
            injected_amount_mol: amount,
            response_factor_area_per_mol: 100.0,
            shape: PeakShape::Gaussian,
            extra_column_variance_s2: 0.0,
            overload_limit_mol: None,
        }
    }

    fn synthetic_run() -> IsocraticRun {
        IsocraticRun {
            mobile_phase_organic_fraction: 0.4,
            run_time_s: 120.0,
            sampling_interval_s: 0.01,
            viscosity_pa_s: None,
            imperfections: BaselineNoise {
                baseline_offset: 0.0,
                drift_per_s: 0.0,
                noise_sigma: 0.0,
                seed: 1,
            },
            accuracy_basis: AccuracyLabel::Calculated,
        }
    }

    #[test]
    fn retention_time_formula_at_multiple_k_values() {
        let column = synthetic_column();
        let t0 = column.hold_up_time_s().unwrap();
        let run = synthetic_run();
        for (log10_kw, s) in [(1.0, 1.0), (2.0, 2.0), (0.5, 1.5), (0.0, 0.5)] {
            let analyte = synthetic_analyte("a", log10_kw, s, 1.0e-6);
            let k = analyte
                .retention
                .retention_factor(run.mobile_phase_organic_fraction)
                .unwrap();
            let result = simulate_isocratic(&column, &[analyte], &run).unwrap();
            let t_r = result.peaks[0].retention_time_s;
            let expected = t0 * (1.0 + k);
            assert!(
                ((t_r - expected).abs() / expected) < 1.0e-9,
                "tR {t_r} expected {expected}"
            );
        }
    }

    #[test]
    fn generated_gaussian_peak_recovers_n_tailing_and_resolution() {
        let column = synthetic_column();
        let mut run = synthetic_run();
        run.sampling_interval_s = 0.002;
        let first = synthetic_analyte("first", 1.0, 2.0, 1.0e-6);
        let second = synthetic_analyte("second", 1.0, 1.0, 1.0e-6);
        let result = simulate_isocratic(&column, &[first, second], &run).unwrap();
        let t1 = result.peaks[0].retention_time_s;
        let t2 = result.peaks[1].retention_time_s;
        // Separate the two peaks into non-overlapping measurement windows.
        let mid = 0.5 * (t1 + t2);
        let m1 = measure_peak(&result.time_s, &result.signal, 0.0, mid).unwrap();
        let m2 = measure_peak(&result.time_s, &result.signal, mid, run.run_time_s).unwrap();
        assert!(
            ((m1.plate_number - 10_000.0) / 10_000.0).abs() < 0.02,
            "measured N {}",
            m1.plate_number
        );
        assert!(
            ((m2.plate_number - 10_000.0) / 10_000.0).abs() < 0.02,
            "measured N {}",
            m2.plate_number
        );
        assert!(
            (m1.tailing_factor - 1.0).abs() < 0.03,
            "T {}",
            m1.tailing_factor
        );
        assert!(
            (m2.tailing_factor - 1.0).abs() < 0.03,
            "T {}",
            m2.tailing_factor
        );
        let fwhm_factor = 2.0 * (2.0 * 2.0_f64.ln()).sqrt();
        let theoretical_w1 = fwhm_factor * t1 / 10_000.0_f64.sqrt();
        let theoretical_w2 = fwhm_factor * t2 / 10_000.0_f64.sqrt();
        let closed_form_rs = 1.18 * (t2 - t1) / (theoretical_w1 + theoretical_w2);
        let measured_rs = resolution_half_height(&m1, &m2);
        assert!(
            (measured_rs - closed_form_rs).abs() / closed_form_rs < 0.02,
            "measured Rs {measured_rs} closed-form {closed_form_rs}"
        );
    }

    #[test]
    fn peak_area_is_proportional_to_amount_and_mass_balanced() {
        let column = synthetic_column();
        let mut run = synthetic_run();
        run.sampling_interval_s = 0.005;
        let low = synthetic_analyte("peak", 1.0, 1.0, 1.0e-6);
        let high = synthetic_analyte("peak", 1.0, 1.0, 2.0e-6);
        let low_result = simulate_isocratic(&column, &[low], &run).unwrap();
        let high_result = simulate_isocratic(&column, &[high], &run).unwrap();
        let low_area =
            integrate_trapezoid(&low_result.time_s, &low_result.signal, 0.0, run.run_time_s)
                .unwrap();
        let high_area = integrate_trapezoid(
            &high_result.time_s,
            &high_result.signal,
            0.0,
            run.run_time_s,
        )
        .unwrap();
        let expected_low = low_result.peaks[0].area;
        let expected_high = high_result.peaks[0].area;
        assert!(
            ((low_area - expected_low) / expected_low).abs() < 0.002,
            "low area {low_area} expected {expected_low}"
        );
        assert!(
            ((high_area - expected_high) / expected_high).abs() < 0.002,
            "high area {high_area} expected {expected_high}"
        );
        assert!((high_area / low_area - 2.0).abs() < 0.01);
    }

    #[test]
    fn seeded_noise_is_reproducible_and_seed_sensitive() {
        let column = synthetic_column();
        let base = synthetic_run();
        let analyte = synthetic_analyte("peak", 1.0, 1.0, 1.0e-6);
        let mut run = base.clone();
        run.imperfections.noise_sigma = 0.01;
        run.imperfections.seed = 77;
        let first = simulate_isocratic(&column, std::slice::from_ref(&analyte), &run).unwrap();
        let second = simulate_isocratic(&column, std::slice::from_ref(&analyte), &run).unwrap();
        assert_eq!(first.signal.len(), second.signal.len());
        for (a, b) in first.signal.iter().zip(&second.signal) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
        let mut other_run = run;
        other_run.imperfections.seed = 78;
        let third = simulate_isocratic(&column, &[analyte], &other_run).unwrap();
        assert!(
            first
                .signal
                .iter()
                .zip(&third.signal)
                .any(|(a, b)| (a - b).abs() > 0.0)
        );
    }

    #[test]
    fn emg_peak_conserves_area_and_is_tailing() {
        let column = synthetic_column();
        let mut run = synthetic_run();
        run.sampling_interval_s = 0.01;
        let mut analyte = synthetic_analyte("emg", 1.0, 1.0, 1.0e-6);
        analyte.shape = PeakShape::Emg { tau_s: 2.0 };
        let result = simulate_isocratic(&column, &[analyte], &run).unwrap();
        let area =
            integrate_trapezoid(&result.time_s, &result.signal, 0.0, run.run_time_s).unwrap();
        let expected = result.peaks[0].area;
        assert!(
            ((area - expected) / expected).abs() < 0.02,
            "EMG area {area} expected {expected}"
        );
        let measured = measure_peak(&result.time_s, &result.signal, 0.0, run.run_time_s).unwrap();
        assert!(
            measured.tailing_factor > 1.05,
            "T {}",
            measured.tailing_factor
        );
    }

    #[test]
    fn plate_selectivity_resolution_matches_closed_form() {
        let alpha: f64 = 1.2;
        let k1: f64 = 2.0;
        let k2 = alpha * k1;
        let n: f64 = 10_000.0;
        let expected = n.sqrt() / 4.0 * ((alpha - 1.0) / alpha) * (k2 / (1.0 + k2));
        let value = plate_selectivity_resolution(n, k1, k2).unwrap();
        assert!((value - expected).abs() < 1.0e-12);
    }

    #[test]
    fn overload_warns_and_out_of_range_phi_errors() {
        let column = synthetic_column();
        let run = synthetic_run();
        let mut analyte = synthetic_analyte("peak", 1.0, 1.0, 1.0e-6);
        analyte.overload_limit_mol = Some(5.0e-7);
        let result = simulate_isocratic(&column, &[analyte], &run).unwrap();
        assert!(result.peaks[0].overloaded);
        assert_eq!(result.accuracy, AccuracyLabel::Estimated);
        assert!(result.warnings.iter().any(|w| w.contains("linear range")));
        let mut out = synthetic_analyte("peak", 1.0, 1.0, 1.0e-6);
        out.retention.phi_max = 0.3;
        assert!(matches!(
            simulate_isocratic(&column, &[out], &run),
            Err(HplcError::OutOfRange(_))
        ));
    }
}
