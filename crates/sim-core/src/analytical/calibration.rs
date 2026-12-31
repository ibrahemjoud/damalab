//! Calibration and method-validation calculations.
//!
//! These are documented statistical formulas, not regulatory certification.
//! In particular LOD/LOQ use the commonly cited ICH-style expressions
//! `LOD = 3.3 * sigma / S` and `LOQ = 10 * sigma / S`, where `sigma` is the
//! standard deviation of replicate blank responses and `S` is the calibration
//! slope. Acceptance criteria are never invented here.

use std::fmt;

use crate::accuracy::AccuracyLabel;

/// One calibration standard measurement.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationStandard {
    /// Known standard concentration (or amount) in the method's declared unit.
    pub concentration: f64,
    /// Observed response in the method's declared unit.
    pub response: f64,
    /// Optional response standard uncertainty for weighted least squares.
    pub response_uncertainty: Option<f64>,
}

/// Result of a linear calibration fit.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearCalibration {
    /// Fitted slope (response per concentration).
    pub slope: f64,
    /// Fitted intercept.
    pub intercept: f64,
    /// Coefficient of determination R^2.
    pub r_squared: f64,
    /// Residual sum of squares.
    pub residual_sum_of_squares: f64,
    /// Number of standards.
    pub n: usize,
    /// True when weighted least squares was used.
    pub weighted: bool,
}

/// Detection and quantification limits derived from blank replicates.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectionLimits {
    /// Blank standard deviation used in the formula.
    pub blank_standard_deviation: f64,
    /// Calibration slope used in the formula.
    pub slope: f64,
    /// Limit of detection (`3.3 * sigma / S`).
    pub lod: f64,
    /// Limit of quantification (`10 * sigma / S`).
    pub loq: f64,
    /// Number of blank replicates.
    pub blank_replicates: usize,
}

/// One recovery observation (spike/known addition).
#[derive(Debug, Clone, PartialEq)]
pub struct RecoveryObservation {
    /// Measured response or concentration.
    pub measured: f64,
    /// Known true spike/added value in the same units.
    pub true_value: f64,
}

/// Complete optional validation data set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MethodValidationInput {
    /// Calibration standards (at least two required for a linear fit).
    pub calibration: Vec<CalibrationStandard>,
    /// Replicate blank responses.
    pub blanks: Vec<f64>,
    /// Spike/recovery observations.
    pub recovery: Vec<RecoveryObservation>,
    /// Blank response used for blank-corrected recovery, when applicable.
    pub recovery_blank: Option<f64>,
    /// Calibration slope in neat solvent, for matrix effect.
    pub neat_slope: Option<f64>,
    /// Calibration slope in sample matrix, for matrix effect.
    pub matrix_slope: Option<f64>,
    /// Replicate measurements at one level, for precision.
    pub precision_replicates: Vec<f64>,
}

/// Results of method-validation calculations.
#[derive(Debug, Clone, PartialEq)]
pub struct MethodValidationResult {
    /// Linear calibration, when enough standards were supplied.
    pub calibration: Option<LinearCalibration>,
    /// Detection/quantification limits, when blanks and a positive slope exist.
    pub detection_limits: Option<DetectionLimits>,
    /// Linearity metric (R^2) from the calibration fit.
    pub linearity_r_squared: Option<f64>,
    /// Mean blank-corrected recovery in percent.
    pub recovery_percent: Option<f64>,
    /// Matrix effect in percent: `(matrix_slope - neat_slope) / neat_slope * 100`.
    pub matrix_effect_percent: Option<f64>,
    /// Relative standard deviation (RSD) of precision replicates in percent.
    pub precision_rsd_percent: Option<f64>,
    /// Explicit reasons a requested/possible calculation is unavailable.
    pub unknown: Vec<String>,
    /// Method description shown to the user.
    pub method: String,
    /// Accuracy label for the simulated validation calculation.
    pub accuracy: AccuracyLabel,
    /// Warnings about assumptions and limits.
    pub warnings: Vec<String>,
}

impl fmt::Display for MethodValidationResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(cal) = &self.calibration {
            writeln!(
                f,
                "calibration: slope={:.6e} intercept={:.6e} R^2={:.6} n={} weighted={}",
                cal.slope, cal.intercept, cal.r_squared, cal.n, cal.weighted
            )?;
        } else {
            writeln!(f, "calibration: Unknown")?;
        }
        if let Some(limits) = &self.detection_limits {
            writeln!(
                f,
                "LOD={:.6e} LOQ={:.6e} (blank SD={:.6e}, slope={:.6e}, blanks={})",
                limits.lod,
                limits.loq,
                limits.blank_standard_deviation,
                limits.slope,
                limits.blank_replicates
            )?;
        } else {
            writeln!(f, "LOD/LOQ: Unknown")?;
        }
        match self.recovery_percent {
            Some(value) => writeln!(f, "recovery={value:.3}%")?,
            None => writeln!(f, "recovery: Unknown")?,
        }
        match self.matrix_effect_percent {
            Some(value) => writeln!(f, "matrix effect={value:.3}%")?,
            None => writeln!(f, "matrix effect: Unknown")?,
        }
        match self.precision_rsd_percent {
            Some(value) => writeln!(f, "precision RSD={value:.3}%")?,
            None => writeln!(f, "precision RSD: Unknown")?,
        }
        for reason in &self.unknown {
            writeln!(f, "unknown: {reason}")?;
        }
        for warning in &self.warnings {
            writeln!(f, "warning: {warning}")?;
        }
        Ok(())
    }
}

fn finite(value: f64, label: &str) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{label} must be finite"))
    }
}

/// Fit `response = slope * concentration + intercept`.
///
/// Ordinary least squares is used unless every standard supplies a positive
/// finite response uncertainty, in which case weighted least squares with
/// weights `1 / uncertainty^2` is used.
pub fn fit_linear(standards: &[CalibrationStandard]) -> Result<LinearCalibration, String> {
    if standards.len() < 2 {
        return Err("at least two calibration standards are required".to_owned());
    }
    for (index, standard) in standards.iter().enumerate() {
        finite(
            standard.concentration,
            &format!("standards[{index}].concentration"),
        )?;
        finite(standard.response, &format!("standards[{index}].response"))?;
    }
    let weighted = standards.iter().all(|standard| {
        standard
            .response_uncertainty
            .is_some_and(|u| u.is_finite() && u > 0.0)
    });
    let mut sum_w = 0.0;
    let mut sum_wx = 0.0;
    let mut sum_wy = 0.0;
    let mut sum_wxx = 0.0;
    let mut sum_wxy = 0.0;
    for standard in standards {
        let weight = if weighted {
            1.0 / standard.response_uncertainty.map(|u| u * u).unwrap_or(1.0)
        } else {
            1.0
        };
        let x = standard.concentration;
        let y = standard.response;
        sum_w += weight;
        sum_wx += weight * x;
        sum_wy += weight * y;
        sum_wxx += weight * x * x;
        sum_wxy += weight * x * y;
    }
    let denominator = sum_w * sum_wxx - sum_wx * sum_wx;
    if denominator.abs() <= f64::EPSILON * sum_w.abs().max(1.0) {
        return Err("calibration concentrations have zero variance".to_owned());
    }
    let slope = (sum_w * sum_wxy - sum_wx * sum_wy) / denominator;
    let intercept = (sum_wy - slope * sum_wx) / sum_w;
    let mean_y = sum_wy / sum_w;
    let mut residual_sum_of_squares = 0.0;
    let mut total_sum_of_squares = 0.0;
    for standard in standards {
        let weight = if weighted {
            1.0 / standard.response_uncertainty.map(|u| u * u).unwrap_or(1.0)
        } else {
            1.0
        };
        let predicted = slope * standard.concentration + intercept;
        residual_sum_of_squares += weight * (standard.response - predicted).powi(2);
        total_sum_of_squares += weight * (standard.response - mean_y).powi(2);
    }
    let r_squared = if total_sum_of_squares > 0.0 {
        1.0 - residual_sum_of_squares / total_sum_of_squares
    } else if residual_sum_of_squares == 0.0 {
        1.0
    } else {
        0.0
    };
    Ok(LinearCalibration {
        slope,
        intercept,
        r_squared,
        residual_sum_of_squares,
        n: standards.len(),
        weighted,
    })
}

/// Compute LOD and LOQ from replicate blanks and a calibration slope.
///
/// `sigma` is the sample standard deviation (`n - 1` denominator) of the
/// blank responses. At least two finite blanks and a positive finite slope
/// are required; otherwise no limit is invented.
pub fn detection_limits(slope: f64, blanks: &[f64]) -> Result<DetectionLimits, String> {
    finite(slope, "slope")?;
    if slope <= 0.0 {
        return Err("calibration slope must be positive for LOD/LOQ".to_owned());
    }
    if blanks.len() < 2 {
        return Err("at least two blank replicates are required for LOD/LOQ".to_owned());
    }
    for (index, blank) in blanks.iter().enumerate() {
        finite(*blank, &format!("blanks[{index}]"))?;
    }
    let mean = blanks.iter().sum::<f64>() / blanks.len() as f64;
    let variance = blanks
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / (blanks.len() - 1) as f64;
    let blank_standard_deviation = variance.sqrt();
    Ok(DetectionLimits {
        blank_standard_deviation,
        slope,
        lod: 3.3 * blank_standard_deviation / slope,
        loq: 10.0 * blank_standard_deviation / slope,
        blank_replicates: blanks.len(),
    })
}

/// Blank-corrected recovery in percent.
pub fn recovery_percent(measured: f64, true_value: f64, blank: f64) -> Result<f64, String> {
    finite(measured, "measured")?;
    finite(true_value, "true_value")?;
    finite(blank, "blank")?;
    if (true_value - blank).abs() <= f64::EPSILON {
        return Err("true value minus blank must be non-zero".to_owned());
    }
    Ok((measured - blank) / (true_value - blank) * 100.0)
}

/// Matrix effect in percent from matrix and neat calibration slopes.
pub fn matrix_effect_percent(matrix_slope: f64, neat_slope: f64) -> Result<f64, String> {
    finite(matrix_slope, "matrix_slope")?;
    finite(neat_slope, "neat_slope")?;
    if neat_slope == 0.0 {
        return Err("neat slope must be non-zero for matrix effect".to_owned());
    }
    Ok((matrix_slope - neat_slope) / neat_slope * 100.0)
}

/// Relative standard deviation in percent of replicate measurements.
pub fn precision_rsd_percent(replicates: &[f64]) -> Result<f64, String> {
    if replicates.len() < 2 {
        return Err("at least two replicates are required for precision".to_owned());
    }
    for (index, value) in replicates.iter().enumerate() {
        finite(*value, &format!("replicates[{index}]"))?;
    }
    let mean = replicates.iter().sum::<f64>() / replicates.len() as f64;
    if mean == 0.0 {
        return Err("mean of replicates is zero; RSD is undefined".to_owned());
    }
    let variance = replicates
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / (replicates.len() - 1) as f64;
    Ok(variance.sqrt() / mean.abs() * 100.0)
}

/// Run all validation calculations supported by the supplied data.
///
/// Missing data produce `None` fields and explicit `unknown` reasons rather
/// than defaults. The returned result is descriptive; no acceptance limits or
/// regulatory compliance are inferred.
pub fn validate_method(input: &MethodValidationInput) -> MethodValidationResult {
    let mut unknown = Vec::new();
    let mut warnings = vec![
        "Validation calculations use documented statistical formulas; they do not establish FDA or ICH compliance."
            .to_owned(),
        "LOD uses 3.3*sigma/S and LOQ uses 10*sigma/S with sample standard deviation of blanks and calibration slope."
            .to_owned(),
        "Acceptance criteria, sample preparation and matrix validity must be supplied by the user/protocol."
            .to_owned(),
    ];
    let calibration = if input.calibration.len() >= 2 {
        match fit_linear(&input.calibration) {
            Ok(fit) => Some(fit),
            Err(error) => {
                unknown.push(format!("calibration: {error}"));
                None
            }
        }
    } else {
        unknown.push("calibration: fewer than two standards".to_owned());
        None
    };
    let linearity_r_squared = calibration.as_ref().map(|fit| fit.r_squared);
    let detection_limits = match (&calibration, input.blanks.len()) {
        (Some(fit), count) if count >= 2 => match detection_limits(fit.slope, &input.blanks) {
            Ok(limits) => Some(limits),
            Err(error) => {
                unknown.push(format!("LOD/LOQ: {error}"));
                None
            }
        },
        (Some(_), _) => {
            unknown.push("LOD/LOQ: fewer than two blank replicates".to_owned());
            None
        }
        (None, _) => {
            unknown.push("LOD/LOQ: calibration unavailable".to_owned());
            None
        }
    };
    let recovery_percent = if input.recovery.is_empty() {
        unknown.push("recovery: no recovery observations".to_owned());
        None
    } else if let Some(blank) = input.recovery_blank {
        let mut values = Vec::with_capacity(input.recovery.len());
        let mut failed = None;
        for observation in &input.recovery {
            match recovery_percent(observation.measured, observation.true_value, blank) {
                Ok(value) => values.push(value),
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        if let Some(error) = failed {
            unknown.push(format!("recovery: {error}"));
            None
        } else {
            Some(values.iter().sum::<f64>() / values.len() as f64)
        }
    } else {
        unknown.push("recovery: blank response not supplied".to_owned());
        None
    };
    let matrix_effect_percent = match (input.matrix_slope, input.neat_slope) {
        (Some(matrix), Some(neat)) => match matrix_effect_percent(matrix, neat) {
            Ok(value) => Some(value),
            Err(error) => {
                unknown.push(format!("matrix effect: {error}"));
                None
            }
        },
        _ => {
            unknown.push("matrix effect: neat and matrix slopes are required".to_owned());
            None
        }
    };
    let precision_rsd_percent = if input.precision_replicates.len() >= 2 {
        match precision_rsd_percent(&input.precision_replicates) {
            Ok(value) => Some(value),
            Err(error) => {
                unknown.push(format!("precision: {error}"));
                None
            }
        }
    } else {
        unknown.push("precision: fewer than two replicates".to_owned());
        None
    };
    if let Some(fit) = &calibration {
        if fit.r_squared < 0.999 {
            warnings.push(format!(
                "calibration R^2 = {:.6}; linearity over the tested range should be reviewed",
                fit.r_squared
            ));
        }
        if fit.n == 2 {
            warnings.push(
                "only two calibration standards: R^2 is not a meaningful linearity check"
                    .to_owned(),
            );
        }
    }
    MethodValidationResult {
        calibration,
        detection_limits,
        linearity_r_squared,
        recovery_percent,
        matrix_effect_percent,
        precision_rsd_percent,
        unknown,
        method: "Calibration/validation statistics: OLS or WLS linear fit; ICH-style LOD/LOQ (3.3*sigma/S, 10*sigma/S); blank-corrected recovery; matrix slope ratio; sample RSD; first-order/descriptive propagation only".to_owned(),
        accuracy: AccuracyLabel::Calculated,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn standards() -> Vec<CalibrationStandard> {
        vec![
            CalibrationStandard {
                concentration: 0.0,
                response: 0.0,
                response_uncertainty: None,
            },
            CalibrationStandard {
                concentration: 1.0,
                response: 2.0,
                response_uncertainty: None,
            },
            CalibrationStandard {
                concentration: 2.0,
                response: 4.0,
                response_uncertainty: None,
            },
        ]
    }

    #[test]
    fn linear_fit_recovers_exact_synthetic_line() {
        let fit = fit_linear(&standards()).unwrap();
        assert!((fit.slope - 2.0).abs() < 1.0e-12);
        assert!(fit.intercept.abs() < 1.0e-12);
        assert!((fit.r_squared - 1.0).abs() < 1.0e-12);
        assert!(!fit.weighted);
    }

    #[test]
    fn weighted_fit_uses_supplied_uncertainties() {
        let mut data = standards();
        for standard in &mut data {
            standard.response_uncertainty = Some(0.1);
        }
        let fit = fit_linear(&data).unwrap();
        assert!(fit.weighted);
        assert!((fit.slope - 2.0).abs() < 1.0e-12);
    }

    #[test]
    fn lod_loq_follow_documented_formulas() {
        let limits = detection_limits(2.0, &[0.0, 0.02, -0.02]).unwrap();
        let expected_sd = 0.02;
        assert!((limits.blank_standard_deviation - expected_sd).abs() < 1.0e-12);
        assert!((limits.lod - 3.3 * expected_sd / 2.0).abs() < 1.0e-12);
        assert!((limits.loq - 10.0 * expected_sd / 2.0).abs() < 1.0e-12);
        assert!(detection_limits(2.0, &[0.0]).is_err());
        assert!(detection_limits(0.0, &[0.0, 0.1]).is_err());
    }

    #[test]
    fn recovery_matrix_and_precision_formulas() {
        assert!((recovery_percent(10.0, 10.0, 0.0).unwrap() - 100.0).abs() < 1.0e-12);
        assert!((recovery_percent(9.5, 10.0, 0.0).unwrap() - 95.0).abs() < 1.0e-12);
        assert!((matrix_effect_percent(0.9, 1.0).unwrap() - (-10.0)).abs() < 1.0e-12);
        assert!((precision_rsd_percent(&[10.0, 10.0, 10.0]).unwrap()).abs() < 1.0e-12);
    }

    #[test]
    fn validation_reports_unknown_without_inventing_data() {
        let result = validate_method(&MethodValidationInput::default());
        assert!(result.calibration.is_none());
        assert!(result.detection_limits.is_none());
        assert!(result.recovery_percent.is_none());
        assert!(result.matrix_effect_percent.is_none());
        assert!(result.precision_rsd_percent.is_none());
        assert!(result.unknown.len() >= 5);
        assert!(result.warnings.iter().any(|w| w.contains("compliance")));
    }

    #[test]
    fn validation_uses_synthetic_data_end_to_end() {
        let input = MethodValidationInput {
            calibration: standards(),
            blanks: vec![0.0, 0.02, -0.02],
            recovery: vec![RecoveryObservation {
                measured: 9.5,
                true_value: 10.0,
            }],
            recovery_blank: Some(0.0),
            neat_slope: Some(1.0),
            matrix_slope: Some(0.9),
            precision_replicates: vec![10.0, 10.1, 9.9],
        };
        let result = validate_method(&input);
        assert!(result.calibration.is_some());
        assert!(result.detection_limits.is_some());
        assert!((result.recovery_percent.unwrap() - 95.0).abs() < 1.0e-12);
        assert!((result.matrix_effect_percent.unwrap() - (-10.0)).abs() < 1.0e-12);
        assert!(result.precision_rsd_percent.unwrap() > 0.0);
        assert_eq!(result.accuracy, AccuracyLabel::Calculated);
    }
}
