//! Gravimetric analysis calculations.
//!
//! The equilibrium solver supplies the precipitated phase amount. This module
//! converts that amount to a dry weighed mass while exposing every recovery,
//! solubility-loss, co-precipitation, moisture and balance-resolution term as
//! an explicit input. Missing optional effects are not assumed away silently.

use crate::accuracy::AccuracyLabel;
use crate::analytical::AnalyticalError;

/// Explicit inputs for one gravimetric mass calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct GravimetricInput {
    /// Weighed solid phase identifier.
    pub phase_id: String,
    /// Equilibrium amount of the target solid phase in moles.
    pub precipitate_mol: f64,
    /// Molar mass of the weighed phase in kg/mol (sourced/user-defined).
    pub molar_mass_kg_per_mol: f64,
    /// Optional standard uncertainty of the molar mass in kg/mol.
    pub molar_mass_uncertainty_kg_per_mol: Option<f64>,
    /// Solid lost by dissolution in filtrate/wash, in moles.
    pub soluble_loss_mol: f64,
    /// Fraction of remaining solid transferred to the weighing vessel (0..=1).
    pub transfer_recovery_fraction: f64,
    /// Co-precipitated/occluded impurity mass in kilograms.
    pub coprecipitated_mass_kg: f64,
    /// Residual moisture/volatile mass after the declared drying step, kg.
    pub residual_moisture_mass_kg: f64,
    /// Fraction of target solid decomposed/lost during drying (0..=1).
    pub drying_decomposition_fraction: f64,
    /// Balance resolution in kilograms, when supplied.
    pub balance_resolution_kg: Option<f64>,
    /// Balance standard uncertainty in kilograms, when supplied.
    pub balance_uncertainty_kg: Option<f64>,
}

/// Result of a gravimetric calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct GravimetricResult {
    /// Phase identifier.
    pub phase_id: String,
    /// Ideal mass `precipitate_mol * molar_mass`.
    pub ideal_mass_kg: f64,
    /// Mass after soluble loss and transfer recovery, before drying/impurities.
    pub collected_pure_mass_kg: f64,
    /// Final reported dry weighed mass including declared impurities/moisture.
    pub final_mass_kg: f64,
    /// Standard uncertainty when all uncertainty components are available.
    pub uncertainty_kg: Option<f64>,
    /// Balance resolution reported separately from uncertainty.
    pub balance_resolution_kg: Option<f64>,
    /// Accuracy label for the calculated mass.
    pub accuracy: AccuracyLabel,
    /// Method description.
    pub method: String,
    /// Assumptions recorded for the result.
    pub assumptions: Vec<String>,
    /// Warnings about idealizations and resolution.
    pub warnings: Vec<String>,
    /// True when inputs passed validation.
    pub valid: bool,
}

fn finite_non_negative(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if !value.is_finite() || value < 0.0 {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite and non-negative"
        )));
    }
    Ok(())
}

fn fraction(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite and within 0..=1"
        )));
    }
    Ok(())
}

/// Compute gravimetric dry mass with explicit loss/impurity terms.
#[allow(clippy::too_many_lines)]
pub fn calculate_gravimetric_mass(
    input: &GravimetricInput,
) -> Result<GravimetricResult, AnalyticalError> {
    if input.phase_id.trim().is_empty() {
        return Err(AnalyticalError::InvalidInput(
            "gravimetric phase id must not be empty".to_owned(),
        ));
    }
    finite_non_negative(input.precipitate_mol, "precipitate_mol")?;
    if !input.molar_mass_kg_per_mol.is_finite() || input.molar_mass_kg_per_mol <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "molar mass must be finite and positive".to_owned(),
        ));
    }
    if let Some(uncertainty) = input.molar_mass_uncertainty_kg_per_mol {
        finite_non_negative(uncertainty, "molar_mass_uncertainty_kg_per_mol")?;
    }
    finite_non_negative(input.soluble_loss_mol, "soluble_loss_mol")?;
    fraction(
        input.transfer_recovery_fraction,
        "transfer_recovery_fraction",
    )?;
    finite_non_negative(input.coprecipitated_mass_kg, "coprecipitated_mass_kg")?;
    finite_non_negative(input.residual_moisture_mass_kg, "residual_moisture_mass_kg")?;
    fraction(
        input.drying_decomposition_fraction,
        "drying_decomposition_fraction",
    )?;
    if let Some(resolution) = input.balance_resolution_kg {
        finite_non_negative(resolution, "balance_resolution_kg")?;
    }
    if let Some(uncertainty) = input.balance_uncertainty_kg {
        finite_non_negative(uncertainty, "balance_uncertainty_kg")?;
    }
    if input.soluble_loss_mol > input.precipitate_mol {
        return Err(AnalyticalError::InvalidInput(
            "soluble loss cannot exceed the equilibrium precipitate amount".to_owned(),
        ));
    }

    let ideal_mass_kg = input.precipitate_mol * input.molar_mass_kg_per_mol;
    let remaining_mol = input.precipitate_mol - input.soluble_loss_mol;
    let collected_pure_mass_kg =
        remaining_mol * input.transfer_recovery_fraction * input.molar_mass_kg_per_mol;
    let final_mass_kg = collected_pure_mass_kg * (1.0 - input.drying_decomposition_fraction)
        + input.coprecipitated_mass_kg
        + input.residual_moisture_mass_kg;

    let mut assumptions = vec![
        "Target phase amount comes from the equilibrium solver; the solid is treated as the declared pure phase unless impurity terms are supplied."
            .to_owned(),
        "Soluble loss, transfer recovery, drying decomposition, co-precipitation and residual moisture are explicit user/protocol inputs; missing physical data were not guessed."
            .to_owned(),
    ];
    let mut warnings = Vec::new();
    if input.balance_resolution_kg.is_none() {
        warnings.push(
            "balance resolution not supplied; reported mass is a calculated ideal value and may exceed meaningful balance precision."
                .to_owned(),
        );
    } else if let Some(resolution) = input.balance_resolution_kg
        && resolution > 0.0
        && final_mass_kg > 0.0
    {
        let meaningful = (final_mass_kg / resolution).max(1.0);
        if meaningful < 1000.0 {
            warnings.push(format!(
                "balance resolution {resolution:.3e} kg is coarse relative to mass {final_mass_kg:.3e} kg; display should not imply more precision than the balance supports"
            ));
        }
    }
    if input.coprecipitated_mass_kg == 0.0 && input.residual_moisture_mass_kg == 0.0 {
        assumptions.push(
            "No co-precipitated impurity or residual moisture was supplied; the ideal dry mass is reported as an estimate."
                .to_owned(),
        );
    }

    let uncertainty_kg = if let (Some(molar_u), Some(balance_u)) = (
        input.molar_mass_uncertainty_kg_per_mol,
        input.balance_uncertainty_kg,
    ) {
        let molar_component = if input.molar_mass_kg_per_mol > 0.0 {
            collected_pure_mass_kg * (molar_u / input.molar_mass_kg_per_mol)
        } else {
            0.0
        };
        Some((molar_component * molar_component + balance_u * balance_u).sqrt())
    } else {
        warnings.push(
            "uncertainty unavailable: molar-mass and balance standard uncertainties are both required."
                .to_owned(),
        );
        None
    };
    // Even with supplied uncertainties, the absent co-precipitation/drying
    // data mean the gravimetric result is an estimate rather than a fully
    // sourced prediction.
    let accuracy = AccuracyLabel::Estimated;
    Ok(GravimetricResult {
        phase_id: input.phase_id.clone(),
        ideal_mass_kg,
        collected_pure_mass_kg,
        final_mass_kg,
        uncertainty_kg,
        balance_resolution_kg: input.balance_resolution_kg,
        accuracy,
        method: "Gravimetric mass: equilibrium phase amount * molar mass * recovery after explicit soluble-loss/transfer/drying/impurity terms".to_owned(),
        assumptions,
        warnings,
        valid: true,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn synthetic_input() -> GravimetricInput {
        GravimetricInput {
            phase_id: "synthetic_solid".to_owned(),
            precipitate_mol: 0.001,
            molar_mass_kg_per_mol: 100.0,
            molar_mass_uncertainty_kg_per_mol: Some(0.01),
            soluble_loss_mol: 0.0001,
            transfer_recovery_fraction: 0.98,
            coprecipitated_mass_kg: 0.000001,
            residual_moisture_mass_kg: 0.000002,
            drying_decomposition_fraction: 0.01,
            balance_resolution_kg: Some(1.0e-7),
            balance_uncertainty_kg: Some(5.0e-8),
        }
    }

    #[test]
    fn gravimetric_mass_is_analytic_from_explicit_terms() {
        let input = synthetic_input();
        let result = calculate_gravimetric_mass(&input).unwrap();
        let ideal = 0.001 * 100.0;
        assert!((result.ideal_mass_kg - ideal).abs() < 1.0e-15);
        let pure = (0.001 - 0.0001) * 0.98 * 100.0;
        assert!((result.collected_pure_mass_kg - pure).abs() < 1.0e-15);
        let expected = pure * 0.99 + 0.000001 + 0.000002;
        assert!((result.final_mass_kg - expected).abs() < 1.0e-15);
        assert!(result.uncertainty_kg.is_some());
        assert!(result.assumptions.iter().any(|a| a.contains("explicit")));
        assert_eq!(result.accuracy, AccuracyLabel::Estimated);
    }

    #[test]
    fn missing_balance_data_is_reported_not_invented() {
        let mut input = synthetic_input();
        input.balance_resolution_kg = None;
        input.balance_uncertainty_kg = None;
        let result = calculate_gravimetric_mass(&input).unwrap();
        assert!(result.uncertainty_kg.is_none());
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("uncertainty unavailable"))
        );
    }

    #[test]
    fn invalid_loss_or_fraction_is_rejected() {
        let mut input = synthetic_input();
        input.soluble_loss_mol = 0.002;
        assert!(calculate_gravimetric_mass(&input).is_err());
        let mut input = synthetic_input();
        input.transfer_recovery_fraction = 1.1;
        assert!(calculate_gravimetric_mass(&input).is_err());
    }
}
