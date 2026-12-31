//! Thermal-analysis forward helpers: TGA mass steps and DSC heat flow.

use crate::analytical::AnalyticalError;
use crate::equilibrium::GAS_CONSTANT_J_PER_MOL_K;

fn finite(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite"
        )))
    }
}

fn fraction(value: f64, label: &str) -> Result<(), AnalyticalError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite and within 0..=1"
        )));
    }
    Ok(())
}

/// One TGA mass-loss step.
#[derive(Debug, Clone, PartialEq)]
pub struct TgaStep {
    /// Mass loss fraction of the initial sample mass when fully converted.
    pub mass_loss_fraction: f64,
    /// Reaction conversion (0..=1).
    pub conversion: f64,
}

/// Remaining TGA sample mass after declared steps:
/// `m = m0 * (1 - sum(mass_loss_fraction_j * conversion_j))`.
pub fn tga_remaining_mass_kg(
    initial_mass_kg: f64,
    steps: &[TgaStep],
) -> Result<f64, AnalyticalError> {
    if !initial_mass_kg.is_finite() || initial_mass_kg < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "initial mass must be finite and non-negative".to_owned(),
        ));
    }
    let mut remaining_fraction = 1.0;
    for (index, step) in steps.iter().enumerate() {
        fraction(
            step.mass_loss_fraction,
            &format!("steps[{index}].mass_loss_fraction"),
        )?;
        fraction(step.conversion, &format!("steps[{index}].conversion"))?;
        remaining_fraction -= step.mass_loss_fraction * step.conversion;
    }
    if remaining_fraction < -1.0e-12 {
        return Err(AnalyticalError::InvalidInput(
            "TGA mass-loss steps exceed initial mass".to_owned(),
        ));
    }
    Ok(initial_mass_kg * remaining_fraction.max(0.0))
}

/// Stoichiometric solid mass-loss fraction from reactant and residual-solid
/// molar masses, when the gas/volatile products are represented.
pub fn stoichiometric_mass_loss_fraction(
    reactant_molar_mass_kg_per_mol: f64,
    residual_solid_molar_mass_kg_per_mol: f64,
) -> Result<f64, AnalyticalError> {
    if !reactant_molar_mass_kg_per_mol.is_finite() || reactant_molar_mass_kg_per_mol <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "reactant molar mass must be finite and positive".to_owned(),
        ));
    }
    if !residual_solid_molar_mass_kg_per_mol.is_finite()
        || residual_solid_molar_mass_kg_per_mol < 0.0
        || residual_solid_molar_mass_kg_per_mol > reactant_molar_mass_kg_per_mol + 1.0e-12
    {
        return Err(AnalyticalError::InvalidInput(
            "residual solid molar mass must be between zero and reactant molar mass".to_owned(),
        ));
    }
    Ok(1.0 - residual_solid_molar_mass_kg_per_mol / reactant_molar_mass_kg_per_mol)
}

/// Arrhenius rate constant `k = A exp(-Ea/(R T))`.
pub fn arrhenius_rate_constant(
    pre_exponential_per_s: f64,
    activation_energy_j_per_mol: f64,
    temperature_k: f64,
) -> Result<f64, AnalyticalError> {
    if !pre_exponential_per_s.is_finite() || pre_exponential_per_s <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "pre-exponential factor must be finite and positive".to_owned(),
        ));
    }
    finite(activation_energy_j_per_mol, "activation_energy_j_per_mol")?;
    finite(temperature_k, "temperature_k")?;
    if temperature_k <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "temperature must be positive".to_owned(),
        ));
    }
    Ok(pre_exponential_per_s
        * (-activation_energy_j_per_mol / (GAS_CONSTANT_J_PER_MOL_K * temperature_k)).exp())
}

/// Isothermal first-order conversion `alpha = 1 - exp(-k t)`.
pub fn first_order_conversion(
    rate_constant_per_s: f64,
    time_s: f64,
) -> Result<f64, AnalyticalError> {
    if !rate_constant_per_s.is_finite()
        || rate_constant_per_s < 0.0
        || !time_s.is_finite()
        || time_s < 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "rate constant and time must be finite and non-negative".to_owned(),
        ));
    }
    Ok(-(-rate_constant_per_s * time_s).exp_m1())
}

/// Sensible DSC heat flow `m * Cp * beta` in watts for a constant heating rate.
pub fn dsc_sensible_heat_flow_w(
    sample_mass_kg: f64,
    heat_capacity_j_per_kg_k: f64,
    heating_rate_k_per_s: f64,
) -> Result<f64, AnalyticalError> {
    for (value, label) in [
        (sample_mass_kg, "sample_mass_kg"),
        (heat_capacity_j_per_kg_k, "heat_capacity_j_per_kg_k"),
        (heating_rate_k_per_s, "heating_rate_k_per_s"),
    ] {
        if !value.is_finite() || value < 0.0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "{label} must be finite and non-negative"
            )));
        }
    }
    Ok(sample_mass_kg * heat_capacity_j_per_kg_k * heating_rate_k_per_s)
}

/// Integrated enthalpy from constant heat flow over a duration.
pub fn enthalpy_from_constant_heat_flow_j(
    heat_flow_w: f64,
    duration_s: f64,
) -> Result<f64, AnalyticalError> {
    if !heat_flow_w.is_finite() || !duration_s.is_finite() || duration_s < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "heat flow must be finite and duration finite/non-negative".to_owned(),
        ));
    }
    Ok(heat_flow_w * duration_s)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn tga_steps_follow_explicit_mass_balance() {
        let initial = 1.0;
        let steps = [
            TgaStep {
                mass_loss_fraction: 0.2,
                conversion: 1.0,
            },
            TgaStep {
                mass_loss_fraction: 0.1,
                conversion: 0.5,
            },
        ];
        let mass = tga_remaining_mass_kg(initial, &steps).unwrap();
        assert!((mass - 0.75).abs() < 1.0e-12);
        let loss = stoichiometric_mass_loss_fraction(100.0, 44.0).unwrap();
        assert!((loss - 0.56).abs() < 1.0e-12);
        assert!(stoichiometric_mass_loss_fraction(100.0, 120.0).is_err());
    }

    #[test]
    fn kinetics_and_dsc_formulas_are_analytic() {
        let k = arrhenius_rate_constant(1.0e3, 0.0, 300.0).unwrap();
        assert!((k - 1.0e3).abs() < 1.0e-9);
        let alpha = first_order_conversion(1.0, 1.0).unwrap();
        assert!((alpha - (1.0 - (-1.0_f64).exp())).abs() < 1.0e-12);
        let heat = dsc_sensible_heat_flow_w(0.01, 1000.0, 0.1).unwrap();
        assert!((heat - 1.0).abs() < 1.0e-12);
        let enthalpy = enthalpy_from_constant_heat_flow_j(2.0, 5.0).unwrap();
        assert!((enthalpy - 10.0).abs() < 1.0e-12);
    }

    #[test]
    fn invalid_tga_overloss_is_rejected() {
        let steps = [TgaStep {
            mass_loss_fraction: 1.2,
            conversion: 1.0,
        }];
        assert!(tga_remaining_mass_kg(1.0, &steps).is_err());
        let steps = [TgaStep {
            mass_loss_fraction: 0.8,
            conversion: 1.0,
        }];
        assert!(tga_remaining_mass_kg(1.0, &steps).is_ok());
        let steps = [
            TgaStep {
                mass_loss_fraction: 0.8,
                conversion: 1.0,
            },
            TgaStep {
                mass_loss_fraction: 0.8,
                conversion: 1.0,
            },
        ];
        assert!(tga_remaining_mass_kg(1.0, &steps).is_err());
    }
}
