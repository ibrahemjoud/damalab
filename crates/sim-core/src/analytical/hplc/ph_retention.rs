//! pH-dependent retention of ionisable analytes (Milestone H3).
//!
//! `k_obs = f_neutral * k_neutral + f_ion * k_ion`, with ionisation fractions
//! from the acid/base equilibrium relation and activity coefficients from the
//! existing equilibrium solver. The approximation `gamma_neutral = 1` is
//! documented; mixed water-organic pH remains a separate caveat.

use crate::analytical::hplc::HplcError;
use crate::equilibrium::EquilibriumSolution;

/// Whether the neutral/ionic pair is a neutral acid (`HA/A-`) or a neutral
/// base (`B/BH+`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IonisationType {
    /// Neutral acid HA dissociates to ionic A-.
    Acid,
    /// Neutral base B protonates to ionic BH+.
    Base,
}

/// Ionisable-analyte retention record.
#[derive(Debug, Clone, PartialEq)]
pub struct IonisableRetention {
    /// Ionisation type.
    pub ionisation_type: IonisationType,
    /// pKa at the declared mobile-phase conditions (synthetic or cited).
    pub pka: f64,
    /// Retention factor of the neutral form.
    pub k_neutral: f64,
    /// Retention factor of the ionic form.
    pub k_ion: f64,
    /// Activity coefficient of the ionic form at the relevant pH/medium.
    pub gamma_ion: f64,
}

impl IonisableRetention {
    /// Validate finite/non-negative values and positive pKa/gamma.
    pub fn validate(&self) -> Result<(), HplcError> {
        if !self.pka.is_finite() {
            return Err(HplcError::InvalidInput("pKa must be finite".to_owned()));
        }
        if !self.gamma_ion.is_finite() || self.gamma_ion <= 0.0 {
            return Err(HplcError::InvalidInput(
                "gamma_ion must be finite and positive".to_owned(),
            ));
        }
        for (value, label) in [(self.k_neutral, "k_neutral"), (self.k_ion, "k_ion")] {
            if !value.is_finite() || value < 0.0 {
                return Err(HplcError::InvalidInput(format!(
                    "{label} must be finite and non-negative"
                )));
            }
        }
        Ok(())
    }

    /// Ionic fraction at a given activity pH.
    pub fn ionic_fraction(&self, ph: f64) -> Result<f64, HplcError> {
        self.validate()?;
        if !ph.is_finite() {
            return Err(HplcError::InvalidInput("pH must be finite".to_owned()));
        }
        // Use log10 ratio to avoid overflow before the fraction is formed.
        let log_ratio = ph - self.pka;
        match self.ionisation_type {
            IonisationType::Acid => {
                // [A-]/[HA] = 10^(pH-pKa) / gamma_A-
                let ratio = 10.0_f64.powf(log_ratio) / self.gamma_ion;
                Ok(ratio / (1.0 + ratio))
            }
            IonisationType::Base => {
                // [BH+]/[B] = 1 / (10^(pH-pKa) * gamma_BH+)
                let neutral_over_ionic = 10.0_f64.powf(log_ratio) * self.gamma_ion;
                Ok(1.0 / (1.0 + neutral_over_ionic))
            }
        }
    }

    /// Observed retention factor from neutral/ionic fractions.
    pub fn observed_retention(&self, ph: f64) -> Result<f64, HplcError> {
        let f_ion = self.ionic_fraction(ph)?;
        let f_neutral = 1.0 - f_ion;
        Ok(f_neutral * self.k_neutral + f_ion * self.k_ion)
    }
}

/// Compute ionisable retention using the pH and ionic species activity
/// coefficient from an existing equilibrium-solver result.
///
/// `ionic_species_id` must be the ionic form in `solution.species`; its
/// `activity_coefficient` supplies `gamma_ion`. The method returns an error
/// if the solution has no pH or the species is absent, rather than using a
/// guessed activity coefficient.
pub fn observed_retention_from_equilibrium(
    model: &IonisableRetention,
    solution: &EquilibriumSolution,
    ionic_species_id: &str,
) -> Result<f64, HplcError> {
    let ph = solution
        .ph
        .ok_or_else(|| HplcError::MissingParameter("equilibrium solution has no pH".to_owned()))?;
    let species = solution
        .species
        .iter()
        .find(|species| species.id == ionic_species_id)
        .ok_or_else(|| {
            HplcError::MissingParameter(format!(
                "ionic species `{ionic_species_id}` is absent from the equilibrium solution"
            ))
        })?;
    let with_gamma = IonisableRetention {
        gamma_ion: species.activity_coefficient,
        ..model.clone()
    };
    with_gamma.observed_retention(ph)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn acid() -> IonisableRetention {
        IonisableRetention {
            ionisation_type: IonisationType::Acid,
            pka: 4.76,
            k_neutral: 10.0,
            k_ion: 0.5,
            gamma_ion: 1.0,
        }
    }

    fn base() -> IonisableRetention {
        IonisableRetention {
            ionisation_type: IonisationType::Base,
            pka: 9.25,
            k_neutral: 10.0,
            k_ion: 2.0,
            gamma_ion: 1.0,
        }
    }

    #[test]
    fn acid_retention_falls_and_base_retention_rises_with_ph() {
        let acid_low = acid().observed_retention(0.0).unwrap();
        let acid_high = acid().observed_retention(10.0).unwrap();
        assert!(acid_low > acid_high, "acid {acid_low} -> {acid_high}");
        assert!((acid_low - 10.0).abs() < 1.0e-3);
        assert!((acid_high - 0.5).abs() < 1.0e-3);

        let base_low = base().observed_retention(4.0).unwrap();
        let base_high = base().observed_retention(14.0).unwrap();
        assert!(base_high > base_low, "base {base_low} -> {base_high}");
        assert!((base_low - 2.0).abs() < 1.0e-3);
        assert!((base_high - 10.0).abs() < 1.0e-3);
    }

    #[test]
    fn change_is_maximal_near_pka_and_matches_independent_hh() {
        let model = acid();
        let delta = 1.0e-4;
        let slope = |ph: f64| {
            (model.observed_retention(ph + delta).unwrap()
                - model.observed_retention(ph - delta).unwrap())
                / (2.0 * delta)
        };
        let slope_at_pka = slope(model.pka).abs();
        assert!(slope_at_pka > slope(model.pka - 1.0).abs());
        assert!(slope_at_pka > slope(model.pka + 1.0).abs());
        // Independent Henderson-Hasselbalch with gamma=1 at pH=pKa: 50% ion.
        let f_ion = 1.0 / (1.0 + 10.0_f64.powf(model.pka - model.pka));
        let expected = (1.0 - f_ion) * model.k_neutral + f_ion * model.k_ion;
        assert!((model.observed_retention(model.pka).unwrap() - expected).abs() < 1.0e-12);
    }

    #[test]
    fn activity_correction_matches_independent_ratio() {
        let model = IonisableRetention {
            gamma_ion: 0.8,
            ..acid()
        };
        let ph = 5.2;
        let ratio = 10.0_f64.powf(ph - model.pka) / model.gamma_ion;
        let f_ion = ratio / (1.0 + ratio);
        let expected = (1.0 - f_ion) * model.k_neutral + f_ion * model.k_ion;
        assert!((model.observed_retention(ph).unwrap() - expected).abs() < 1.0e-12);
    }

    #[test]
    fn invalid_gamma_and_ph_are_rejected() {
        let mut model = acid();
        assert!(model.observed_retention(f64::NAN).is_err());
        model.gamma_ion = 0.0;
        assert!(model.validate().is_err());
    }
}
