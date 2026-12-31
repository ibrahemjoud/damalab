//! Virtual titration driver.
//!
//! The driver makes no chemical assumptions of its own: it asks a caller
//! supplied input builder for the cumulative sample state at each dispensed
//! volume and invokes the existing equilibrium solver. This keeps `sim-core`
//! independent of data-pack parsers while still using the same solver.

use crate::accuracy::AccuracyLabel;
use crate::analytical::rng::{SeededRng, derive_stream_seed};
use crate::analytical::{AnalyticalError, Measurement, combined_relative_uncertainty};
use crate::equilibrium::{ActivityModel, AqueousModel, EquilibriumInput, solve_equilibrium};

/// Titration simulation settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TitrationSettings {
    /// Titrant concentration in mol/L (standardized value supplied by method).
    pub titrant_concentration_mol_per_l: f64,
    /// Initial sample aliquot volume in millilitres.
    pub initial_sample_volume_ml: f64,
    /// Maximum dispensed titrant volume in millilitres.
    pub max_volume_ml: f64,
    /// Titrant volume increment in millilitres.
    pub step_volume_ml: f64,
    /// Standard deviation of simulated pH-electrode noise in pH units.
    /// Zero means no added noise; parameters are user-defined/estimated.
    pub ph_noise_sigma: f64,
    /// Base seed for deterministic electrode noise.
    pub noise_seed: u64,
}

/// One solved titration point.
#[derive(Debug, Clone, PartialEq)]
pub struct TitrationPoint {
    /// Dispensed titrant volume in millilitres.
    pub volume_ml: f64,
    /// True equilibrium pH from `a_H+`.
    pub true_ph: f64,
    /// Observed pH after the documented electrode-noise model.
    pub observed_ph: f64,
    /// Electrode-noise standard deviation used for this point.
    pub ph_noise_standard_deviation: f64,
    /// Accuracy label for the simulated observation.
    pub accuracy: AccuracyLabel,
    /// Solver convergence flag.
    pub converged: bool,
    /// Maximum relative element-balance residual.
    pub max_element_relative_residual: f64,
    /// Absolute charge-balance residual in moles of elementary charge.
    pub charge_balance_mol: f64,
    /// Newton iterations used by the equilibrium solve.
    pub iterations: usize,
}

/// Complete simulated acid–base/potentiometric titration curve.
#[derive(Debug, Clone, PartialEq)]
pub struct TitrationCurve {
    /// Solved points in increasing dispensed-volume order.
    pub points: Vec<TitrationPoint>,
    /// Method description.
    pub method: String,
    /// Assumptions recorded for this run.
    pub assumptions: Vec<String>,
    /// Non-fatal warnings (including missing titrant dilution data).
    pub warnings: Vec<String>,
    /// Weakest accuracy label of the curve.
    pub accuracy: AccuracyLabel,
    /// Worst element-balance residual across the curve.
    pub max_element_relative_residual: f64,
    /// Worst absolute charge-balance residual across the curve.
    pub max_charge_balance_mol: f64,
    /// True when every point converged.
    pub all_converged: bool,
}

/// Observed endpoint derived only from the pH curve.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointObservation {
    /// Endpoint titrant volume in millilitres.
    pub endpoint_volume_ml: f64,
    /// Half-interval uncertainty estimate from the finite-difference grid,
    /// when available.
    pub volume_uncertainty_ml: Option<f64>,
    /// Accuracy label inherited from the observations.
    pub accuracy: AccuracyLabel,
    /// Endpoint-analysis method.
    pub method: String,
    /// Warnings about the endpoint analysis.
    pub warnings: Vec<String>,
}

impl TitrationSettings {
    fn validate(&self) -> Result<(), AnalyticalError> {
        if !self.titrant_concentration_mol_per_l.is_finite()
            || self.titrant_concentration_mol_per_l <= 0.0
        {
            return Err(AnalyticalError::InvalidInput(
                "titrant concentration must be finite and positive".to_owned(),
            ));
        }
        if !self.initial_sample_volume_ml.is_finite() || self.initial_sample_volume_ml <= 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "initial sample volume must be finite and positive".to_owned(),
            ));
        }
        if !self.max_volume_ml.is_finite() || self.max_volume_ml < 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "maximum titrant volume must be finite and non-negative".to_owned(),
            ));
        }
        if !self.step_volume_ml.is_finite() || self.step_volume_ml <= 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "titration volume step must be finite and positive".to_owned(),
            ));
        }
        if !self.ph_noise_sigma.is_finite() || self.ph_noise_sigma < 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "pH noise standard deviation must be finite and non-negative".to_owned(),
            ));
        }
        Ok(())
    }
}

fn volume_grid(settings: &TitrationSettings) -> Vec<f64> {
    let mut volumes = Vec::new();
    let mut index = 0_u128;
    loop {
        let volume = index as f64 * settings.step_volume_ml;
        if volume > settings.max_volume_ml + 1.0e-12 {
            break;
        }
        volumes.push(volume.min(settings.max_volume_ml));
        if volume >= settings.max_volume_ml - 1.0e-12 {
            break;
        }
        index += 1;
    }
    if let Some(last) = volumes.last_mut()
        && (settings.max_volume_ml - *last).abs() > 1.0e-9
        && settings.max_volume_ml > 0.0
    {
        volumes.push(settings.max_volume_ml);
    }
    volumes
}

/// Simulate a titration through the existing equilibrium solver.
///
/// `build_input(volume_ml)` must return the complete equilibrium input for
/// the cumulative dispensed titrant volume, including any dilution performed
/// by the caller. The closure is the only place where reagent formulas and
/// data-pack input conversion are needed, so `sim-core` stays free of
/// `sim-data` dependencies.
pub fn simulate_titration<F>(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    settings: &TitrationSettings,
    mut build_input: F,
) -> Result<TitrationCurve, AnalyticalError>
where
    F: FnMut(f64) -> Result<EquilibriumInput, String>,
{
    settings.validate()?;
    let volumes = volume_grid(settings);
    let mut points = Vec::with_capacity(volumes.len());
    let mut warnings = Vec::new();
    let mut accuracy = AccuracyLabel::Calculated;
    let mut max_element_residual = 0.0_f64;
    let mut max_charge_residual = 0.0_f64;
    let mut all_converged = true;
    for (index, volume_ml) in volumes.into_iter().enumerate() {
        let input = build_input(volume_ml).map_err(AnalyticalError::Solver)?;
        let solution = solve_equilibrium(model, activity, &input)
            .map_err(|error| AnalyticalError::Solver(error.to_string()))?;
        let true_ph = solution.ph.ok_or_else(|| {
            AnalyticalError::Solver("equilibrium model has no H+ species/pH".to_owned())
        })?;
        let observed_ph = if settings.ph_noise_sigma > 0.0 {
            let seed = derive_stream_seed(
                settings.noise_seed,
                "titration.ph",
                index as u64,
                0,
                "ph_electrode",
            );
            let mut rng = SeededRng::new(seed);
            rng.normal(true_ph, settings.ph_noise_sigma)
        } else {
            true_ph
        };
        let point_accuracy = if settings.ph_noise_sigma > 0.0 {
            solution.accuracy.weakest(AccuracyLabel::Estimated)
        } else {
            solution.accuracy
        };
        accuracy = accuracy.weakest(point_accuracy);
        all_converged &= solution.residuals.converged;
        max_element_residual =
            max_element_residual.max(solution.residuals.max_element_relative_residual);
        max_charge_residual = max_charge_residual.max(solution.residuals.charge_balance_mol.abs());
        if !solution.residuals.converged {
            warnings.push(format!(
                "equilibrium solve at {volume_ml:.6} mL did not converge"
            ));
        }
        points.push(TitrationPoint {
            volume_ml,
            true_ph,
            observed_ph,
            ph_noise_standard_deviation: settings.ph_noise_sigma,
            accuracy: point_accuracy,
            converged: solution.residuals.converged,
            max_element_relative_residual: solution.residuals.max_element_relative_residual,
            charge_balance_mol: solution.residuals.charge_balance_mol,
            iterations: solution.iterations,
        });
    }
    if settings.ph_noise_sigma > 0.0 {
        warnings.push(
            "pH readings include a seeded Gaussian electrode-noise model; noise parameters are user-defined/estimated."
                .to_owned(),
        );
    }
    Ok(TitrationCurve {
        points,
        method: "Incremental equilibrium titration via existing Gibbs-energy solver; pH = -log10(a_H+); endpoint from observed pH finite difference (potentiometric analysis)".to_owned(),
        assumptions: vec![
            "Equilibrium is reached at every titrant addition; reaction timing is Unknown without sourced kinetics."
                .to_owned(),
            "Titrant volume/concentration and sample volume are supplied by the user/protocol; no glassware tolerance default is assumed."
                .to_owned(),
            "Observed pH is the true activity pH plus the declared seeded pH-electrode noise model."
                .to_owned(),
        ],
        warnings,
        accuracy,
        max_element_relative_residual: max_element_residual,
        max_charge_balance_mol: max_charge_residual,
        all_converged,
    })
}

/// Stoichiometric equivalence volume from analyte amount and titrant.
///
/// `analyte_mol_per_titrant_mol` is the balanced stoichiometric ratio
/// `n(analyte) / n(titrant)` (1 for HCl + NaOH; 0.5 for H2SO4 + 2 NaOH).
pub fn stoichiometric_equivalence_volume(
    analyte_mol: f64,
    titrant_concentration_mol_per_l: f64,
    analyte_mol_per_titrant_mol: f64,
) -> Result<f64, AnalyticalError> {
    if !analyte_mol.is_finite()
        || analyte_mol < 0.0
        || !titrant_concentration_mol_per_l.is_finite()
        || titrant_concentration_mol_per_l <= 0.0
        || !analyte_mol_per_titrant_mol.is_finite()
        || analyte_mol_per_titrant_mol <= 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "equivalence requires finite non-negative analyte, positive titrant concentration and positive stoichiometric ratio"
                .to_owned(),
        ));
    }
    let titrant_mol = analyte_mol / analyte_mol_per_titrant_mol;
    Ok(titrant_mol / titrant_concentration_mol_per_l * 1000.0)
}

/// Estimate a potentiometric endpoint from the largest finite pH slope.
///
/// This is an observation algorithm only: it never reads a hidden true
/// concentration. The returned volume is the midpoint of the steepest
/// interval, with a conservative half-interval uncertainty.
pub fn endpoint_volume_from_ph_curve(
    curve: &TitrationCurve,
) -> Result<EndpointObservation, AnalyticalError> {
    if curve.points.len() < 2 {
        return Err(AnalyticalError::InvalidInput(
            "at least two titration points are required for endpoint analysis".to_owned(),
        ));
    }
    let mut best: Option<(f64, f64, f64)> = None; // (slope, midpoint, half_width)
    for pair in curve.points.windows(2) {
        let [left, right] = pair else {
            continue;
        };
        let delta_v = right.volume_ml - left.volume_ml;
        if delta_v <= 0.0 || !delta_v.is_finite() {
            continue;
        }
        let slope = (right.observed_ph - left.observed_ph).abs() / delta_v;
        if !slope.is_finite() {
            continue;
        }
        if best.is_none_or(|(current, _, _)| slope > current) {
            best = Some((
                slope,
                (left.volume_ml + right.volume_ml) * 0.5,
                delta_v * 0.5,
            ));
        }
    }
    let Some((_, endpoint_volume_ml, half_width)) = best else {
        return Err(AnalyticalError::Solver(
            "unable to determine a finite pH slope".to_owned(),
        ));
    };
    let accuracy = curve
        .points
        .iter()
        .map(|point| point.accuracy)
        .fold(AccuracyLabel::Measured, AccuracyLabel::weakest)
        .weakest(AccuracyLabel::Estimated);
    Ok(EndpointObservation {
        endpoint_volume_ml,
        volume_uncertainty_ml: Some(half_width),
        accuracy,
        method: "Potentiometric endpoint: largest finite |ΔpH/ΔV| interval midpoint; half-interval uncertainty".to_owned(),
        warnings: vec![
            "Endpoint estimate depends on the titration volume step and on the observed pH curve; it is not the stoichiometric equivalence point."
                .to_owned(),
        ],
    })
}

/// Infer unknown analyte concentration from an observed endpoint volume.
///
/// Hidden simulation truth is intentionally absent from this function's
/// inputs. If all uncertainty components are supplied, independent relative
/// uncertainties are combined in quadrature; otherwise uncertainty is left
/// `None` with a warning rather than invented.
#[allow(clippy::too_many_arguments)]
pub fn infer_unknown_concentration(
    endpoint: &EndpointObservation,
    titrant_concentration_mol_per_l: f64,
    sample_volume_ml: f64,
    analyte_mol_per_titrant_mol: f64,
    titrant_concentration_uncertainty_mol_per_l: Option<f64>,
    sample_volume_uncertainty_ml: Option<f64>,
) -> Result<Measurement, AnalyticalError> {
    if !endpoint.endpoint_volume_ml.is_finite() || endpoint.endpoint_volume_ml < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "endpoint volume must be finite and non-negative".to_owned(),
        ));
    }
    if !titrant_concentration_mol_per_l.is_finite()
        || titrant_concentration_mol_per_l <= 0.0
        || !sample_volume_ml.is_finite()
        || sample_volume_ml <= 0.0
        || !analyte_mol_per_titrant_mol.is_finite()
        || analyte_mol_per_titrant_mol <= 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "inference requires positive finite titrant concentration, sample volume and stoichiometric ratio"
                .to_owned(),
        ));
    }
    let titrant_mol = endpoint.endpoint_volume_ml * 1.0e-3 * titrant_concentration_mol_per_l;
    let analyte_mol = titrant_mol * analyte_mol_per_titrant_mol;
    let concentration_mol_per_l = analyte_mol / (sample_volume_ml * 1.0e-3);
    let mut assumptions = vec![
        "Inference uses only the observed endpoint volume, standardized titrant concentration, sample volume and balanced stoichiometric ratio; hidden true concentration is not an input."
            .to_owned(),
        "Stoichiometric ratio must be supplied from a balanced reaction/method; no automatic endpoint-to-equivalence conversion is performed."
            .to_owned(),
    ];
    let mut warnings = endpoint.warnings.clone();
    let uncertainty = if let (Some(vol_u), Some(conc_u), Some(sample_u)) = (
        endpoint.volume_uncertainty_ml,
        titrant_concentration_uncertainty_mol_per_l,
        sample_volume_uncertainty_ml,
    ) {
        if endpoint.endpoint_volume_ml == 0.0 {
            warnings.push(
                "endpoint volume is zero; relative volume uncertainty cannot be evaluated"
                    .to_owned(),
            );
            None
        } else if vol_u < 0.0 || conc_u < 0.0 || sample_u < 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "uncertainty components must be non-negative".to_owned(),
            ));
        } else {
            match combined_relative_uncertainty(&[
                vol_u / endpoint.endpoint_volume_ml,
                conc_u / titrant_concentration_mol_per_l,
                sample_u / sample_volume_ml,
            ]) {
                Ok(relative) => Some(relative * concentration_mol_per_l),
                Err(error) => {
                    warnings.push(format!("uncertainty unavailable: {error}"));
                    None
                }
            }
        }
    } else {
        assumptions.push(
            "Incomplete uncertainty inputs (endpoint, titrant concentration, or sample volume); reported uncertainty is Unknown."
                .to_owned(),
        );
        None
    };
    if matches!(
        endpoint.accuracy,
        AccuracyLabel::Unknown | AccuracyLabel::Scripted
    ) {
        warnings.push("endpoint accuracy is Unknown; inferred result is Unknown".to_owned());
        let mut result = Measurement::unknown(
            "concentration",
            "mol/L",
            endpoint.method.clone(),
            "endpoint observation has Unknown accuracy",
        );
        result.assumptions = assumptions;
        result.warnings.extend(warnings);
        return Ok(result);
    }
    Ok(Measurement::known(
        "concentration",
        concentration_mol_per_l,
        "mol/L",
        uncertainty,
        endpoint.accuracy,
        endpoint.method.clone(),
        assumptions,
        warnings,
        Vec::new(),
        true,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn stoichiometric_equivalence_volume_matches_analytic_formula() {
        let volume = stoichiometric_equivalence_volume(0.001, 0.1, 1.0).unwrap();
        assert!((volume - 10.0).abs() < 1.0e-12);
        let sulfate = stoichiometric_equivalence_volume(0.001, 0.1, 0.5).unwrap();
        assert!((sulfate - 20.0).abs() < 1.0e-12);
        assert!(stoichiometric_equivalence_volume(0.001, 0.0, 1.0).is_err());
    }

    #[test]
    fn inference_uses_observations_not_hidden_truth() {
        let endpoint = EndpointObservation {
            endpoint_volume_ml: 10.0,
            volume_uncertainty_ml: Some(0.05),
            accuracy: AccuracyLabel::Estimated,
            method: "test".to_owned(),
            warnings: Vec::new(),
        };
        let result =
            infer_unknown_concentration(&endpoint, 0.1, 100.0, 1.0, Some(0.0001), Some(0.01))
                .unwrap();
        let value = result.value.unwrap();
        assert!((value - 0.01).abs() < 1.0e-15);
        let expected_u =
            (0.05_f64 / 10.0).powi(2) + (0.0001_f64 / 0.1).powi(2) + (0.01_f64 / 100.0).powi(2);
        let expected_u = expected_u.sqrt() * 0.01;
        assert!((result.uncertainty.unwrap() - expected_u).abs() < 1.0e-15);
        assert_eq!(result.accuracy, AccuracyLabel::Estimated);
    }

    #[test]
    fn incomplete_uncertainty_is_unknown_not_invented() {
        let endpoint = EndpointObservation {
            endpoint_volume_ml: 10.0,
            volume_uncertainty_ml: None,
            accuracy: AccuracyLabel::Calculated,
            method: "test".to_owned(),
            warnings: Vec::new(),
        };
        let result = infer_unknown_concentration(&endpoint, 0.1, 100.0, 1.0, None, None).unwrap();
        assert!(result.uncertainty.is_none());
        assert!(!result.assumptions.is_empty());
    }

    #[test]
    fn endpoint_uses_steepest_observed_interval() {
        let point = |volume_ml: f64, observed_ph: f64| TitrationPoint {
            volume_ml,
            true_ph: observed_ph,
            observed_ph,
            ph_noise_standard_deviation: 0.0,
            accuracy: AccuracyLabel::Calculated,
            converged: true,
            max_element_relative_residual: 0.0,
            charge_balance_mol: 0.0,
            iterations: 1,
        };
        let curve = TitrationCurve {
            points: vec![
                point(0.0, 2.0),
                point(1.0, 3.0),
                point(2.0, 10.0),
                point(3.0, 11.0),
            ],
            method: "test".to_owned(),
            assumptions: Vec::new(),
            warnings: Vec::new(),
            accuracy: AccuracyLabel::Calculated,
            max_element_relative_residual: 0.0,
            max_charge_balance_mol: 0.0,
            all_converged: true,
        };
        let endpoint = endpoint_volume_from_ph_curve(&curve).unwrap();
        assert!((endpoint.endpoint_volume_ml - 1.5).abs() < 1.0e-12);
        assert!((endpoint.volume_uncertainty_ml.unwrap() - 0.5).abs() < 1.0e-12);
    }
}
