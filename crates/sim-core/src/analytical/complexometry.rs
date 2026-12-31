//! Complexometric and redox-titration helper calculations.
//!
//! Full equilibria are solved by the existing equilibrium solver; these
//! helpers expose explicit conditional-constant/Nernst formulas for methods
//! whose indicator/kinetic data are still awaiting approval.

use crate::analytical::AnalyticalError;

fn positive(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite and positive"
        )));
    }
    Ok(())
}

/// Conditional formation constant `K' = K_f / (alpha_M * alpha_L)`.
///
/// `alpha_M` and `alpha_L` are the side-reaction coefficients for metal and
/// ligand at the declared pH/medium. They must be supplied from a sourced or
/// user-defined record; no generic constants are bundled.
pub fn conditional_formation_constant(
    formation_constant: f64,
    alpha_metal: f64,
    alpha_ligand: f64,
) -> Result<f64, AnalyticalError> {
    positive(formation_constant, "formation_constant")?;
    positive(alpha_metal, "alpha_metal")?;
    positive(alpha_ligand, "alpha_ligand")?;
    Ok(formation_constant / (alpha_metal * alpha_ligand))
}

/// Log10 of the conditional formation constant.
pub fn log10_conditional_formation_constant(
    log10_formation_constant: f64,
    log10_alpha_metal: f64,
    log10_alpha_ligand: f64,
) -> Result<f64, AnalyticalError> {
    if !log10_formation_constant.is_finite()
        || !log10_alpha_metal.is_finite()
        || !log10_alpha_ligand.is_finite()
    {
        return Err(AnalyticalError::InvalidInput(
            "conditional-constant terms must be finite".to_owned(),
        ));
    }
    Ok(log10_formation_constant - log10_alpha_metal - log10_alpha_ligand)
}

/// Conditional metal–ligand complex fraction for 1:1 complexation from free
/// ligand concentration and conditional constant: `f = K' L / (1 + K' L)`.
pub fn conditional_complex_fraction(
    conditional_constant: f64,
    free_ligand_concentration: f64,
) -> Result<f64, AnalyticalError> {
    positive(conditional_constant, "conditional_constant")?;
    if !free_ligand_concentration.is_finite() || free_ligand_concentration < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "free ligand concentration must be finite and non-negative".to_owned(),
        ));
    }
    let product = conditional_constant * free_ligand_concentration;
    Ok(product / (1.0 + product))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn conditional_constant_and_complex_fraction_are_analytic() {
        let conditional = conditional_formation_constant(1.0e8, 2.0, 5.0).unwrap();
        assert!((conditional - 1.0e7).abs() < 1.0);
        assert!(
            (conditional_complex_fraction(100.0, 1.0).unwrap() - 100.0 / 101.0).abs() < 1.0e-12
        );
        let log_k =
            log10_conditional_formation_constant(8.0, 2.0_f64.log10(), 5.0_f64.log10()).unwrap();
        assert!((log_k - 7.0).abs() < 1.0e-12);
        assert!(conditional_formation_constant(0.0, 1.0, 1.0).is_err());
    }
}
