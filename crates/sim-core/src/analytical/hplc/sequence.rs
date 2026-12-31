//! Autosampler sequence processing: calibration, unknown inference,
//! integration, and validation wrappers (Milestone H5).

use crate::accuracy::AccuracyLabel;
use crate::analytical::Measurement;
use crate::analytical::calibration::{
    CalibrationStandard, MethodValidationInput, MethodValidationResult, RecoveryObservation,
    detection_limits, fit_linear, validate_method,
};
use crate::analytical::hplc::HplcError;

/// One calibration standard as concentration and measured peak area.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationPoint {
    /// Known standard concentration.
    pub concentration: f64,
    /// Measured/integrated peak area.
    pub peak_area: f64,
}

/// Calibration fit with regression diagnostics for uncertainty propagation.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationFit {
    /// Fitted slope.
    pub slope: f64,
    /// Fitted intercept.
    pub intercept: f64,
    /// Coefficient of determination.
    pub r_squared: f64,
    /// Number of standards.
    pub n: usize,
    /// Mean standard concentration.
    pub x_mean: f64,
    /// Mean standard peak area.
    pub y_mean: f64,
    /// Sum of squared concentration deviations.
    pub sxx: f64,
    /// Residual standard deviation `sqrt(SSE/(n-2))`, when n>2.
    pub residual_standard_deviation: Option<f64>,
}

impl CalibrationFit {
    /// Infer concentration from a peak area with propagated calibration
    /// uncertainty. Hidden truth is not a parameter of this function.
    pub fn infer_concentration(
        &self,
        peak_area: f64,
        dilution_factor: f64,
    ) -> Result<Measurement, HplcError> {
        if !peak_area.is_finite() || !dilution_factor.is_finite() || dilution_factor <= 0.0 {
            return Err(HplcError::InvalidInput(
                "peak area must be finite and dilution factor positive/finite".to_owned(),
            ));
        }
        if self.slope == 0.0 {
            return Err(HplcError::InvalidInput(
                "calibration slope must be non-zero".to_owned(),
            ));
        }
        let value = (peak_area - self.intercept) / self.slope * dilution_factor;
        let mut warnings = Vec::new();
        let uncertainty = if let Some(residual_sd) = self.residual_standard_deviation {
            if self.n > 2 && self.sxx > 0.0 {
                let mean_term = 1.0 / self.n as f64;
                let response_term =
                    (peak_area - self.y_mean).powi(2) / (self.slope * self.slope * self.sxx);
                Some(
                    residual_sd / self.slope.abs()
                        * (1.0 + mean_term + response_term).sqrt()
                        * dilution_factor,
                )
            } else {
                warnings.push(
                    "calibration uncertainty unavailable: need n>2 standards and nonzero Sxx"
                        .to_owned(),
                );
                None
            }
        } else {
            warnings
                .push("calibration uncertainty unavailable: fewer than three standards".to_owned());
            None
        };
        if value < 0.0 {
            warnings.push(
                "inferred concentration is negative; check blank/calibration/peak".to_owned(),
            );
        }
        Ok(Measurement::known(
            "concentration",
            value,
            "concentration unit of standards",
            uncertainty,
            AccuracyLabel::Estimated,
            "External-standard calibration: c=(area-intercept)/slope*dilution; prediction uncertainty from regression residual and leverage",
            vec![
                "Linear calibration over the standard range is assumed; hidden true concentration is not used in inference."
                    .to_owned(),
            ],
            warnings,
            Vec::new(),
            true,
        ))
    }
}

/// Fit a linear calibration from standards using the shared `fit_linear`.
pub fn fit_calibration(standards: &[CalibrationPoint]) -> Result<CalibrationFit, HplcError> {
    if standards.len() < 2 {
        return Err(HplcError::MissingParameter(
            "at least two calibration standards are required".to_owned(),
        ));
    }
    let calibration_standards: Vec<CalibrationStandard> = standards
        .iter()
        .map(|point| CalibrationStandard {
            concentration: point.concentration,
            response: point.peak_area,
            response_uncertainty: None,
        })
        .collect();
    let fit = fit_linear(&calibration_standards).map_err(HplcError::InvalidInput)?;
    let n = standards.len() as f64;
    let x_mean = standards.iter().map(|p| p.concentration).sum::<f64>() / n;
    let y_mean = standards.iter().map(|p| p.peak_area).sum::<f64>() / n;
    let sxx = standards
        .iter()
        .map(|p| (p.concentration - x_mean).powi(2))
        .sum::<f64>();
    let residual_standard_deviation = if standards.len() > 2 {
        let sse = standards
            .iter()
            .map(|point| {
                (point.peak_area - (fit.slope * point.concentration + fit.intercept)).powi(2)
            })
            .sum::<f64>();
        Some((sse / (standards.len() - 2) as f64).sqrt())
    } else {
        None
    };
    Ok(CalibrationFit {
        slope: fit.slope,
        intercept: fit.intercept,
        r_squared: fit.r_squared,
        n: standards.len(),
        x_mean,
        y_mean,
        sxx,
        residual_standard_deviation,
    })
}

/// Autosampler sample kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceSampleKind {
    /// Blank injection.
    Blank,
    /// Calibration standard.
    Standard,
    /// Quality-control sample.
    Qc,
    /// Unknown sample to infer.
    Unknown,
}

/// One autosampler injection result.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceEntry {
    /// Sample/injection id.
    pub id: String,
    /// Sample kind.
    pub kind: SequenceSampleKind,
    /// Peak area from integration (or baseline for a blank).
    pub peak_area: f64,
    /// Known standard concentration for standard injections.
    pub standard_concentration: Option<f64>,
    /// Dilution factor applied to this sample.
    pub dilution_factor: f64,
}

/// An inferred sequence sample.
#[derive(Debug, Clone, PartialEq)]
pub struct InferredSample {
    /// Sample id.
    pub id: String,
    /// Sample kind.
    pub kind: SequenceSampleKind,
    /// Peak area used in inference.
    pub peak_area: f64,
    /// Inferred concentration measurement.
    pub concentration: Measurement,
}

/// Complete autosampler sequence result.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceResult {
    /// Calibration fit.
    pub calibration: CalibrationFit,
    /// Number of blank injections.
    pub blank_count: usize,
    /// Limit of detection in response (area) units, when blanks suffice.
    pub lod_area: Option<f64>,
    /// Limit of quantification in response (area) units, when blanks suffice.
    pub loq_area: Option<f64>,
    /// LOD expressed as concentration using the calibration slope.
    pub lod_concentration: Option<f64>,
    /// LOQ expressed as concentration using the calibration slope.
    pub loq_concentration: Option<f64>,
    /// Inferred QC/unknown samples.
    pub inferred: Vec<InferredSample>,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Process a sequence table into calibration, LOD/LOQ and inferred unknowns.
///
/// Hidden true concentrations are intentionally absent from
/// [`SequenceEntry`] for unknowns; recovery/validation is a separate step.
/// Standard entries must supply their known `standard_concentration`.
pub fn run_sequence(entries: &[SequenceEntry]) -> Result<SequenceResult, HplcError> {
    let mut standards = Vec::new();
    let mut blanks = Vec::new();
    let mut infer_entries = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if !entry.peak_area.is_finite() {
            return Err(HplcError::InvalidInput(format!(
                "entry {index} peak area must be finite"
            )));
        }
        if !entry.dilution_factor.is_finite() || entry.dilution_factor <= 0.0 {
            return Err(HplcError::InvalidInput(format!(
                "entry {index} dilution factor must be positive and finite"
            )));
        }
        match entry.kind {
            SequenceSampleKind::Blank => blanks.push(entry.peak_area),
            SequenceSampleKind::Standard => {
                let concentration = entry.standard_concentration.ok_or_else(|| {
                    HplcError::MissingParameter(format!(
                        "standard entry `{}` has no concentration",
                        entry.id
                    ))
                })?;
                if !concentration.is_finite() || concentration < 0.0 {
                    return Err(HplcError::InvalidInput(format!(
                        "standard entry `{}` concentration must be finite and non-negative",
                        entry.id
                    )));
                }
                standards.push(CalibrationPoint {
                    concentration,
                    peak_area: entry.peak_area,
                });
            }
            SequenceSampleKind::Qc | SequenceSampleKind::Unknown => infer_entries.push(entry),
        }
    }
    let calibration = fit_calibration(&standards)?;
    let mut warnings = Vec::new();
    let mut lod_area = None;
    let mut loq_area = None;
    let mut lod_concentration = None;
    let mut loq_concentration = None;
    match detection_limits(calibration.slope, &blanks) {
        Ok(limits) => {
            lod_area = Some(limits.lod);
            loq_area = Some(limits.loq);
            lod_concentration = Some(limits.lod / calibration.slope.abs());
            loq_concentration = Some(limits.loq / calibration.slope.abs());
            warnings.push(format!(
                "LOD/LOQ use 3.3*sigma/S and 10*sigma/S with {:.0} blank replicates; no regulatory compliance is claimed",
                limits.blank_replicates
            ));
        }
        Err(error) => {
            warnings.push(format!("LOD/LOQ unavailable: {error}"));
        }
    }
    let mut inferred = Vec::with_capacity(infer_entries.len());
    for entry in infer_entries {
        let measurement =
            calibration.infer_concentration(entry.peak_area, entry.dilution_factor)?;
        inferred.push(InferredSample {
            id: entry.id.clone(),
            kind: entry.kind,
            peak_area: entry.peak_area,
            concentration: measurement,
        });
    }
    if calibration.r_squared < 0.999 {
        warnings.push(format!(
            "calibration R^2 = {:.6}; review linearity over the tested range",
            calibration.r_squared
        ));
    }
    Ok(SequenceResult {
        calibration,
        blank_count: blanks.len(),
        lod_area,
        loq_area,
        lod_concentration,
        loq_concentration,
        inferred,
        warnings,
    })
}

/// Build and evaluate the documented ICH-style validation result from
/// calibration standard runs, blanks, recovery observations, precision
/// replicates and optional matrix/neat slopes.
///
/// Acceptance criteria are not invented; the returned result is descriptive.
pub fn validate_hplc_runs(
    standards: &[CalibrationPoint],
    blanks: &[f64],
    recovery: &[RecoveryObservation],
    recovery_blank: Option<f64>,
    precision_replicates: &[f64],
    matrix_slope: Option<f64>,
    neat_slope: Option<f64>,
) -> MethodValidationResult {
    let input = MethodValidationInput {
        calibration: standards
            .iter()
            .map(|point| CalibrationStandard {
                concentration: point.concentration,
                response: point.peak_area,
                response_uncertainty: None,
            })
            .collect(),
        blanks: blanks.to_vec(),
        recovery: recovery.to_vec(),
        recovery_blank,
        neat_slope,
        matrix_slope,
        precision_replicates: precision_replicates.to_vec(),
    };
    validate_method(&input)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::analytical::calibration::RecoveryObservation;

    fn linear_standards(slope: f64, intercept: f64) -> Vec<CalibrationPoint> {
        [0.1, 0.2, 0.4, 0.8]
            .iter()
            .map(|concentration| CalibrationPoint {
                concentration: *concentration,
                peak_area: slope * concentration + intercept,
            })
            .collect()
    }

    #[test]
    fn sequence_recovers_hidden_concentration_from_separate_truth() {
        let standards = linear_standards(1000.0, 2.0);
        let true_unknown = 0.33;
        let area = 1000.0 * true_unknown + 2.0;
        let entries = std::iter::once(SequenceEntry {
            id: "blank".to_owned(),
            kind: SequenceSampleKind::Blank,
            peak_area: 2.0,
            standard_concentration: None,
            dilution_factor: 1.0,
        })
        .chain(standards.into_iter().map(|point| SequenceEntry {
            id: format!("std-{}", point.concentration),
            kind: SequenceSampleKind::Standard,
            peak_area: point.peak_area,
            standard_concentration: Some(point.concentration),
            dilution_factor: 1.0,
        }))
        .chain([
            SequenceEntry {
                id: "unknown".to_owned(),
                kind: SequenceSampleKind::Unknown,
                peak_area: area,
                standard_concentration: None,
                dilution_factor: 1.0,
            },
            SequenceEntry {
                id: "unknown-same-area-different-hidden".to_owned(),
                kind: SequenceSampleKind::Unknown,
                peak_area: area,
                standard_concentration: None,
                dilution_factor: 1.0,
            },
        ])
        .collect::<Vec<_>>();
        let result = run_sequence(&entries).unwrap();
        let inferred = &result.inferred[0];
        assert!((inferred.concentration.value.unwrap() - true_unknown).abs() < 1.0e-12);
        assert_eq!(
            inferred.concentration.value.unwrap(),
            result.inferred[1].concentration.value.unwrap()
        );
        assert!(inferred.concentration.uncertainty.is_some());
    }

    #[test]
    fn lod_loq_and_validation_formulas_are_documented_synthetic() {
        let standards = linear_standards(2.0, 0.0);
        let blanks = [0.0, 0.02, -0.02];
        let validation = validate_hplc_runs(
            &standards,
            &blanks,
            &[RecoveryObservation {
                measured: 9.5,
                true_value: 10.0,
            }],
            Some(0.0),
            &[10.0, 10.1, 9.9],
            Some(0.9),
            Some(1.0),
        );
        let fit = fit_calibration(&standards).unwrap();
        assert!((fit.slope - 2.0).abs() < 1.0e-12);
        assert!(validation.detection_limits.is_some());
        assert!((validation.recovery_percent.unwrap() - 95.0).abs() < 1.0e-12);
        assert!((validation.matrix_effect_percent.unwrap() + 10.0).abs() < 1.0e-12);
        assert!(validation.precision_rsd_percent.unwrap() > 0.0);
        assert!(validation.warnings.iter().any(|w| w.contains("compliance")));
    }

    #[test]
    fn missing_standard_or_poor_sequence_is_rejected() {
        let entries = [SequenceEntry {
            id: "only-blank".to_owned(),
            kind: SequenceSampleKind::Blank,
            peak_area: 0.0,
            standard_concentration: None,
            dilution_factor: 1.0,
        }];
        assert!(run_sequence(&entries).is_err());
    }
}
