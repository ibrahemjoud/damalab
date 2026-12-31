//! Separation models: paper/TLC, HPLC and GC retention/plate calculations.
//!
//! All retention, plate and response parameters are method-specific inputs.
//! No structural prediction or stored chromatogram is used.

use crate::accuracy::AccuracyLabel;
use crate::analytical::rng::{SeededRng, derive_stream_seed};
use crate::analytical::{AnalyticalError, Measurement};

fn finite(value: f64, label: &str) -> Result<f64, AnalyticalError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite"
        )))
    }
}

fn positive(value: f64, label: &str) -> Result<(), AnalyticalError> {
    finite(value, label)?;
    if value <= 0.0 {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be positive"
        )));
    }
    Ok(())
}

/// Thin-layer/paper chromatography retention factor from measured distances.
pub fn rf_from_distances(
    solute_distance: f64,
    solvent_front_distance: f64,
) -> Result<f64, AnalyticalError> {
    finite(solute_distance, "solute_distance")?;
    positive(solvent_front_distance, "solvent_front_distance")?;
    if solute_distance < 0.0 || solute_distance > solvent_front_distance {
        return Err(AnalyticalError::InvalidInput(
            "solute distance must be between 0 and the solvent-front distance".to_owned(),
        ));
    }
    Ok(solute_distance / solvent_front_distance)
}

/// Two-spot TLC/paper resolution from spot centres and widths.
pub fn chromatographic_resolution(
    center_a: f64,
    center_b: f64,
    width_a: f64,
    width_b: f64,
) -> Result<f64, AnalyticalError> {
    finite(center_a, "center_a")?;
    finite(center_b, "center_b")?;
    positive(width_a, "width_a")?;
    positive(width_b, "width_b")?;
    Ok(2.0 * (center_b - center_a).abs() / (width_a + width_b))
}

/// HPLC/GC retention time `t_R = t0 * (1 + k)`.
pub fn retention_time_s(dead_time_s: f64, retention_factor: f64) -> Result<f64, AnalyticalError> {
    positive(dead_time_s, "dead_time_s")?;
    finite(retention_factor, "retention_factor")?;
    if retention_factor < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "retention factor must be non-negative".to_owned(),
        ));
    }
    Ok(dead_time_s * (1.0 + retention_factor))
}

/// Retention factor `k = (t_R - t0) / t0`.
pub fn retention_factor(dead_time_s: f64, retention_time_s: f64) -> Result<f64, AnalyticalError> {
    positive(dead_time_s, "dead_time_s")?;
    positive(retention_time_s, "retention_time_s")?;
    if retention_time_s < dead_time_s {
        return Err(AnalyticalError::InvalidInput(
            "retention time cannot be less than dead time".to_owned(),
        ));
    }
    Ok((retention_time_s - dead_time_s) / dead_time_s)
}

/// Plate number from baseline peak width `N = 16 (t_R / w)^2`.
pub fn plate_number_baseline(
    retention_time_s: f64,
    baseline_width_s: f64,
) -> Result<f64, AnalyticalError> {
    positive(retention_time_s, "retention_time_s")?;
    positive(baseline_width_s, "baseline_width_s")?;
    Ok(16.0 * (retention_time_s / baseline_width_s).powi(2))
}

/// Plate number from half-height width `N = 5.54 (t_R / w_1/2)^2`.
pub fn plate_number_half_height(
    retention_time_s: f64,
    half_height_width_s: f64,
) -> Result<f64, AnalyticalError> {
    positive(retention_time_s, "retention_time_s")?;
    positive(half_height_width_s, "half_height_width_s")?;
    Ok(5.54 * (retention_time_s / half_height_width_s).powi(2))
}

/// Baseline peak width for a Gaussian peak with plate number `N`:
/// `w = 4 t_R / sqrt(N)`.
pub fn baseline_width_s(retention_time_s: f64, plate_number: f64) -> Result<f64, AnalyticalError> {
    positive(retention_time_s, "retention_time_s")?;
    positive(plate_number, "plate_number")?;
    Ok(4.0 * retention_time_s / plate_number.sqrt())
}

/// Resolution `Rs = 2 (t2 - t1) / (w1 + w2)`.
pub fn hplc_resolution(
    retention_time_1_s: f64,
    retention_time_2_s: f64,
    width_1_s: f64,
    width_2_s: f64,
) -> Result<f64, AnalyticalError> {
    finite(retention_time_1_s, "retention_time_1_s")?;
    finite(retention_time_2_s, "retention_time_2_s")?;
    positive(width_1_s, "width_1_s")?;
    positive(width_2_s, "width_2_s")?;
    Ok(2.0 * (retention_time_2_s - retention_time_1_s).abs() / (width_1_s + width_2_s))
}

/// Van Deemter plate height `H = A + B/u + C*u`.
pub fn van_deemter_plate_height_m(
    a_m: f64,
    b_m2_per_s: f64,
    c_s: f64,
    linear_velocity_m_per_s: f64,
) -> Result<f64, AnalyticalError> {
    finite(a_m, "a_m")?;
    finite(b_m2_per_s, "b_m2_per_s")?;
    finite(c_s, "c_s")?;
    positive(linear_velocity_m_per_s, "linear_velocity_m_per_s")?;
    if a_m < 0.0 || b_m2_per_s < 0.0 || c_s < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "Van Deemter coefficients must be non-negative".to_owned(),
        ));
    }
    Ok(a_m + b_m2_per_s / linear_velocity_m_per_s + c_s * linear_velocity_m_per_s)
}

/// GC Kovats retention index from adjusted retention times of bracketing
/// n-alkanes and the analyte.
pub fn kovats_index(
    carbon_left: f64,
    carbon_right: f64,
    adjusted_rt_left: f64,
    adjusted_rt_right: f64,
    adjusted_rt_analyte: f64,
) -> Result<f64, AnalyticalError> {
    finite(carbon_left, "carbon_left")?;
    finite(carbon_right, "carbon_right")?;
    positive(adjusted_rt_left, "adjusted_rt_left")?;
    positive(adjusted_rt_right, "adjusted_rt_right")?;
    positive(adjusted_rt_analyte, "adjusted_rt_analyte")?;
    if carbon_right <= carbon_left || adjusted_rt_right <= adjusted_rt_left {
        return Err(AnalyticalError::InvalidInput(
            "right bracket must be larger than left bracket".to_owned(),
        ));
    }
    if adjusted_rt_analyte <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "analyte adjusted retention time must be positive".to_owned(),
        ));
    }
    Ok(100.0
        * (carbon_left
            + (carbon_right - carbon_left) * (adjusted_rt_analyte / adjusted_rt_left).ln()
                / (adjusted_rt_right / adjusted_rt_left).ln()))
}

/// Seeded retention-time drift/noise model for one run.
pub fn observed_retention_time_s(
    true_retention_time_s: f64,
    drift_s_per_run: f64,
    noise_sigma_s: f64,
    seed: u64,
    run_index: u64,
    peak_index: u64,
) -> Result<f64, AnalyticalError> {
    positive(true_retention_time_s, "true_retention_time_s")?;
    finite(drift_s_per_run, "drift_s_per_run")?;
    finite(noise_sigma_s, "noise_sigma_s")?;
    if noise_sigma_s < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "retention noise sigma must be non-negative".to_owned(),
        ));
    }
    let stream = derive_stream_seed(
        seed,
        "chromatography.retention",
        run_index,
        peak_index,
        "detector",
    );
    let mut rng = SeededRng::new(stream);
    let noise = if noise_sigma_s > 0.0 {
        rng.normal(0.0, noise_sigma_s)
    } else {
        0.0
    };
    Ok(true_retention_time_s + drift_s_per_run * run_index as f64 + noise)
}

/// Calibrated chromatographic concentration from peak area and response factor.
pub fn concentration_from_peak_area(
    peak_area: f64,
    response_factor: f64,
    dilution_factor: f64,
    response_uncertainty: Option<f64>,
    response_factor_uncertainty: Option<f64>,
) -> Result<Measurement, AnalyticalError> {
    finite(peak_area, "peak_area")?;
    positive(response_factor, "response_factor")?;
    positive(dilution_factor, "dilution_factor")?;
    if peak_area < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "peak area must be non-negative".to_owned(),
        ));
    }
    let concentration = peak_area / response_factor * dilution_factor;
    let uncertainty = match (response_uncertainty, response_factor_uncertainty) {
        (Some(au), Some(rfu)) if au >= 0.0 && rfu >= 0.0 => {
            let c1 = au / response_factor;
            let c2 = peak_area * rfu / (response_factor * response_factor);
            Some((c1 * c1 + c2 * c2).sqrt() * dilution_factor)
        }
        _ => None,
    };
    let mut warnings = Vec::new();
    if uncertainty.is_none() {
        warnings.push(
            "uncertainty Unknown: peak-area and response-factor uncertainties are required"
                .to_owned(),
        );
    }
    Ok(Measurement::known(
        "concentration",
        concentration,
        "concentration unit supplied by response factor",
        uncertainty,
        AccuracyLabel::Calculated,
        "Chromatographic calibration: c = peak_area / response_factor * dilution_factor",
        vec!["Linear detector response and declared response factor are assumed valid.".to_owned()],
        warnings,
        Vec::new(),
        true,
    ))
}

/// One peak for synthetic chromatogram generation.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromatogramPeak {
    /// Compound/peak identifier.
    pub compound_id: String,
    /// Retention time in seconds.
    pub retention_time_s: f64,
    /// Plate number controlling Gaussian width.
    pub plate_number: f64,
    /// Integrated detector response (area).
    pub area: f64,
}

/// Sampling/noise settings for a simulated chromatogram.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromatogramSettings {
    /// Start time in seconds.
    pub start_time_s: f64,
    /// End time in seconds.
    pub end_time_s: f64,
    /// Sampling interval in seconds.
    pub sampling_interval_s: f64,
    /// Gaussian baseline noise standard deviation (signal units).
    pub noise_sigma: f64,
    /// Seed for deterministic baseline noise.
    pub seed: u64,
    /// Optional drift in signal units per second.
    pub drift_per_s: f64,
}

/// One sampled chromatogram point.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromatogramPoint {
    /// Time in seconds.
    pub time_s: f64,
    /// Total detector signal (sum of Gaussian peaks + baseline).
    pub signal: f64,
}

/// Simulated chromatogram.
#[derive(Debug, Clone, PartialEq)]
pub struct Chromatogram {
    /// Sampled signal points.
    pub points: Vec<ChromatogramPoint>,
    /// Peak specifications used.
    pub peaks: Vec<ChromatogramPeak>,
    /// Integral of the generated signal over the sampled window.
    pub integrated_signal: f64,
    /// Pairwise resolutions between peaks sorted by retention time.
    pub resolutions: Vec<f64>,
    /// Method/assumption description.
    pub method: String,
    /// Assumptions.
    pub assumptions: Vec<String>,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Simulate Gaussian chromatogram peaks plus baseline drift and seeded noise.
pub fn simulate_chromatogram(
    peaks: &[ChromatogramPeak],
    settings: &ChromatogramSettings,
) -> Result<Chromatogram, AnalyticalError> {
    if peaks.is_empty() {
        return Err(AnalyticalError::MissingParameter(
            "chromatography.peaks".to_owned(),
        ));
    }
    for (value, label) in [
        (settings.start_time_s, "start_time_s"),
        (settings.end_time_s, "end_time_s"),
        (settings.sampling_interval_s, "sampling_interval_s"),
        (settings.noise_sigma, "noise_sigma"),
        (settings.drift_per_s, "drift_per_s"),
    ] {
        finite(value, label)?;
    }
    positive(settings.sampling_interval_s, "sampling_interval_s")?;
    if settings.end_time_s <= settings.start_time_s {
        return Err(AnalyticalError::InvalidInput(
            "chromatogram end time must exceed start time".to_owned(),
        ));
    }
    if settings.noise_sigma < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "chromatogram noise sigma must be non-negative".to_owned(),
        ));
    }
    for (index, peak) in peaks.iter().enumerate() {
        positive(
            peak.retention_time_s,
            &format!("peaks[{index}].retention_time_s"),
        )?;
        positive(peak.plate_number, &format!("peaks[{index}].plate_number"))?;
        if !peak.area.is_finite() || peak.area < 0.0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "peaks[{index}].area must be finite and non-negative"
            )));
        }
    }
    let count = ((settings.end_time_s - settings.start_time_s) / settings.sampling_interval_s)
        .floor() as usize
        + 1;
    if count > 1_000_000 {
        return Err(AnalyticalError::InvalidInput(
            "chromatogram sampling would exceed 1,000,000 points".to_owned(),
        ));
    }
    let mut sorted = peaks.to_vec();
    sorted.sort_by(|a, b| {
        a.retention_time_s
            .partial_cmp(&b.retention_time_s)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut points = Vec::with_capacity(count);
    let mut rng = SeededRng::new(derive_stream_seed(
        settings.seed,
        "chromatography.signal",
        0,
        0,
        "detector",
    ));
    let mut integrated_signal = 0.0;
    for index in 0..count {
        let time_s = settings.start_time_s + index as f64 * settings.sampling_interval_s;
        let mut signal = settings.drift_per_s * time_s;
        for peak in &sorted {
            let sigma = peak.retention_time_s / peak.plate_number.sqrt();
            if sigma <= 0.0 {
                continue;
            }
            let delta = time_s - peak.retention_time_s;
            let gaussian = (-0.5 * (delta / sigma).powi(2)).exp()
                / (sigma * (2.0 * std::f64::consts::PI).sqrt());
            signal += peak.area * gaussian;
        }
        if settings.noise_sigma > 0.0 {
            signal += rng.normal(0.0, settings.noise_sigma);
        }
        integrated_signal += signal * settings.sampling_interval_s;
        points.push(ChromatogramPoint { time_s, signal });
    }
    let mut resolutions = Vec::new();
    for pair in sorted.windows(2) {
        let [a, b] = pair else { continue };
        let width_a = 4.0 * a.retention_time_s / a.plate_number.sqrt();
        let width_b = 4.0 * b.retention_time_s / b.plate_number.sqrt();
        resolutions.push(hplc_resolution(
            a.retention_time_s,
            b.retention_time_s,
            width_a,
            width_b,
        )?);
    }
    Ok(Chromatogram {
        points,
        peaks: sorted,
        integrated_signal,
        resolutions,
        method: "Gaussian chromatogram peaks with width sigma = t_R/sqrt(N), detector area response, optional baseline drift and seeded noise".to_owned(),
        assumptions: vec![
            "Peaks are Gaussian with constant plate number; no tailing/fronting, gradient programming, column aging or detector saturation is included."
                .to_owned(),
            "Peak areas and retention/plate parameters are user/sourced method records; baseline integration includes drift/noise."
                .to_owned(),
        ],
        warnings: vec![
            "Sampled integration approximates peak area by rectangle sum; use fine sampling relative to peak width for quantitative integration."
                .to_owned(),
        ],
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn tlc_and_resolution_formulas_match_definitions() {
        assert!((rf_from_distances(2.5, 10.0).unwrap() - 0.25).abs() < 1.0e-12);
        assert!(rf_from_distances(11.0, 10.0).is_err());
        let rs = chromatographic_resolution(1.0, 2.0, 0.2, 0.2).unwrap();
        assert!((rs - 5.0).abs() < 1.0e-12);
    }

    #[test]
    fn retention_and_plate_number_are_analytic() {
        let tr = retention_time_s(10.0, 3.0).unwrap();
        assert!((tr - 40.0).abs() < 1.0e-12);
        assert!((retention_factor(10.0, 40.0).unwrap() - 3.0).abs() < 1.0e-12);
        let width = baseline_width_s(40.0, 1600.0).unwrap();
        assert!((width - 4.0).abs() < 1.0e-12);
        assert!((plate_number_baseline(40.0, width).unwrap() - 1600.0).abs() < 1.0e-9);
        let half_height_width = width / 1.699;
        let expected_half_height = 5.54 * (40.0_f64 / half_height_width).powi(2);
        assert!(
            (plate_number_half_height(40.0, half_height_width).unwrap() - expected_half_height)
                .abs()
                < 1.0e-9
        );
        let rs = hplc_resolution(10.0, 12.0, 0.5, 0.5).unwrap();
        assert!((rs - 4.0).abs() < 1.0e-12);
    }

    #[test]
    fn van_deemter_has_expected_minimum() {
        let a: f64 = 1.0;
        let b: f64 = 1.0;
        let c: f64 = 1.0;
        let optimum_u = (b / c).sqrt();
        let h_opt = van_deemter_plate_height_m(a, b, c, optimum_u).unwrap();
        assert!((h_opt - 3.0).abs() < 1.0e-12);
        assert!(van_deemter_plate_height_m(a, b, c, optimum_u * 2.0).unwrap() > h_opt);
    }

    #[test]
    fn kovats_and_seeded_drift_are_reproducible() {
        let index = kovats_index(10.0, 11.0, 10.0, 20.0, 10.0 * 2.0_f64.sqrt()).unwrap();
        assert!((index - 1050.0).abs() < 1.0e-9);
        let a = observed_retention_time_s(100.0, 0.5, 0.1, 7, 3, 1).unwrap();
        let b = observed_retention_time_s(100.0, 0.5, 0.1, 7, 3, 1).unwrap();
        assert_eq!(a.to_bits(), b.to_bits());
        assert!(a > 101.0);
    }

    #[test]
    fn chromatogram_synthesis_integrates_area_and_resolves_peaks() {
        let peaks = [
            ChromatogramPeak {
                compound_id: "a".to_owned(),
                retention_time_s: 10.0,
                plate_number: 10_000.0,
                area: 1.0,
            },
            ChromatogramPeak {
                compound_id: "b".to_owned(),
                retention_time_s: 12.0,
                plate_number: 10_000.0,
                area: 1.0,
            },
        ];
        let settings = ChromatogramSettings {
            start_time_s: 8.0,
            end_time_s: 14.0,
            sampling_interval_s: 0.002,
            noise_sigma: 0.0,
            seed: 1,
            drift_per_s: 0.0,
        };
        let chromatogram = simulate_chromatogram(&peaks, &settings).unwrap();
        // Each peak has area 1; total integrated signal over window ~2.
        assert!((chromatogram.integrated_signal - 2.0).abs() < 0.02);
        assert_eq!(chromatogram.resolutions.len(), 1);
        assert!(chromatogram.resolutions[0] > 1.5);
        let noisy_settings = ChromatogramSettings {
            noise_sigma: 0.001,
            seed: 11,
            ..settings.clone()
        };
        let first = simulate_chromatogram(&peaks, &noisy_settings).unwrap();
        let second = simulate_chromatogram(&peaks, &noisy_settings).unwrap();
        assert_eq!(first.points.len(), second.points.len());
        for (a, b) in first.points.iter().zip(&second.points) {
            assert_eq!(a.signal.to_bits(), b.signal.to_bits());
        }
    }

    #[test]
    fn peak_area_calibration_reports_unknown_uncertainty_without_inputs() {
        let result = concentration_from_peak_area(100.0, 50.0, 2.0, None, None).unwrap();
        assert!((result.value.unwrap() - 4.0).abs() < 1.0e-12);
        assert!(result.uncertainty.is_none());
        let with_u = concentration_from_peak_area(100.0, 50.0, 2.0, Some(1.0), Some(0.5)).unwrap();
        assert!(with_u.uncertainty.unwrap() > 0.0);
    }
}
