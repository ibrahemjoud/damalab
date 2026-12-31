//! Sample-preparation unit operations with declared recovery.
//!
//! These are mass-balance/recovery models, not predictions of sorbent or
//! digestion chemistry. Recovery parameters are user-defined or sourced
//! records; missing recovery is not replaced by a default.

use crate::accuracy::AccuracyLabel;
use crate::analytical::{AnalyticalError, Measurement};

fn fraction(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite and within 0..=1"
        )));
    }
    Ok(())
}

/// Solid-phase extraction mass-balance inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeInput {
    /// Loaded analyte amount in moles.
    pub load_mol: f64,
    /// Fraction lost to breakthrough during loading (0..=1).
    pub breakthrough_fraction: f64,
    /// Fraction lost during wash (0..=1).
    pub wash_loss_fraction: f64,
    /// Fraction of retained analyte eluted into the collected fraction (0..=1).
    pub elution_recovery_fraction: f64,
}

/// Result of one SPE transfer.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeResult {
    /// Analyte remaining after loading/wash before elution.
    pub retained_mol: f64,
    /// Analyte collected in the eluate.
    pub eluted_mol: f64,
    /// Overall recovery fraction relative to load, when load > 0.
    pub recovery_fraction: Option<f64>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Assumptions and warnings.
    pub assumptions: Vec<String>,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Apply a declared SPE recovery mass balance.
pub fn spe_transfer(input: &SpeInput) -> Result<SpeResult, AnalyticalError> {
    if !input.load_mol.is_finite() || input.load_mol < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "SPE load amount must be finite and non-negative".to_owned(),
        ));
    }
    fraction(input.breakthrough_fraction, "breakthrough_fraction")?;
    fraction(input.wash_loss_fraction, "wash_loss_fraction")?;
    fraction(input.elution_recovery_fraction, "elution_recovery_fraction")?;
    let retained_mol =
        input.load_mol * (1.0 - input.breakthrough_fraction) * (1.0 - input.wash_loss_fraction);
    let eluted_mol = retained_mol * input.elution_recovery_fraction;
    let recovery_fraction = if input.load_mol > 0.0 {
        Some(eluted_mol / input.load_mol)
    } else {
        None
    };
    let mut warnings = Vec::new();
    if input.load_mol == 0.0 {
        warnings.push("zero load: recovery fraction is undefined".to_owned());
    }
    Ok(SpeResult {
        retained_mol,
        eluted_mol,
        recovery_fraction,
        accuracy: AccuracyLabel::Estimated,
        assumptions: vec![
            "SPE recovery is a declared empirical/unit-operation model; sorbent capacity, isotherm and matrix competition are not predicted unless supplied as recovery parameters."
                .to_owned(),
        ],
        warnings,
    })
}

/// Digestion/transfer with a declared recovery fraction.
pub fn digestion_recovered_amount(
    input_mol: f64,
    recovery_fraction: f64,
    recovery_uncertainty_fraction: Option<f64>,
) -> Result<Measurement, AnalyticalError> {
    if !input_mol.is_finite() || input_mol < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "digestion input amount must be finite and non-negative".to_owned(),
        ));
    }
    fraction(recovery_fraction, "recovery_fraction")?;
    if let Some(uncertainty) = recovery_uncertainty_fraction {
        fraction(uncertainty, "recovery_uncertainty_fraction")?;
    }
    let value = input_mol * recovery_fraction;
    let uncertainty = recovery_uncertainty_fraction.map(|u| input_mol * u);
    let mut warnings = Vec::new();
    if recovery_uncertainty_fraction.is_none() {
        warnings
            .push("recovery uncertainty Unknown: no recovery uncertainty was supplied".to_owned());
    }
    Ok(Measurement::known(
        "amount",
        value,
        "mol",
        uncertainty,
        AccuracyLabel::Estimated,
        "Digestion transfer: recovered amount = input amount * declared recovery fraction",
        vec![
            "Declared recovery is an empirical/unit-operation parameter, not a first-principles digestion prediction; incomplete digestion/kinetics are not modelled unless included in the recovery record."
                .to_owned(),
        ],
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
    fn spe_mass_balance_is_exact_for_declared_fractions() {
        let result = spe_transfer(&SpeInput {
            load_mol: 1.0,
            breakthrough_fraction: 0.1,
            wash_loss_fraction: 0.2,
            elution_recovery_fraction: 0.5,
        })
        .unwrap();
        let retained = 0.9 * 0.8;
        assert!((result.retained_mol - retained).abs() < 1.0e-15);
        assert!((result.eluted_mol - retained * 0.5).abs() < 1.0e-15);
        assert!((result.recovery_fraction.unwrap() - 0.36).abs() < 1.0e-15);
        assert_eq!(result.accuracy, AccuracyLabel::Estimated);
    }

    #[test]
    fn digestion_declared_recovery_is_reported_not_predicted() {
        let result = digestion_recovered_amount(0.001, 0.95, Some(0.01)).unwrap();
        assert!((result.value.unwrap() - 0.000_95).abs() < 1.0e-15);
        assert!((result.uncertainty.unwrap() - 0.000_01).abs() < 1.0e-15);
        assert!(
            result
                .assumptions
                .iter()
                .any(|a| a.contains("not a first-principles"))
        );
        let no_u = digestion_recovered_amount(0.001, 0.95, None).unwrap();
        assert!(no_u.uncertainty.is_none());
    }

    #[test]
    fn invalid_fractions_are_rejected() {
        assert!(
            spe_transfer(&SpeInput {
                load_mol: 1.0,
                breakthrough_fraction: 1.1,
                wash_loss_fraction: 0.0,
                elution_recovery_fraction: 1.0,
            })
            .is_err()
        );
        assert!(digestion_recovered_amount(0.001, -0.1, None).is_err());
    }
}
