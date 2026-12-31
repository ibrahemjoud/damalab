//! Optical methods: UV–Vis Beer–Lambert with stray light, atomic absorption/
//! emission calibration, and illustrative flame-emission colours.
//!
//! Molar absorptivities and line data are never bundled here; callers supply
//! sourced/user-defined values per wavelength/line. Missing values are errors
//! or `Unknown`, not defaults.

use crate::accuracy::AccuracyLabel;
use crate::analytical::{AnalyticalError, Measurement};

/// One absorbing species at the measurement wavelength.
#[derive(Debug, Clone, PartialEq)]
pub struct AbsorbingSpecies {
    /// Species concentration in mol/L.
    pub concentration_mol_per_l: f64,
    /// Molar absorptivity in L/(mol*cm) at the measurement wavelength.
    pub molar_absorptivity_l_per_mol_cm: f64,
}

/// UV–Vis measurement model.
#[derive(Debug, Clone, PartialEq)]
pub struct UvVisSettings {
    /// Cuvette path length in centimetres.
    pub path_length_cm: f64,
    /// Optional path-length standard uncertainty in centimetres.
    pub path_length_uncertainty_cm: Option<f64>,
    /// Fraction of incident light reaching the detector as stray light (0..1).
    pub stray_light_fraction: f64,
    /// Optional blank absorbance.
    pub blank_absorbance: f64,
    /// Optional upper detector linear/saturation absorbance.
    pub max_absorbance: Option<f64>,
}

/// Result of a UV–Vis forward calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct UvVisResult {
    /// Ideal Beer–Lambert absorbance including declared blank.
    pub ideal_absorbance: f64,
    /// Absorbance after stray-light mixing and detector limit checks.
    pub observed_absorbance: f64,
    /// Observed transmittance `10^-A`.
    pub transmittance: f64,
    /// True when the observation lies inside declared linear/saturation limits.
    pub valid: bool,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Warnings about limits/approximations.
    pub warnings: Vec<String>,
    /// Method description.
    pub method: String,
}

fn finite(value: f64, label: &str) -> Result<f64, AnalyticalError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite"
        )))
    }
}

/// Compute UV–Vis absorbance and transmittance from explicit species records.
///
/// `A_ideal = blank + l * sum(epsilon_i * c_i)`. Stray light is mixed as a
/// fraction `f` of the incident beam:
/// `T_obs = (1 - f) * 10^-A_ideal + f`, `A_obs = -log10(T_obs)`.
pub fn uv_vis_absorbance(
    species: &[AbsorbingSpecies],
    settings: &UvVisSettings,
) -> Result<UvVisResult, AnalyticalError> {
    finite(settings.path_length_cm, "path_length_cm")?;
    if settings.path_length_cm <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "cuvette path length must be positive".to_owned(),
        ));
    }
    if let Some(u) = settings.path_length_uncertainty_cm {
        finite(u, "path_length_uncertainty_cm")?;
        if u < 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "path-length uncertainty must be non-negative".to_owned(),
            ));
        }
    }
    finite(settings.blank_absorbance, "blank_absorbance")?;
    if !settings.stray_light_fraction.is_finite()
        || !(0.0..1.0).contains(&settings.stray_light_fraction)
    {
        return Err(AnalyticalError::InvalidInput(
            "stray_light_fraction must be finite and in [0, 1)".to_owned(),
        ));
    }
    if let Some(max) = settings.max_absorbance {
        finite(max, "max_absorbance")?;
        if max <= 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "max_absorbance must be positive".to_owned(),
            ));
        }
    }
    if species.is_empty() {
        return Err(AnalyticalError::MissingParameter(
            "uv_vis.absorbing_species".to_owned(),
        ));
    }
    let mut absorbance = settings.blank_absorbance;
    for (index, item) in species.iter().enumerate() {
        finite(
            item.concentration_mol_per_l,
            &format!("species[{index}].concentration_mol_per_l"),
        )?;
        finite(
            item.molar_absorptivity_l_per_mol_cm,
            &format!("species[{index}].molar_absorptivity_l_per_mol_cm"),
        )?;
        if item.concentration_mol_per_l < 0.0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "species[{index}] concentration must be non-negative"
            )));
        }
        absorbance += settings.path_length_cm
            * item.molar_absorptivity_l_per_mol_cm
            * item.concentration_mol_per_l;
    }
    let ideal_absorbance = absorbance;
    let stray = settings.stray_light_fraction;
    let transmitted = 10.0_f64.powf(-ideal_absorbance);
    let observed_transmittance = (1.0 - stray) * transmitted + stray;
    let observed_absorbance = -observed_transmittance.log10();
    let mut warnings = Vec::new();
    if stray > 0.0 {
        warnings.push(
            "stray light included as a wavelength-independent fraction of incident light"
                .to_owned(),
        );
    }
    let mut valid = true;
    if let Some(max) = settings.max_absorbance
        && observed_absorbance > max
    {
        valid = false;
        warnings.push(format!(
            "observed absorbance {observed_absorbance:.4} exceeds declared limit {max:.4}; detector saturation/nonlinearity possible"
        ));
    }
    if ideal_absorbance < 0.0 {
        warnings.push(
            "ideal absorbance is negative (blank or calibration/data inconsistency)".to_owned(),
        );
        valid = false;
    }
    let accuracy = if valid {
        AccuracyLabel::Calculated
    } else {
        AccuracyLabel::Estimated
    };
    Ok(UvVisResult {
        ideal_absorbance,
        observed_absorbance,
        transmittance: observed_transmittance,
        valid,
        accuracy,
        warnings,
        method: "UV-Vis Beer-Lambert: A = blank + l * sum(epsilon*c); stray light T_obs = (1-f)*10^-A + f".to_owned(),
    })
}

/// Calibrated AAS/ICP concentration from a measured response.
#[allow(clippy::too_many_arguments)]
pub fn calibrated_concentration(
    quantity: &str,
    response: f64,
    slope: f64,
    intercept: f64,
    response_uncertainty: Option<f64>,
    slope_uncertainty: Option<f64>,
    dilution_factor: f64,
) -> Result<Measurement, AnalyticalError> {
    finite(response, "response")?;
    finite(slope, "slope")?;
    finite(intercept, "intercept")?;
    finite(dilution_factor, "dilution_factor")?;
    if slope == 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "calibration slope must be non-zero".to_owned(),
        ));
    }
    if dilution_factor <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "dilution factor must be positive".to_owned(),
        ));
    }
    let concentration = ((response - intercept) / slope) * dilution_factor;
    let uncertainty = match (response_uncertainty, slope_uncertainty) {
        (Some(ru), Some(su)) if ru >= 0.0 && su >= 0.0 && slope != 0.0 => {
            let from_response = ru / slope.abs();
            let from_slope = ((response - intercept).abs() * su / (slope * slope)).abs();
            Some((from_response * from_response + from_slope * from_slope).sqrt() * dilution_factor)
        }
        _ => None,
    };
    let mut warnings = Vec::new();
    if uncertainty.is_none() {
        warnings
            .push("uncertainty Unknown: response and slope uncertainties are required".to_owned());
    }
    Ok(Measurement::known(
        quantity,
        concentration,
        "mol/L",
        uncertainty,
        AccuracyLabel::Calculated,
        "Linear calibration inversion: c = (response - intercept)/slope * dilution",
        vec!["Linear calibration and supplied dilution factor are assumed valid.".to_owned()],
        warnings,
        Vec::new(),
        true,
    ))
}

/// One flame/plasma emission line from a sourced/user record.
#[derive(Debug, Clone, PartialEq)]
pub struct EmissionLine {
    /// Wavelength in nanometres.
    pub wavelength_nm: f64,
    /// Relative intensity (arbitrary consistent units).
    pub relative_intensity: f64,
}

/// Illustrative RGB colour for a flame emission spectrum.
///
/// The mapping is a documented presentation approximation (simple visible
/// wavelength-to-RGB approximation), not an identification standard.
#[derive(Debug, Clone, PartialEq)]
pub struct IllustrativeColour {
    /// Red channel 0..255.
    pub red: u8,
    /// Green channel 0..255.
    pub green: u8,
    /// Blue channel 0..255.
    pub blue: u8,
    /// Always true to mark this rendering as illustrative.
    pub illustrative: bool,
    /// Warnings/limits.
    pub warnings: Vec<String>,
}

fn wavelength_rgb(wavelength_nm: f64) -> (f64, f64, f64) {
    // Smooth visible-range approximation used only for presentation.
    let (r, g, b) = if !(380.0..=750.0).contains(&wavelength_nm) {
        (0.0, 0.0, 0.0)
    } else if wavelength_nm < 440.0 {
        (-(wavelength_nm - 440.0) / 60.0, 0.0, 1.0)
    } else if wavelength_nm < 490.0 {
        (0.0, (wavelength_nm - 440.0) / 50.0, 1.0)
    } else if wavelength_nm < 510.0 {
        (0.0, 1.0, -(wavelength_nm - 510.0) / 20.0)
    } else if wavelength_nm < 580.0 {
        ((wavelength_nm - 510.0) / 70.0, 1.0, 0.0)
    } else if wavelength_nm < 645.0 {
        (1.0, -(wavelength_nm - 645.0) / 65.0, 0.0)
    } else {
        (1.0, 0.0, 0.0)
    };
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

/// Render emission lines as an illustrative colour.
pub fn illustrative_flame_colour(
    lines: &[EmissionLine],
) -> Result<IllustrativeColour, AnalyticalError> {
    if lines.is_empty() {
        return Err(AnalyticalError::MissingParameter(
            "flame.emission_lines".to_owned(),
        ));
    }
    let mut rgb = [0.0_f64; 3];
    for (index, line) in lines.iter().enumerate() {
        finite(line.wavelength_nm, &format!("lines[{index}].wavelength_nm"))?;
        finite(
            line.relative_intensity,
            &format!("lines[{index}].relative_intensity"),
        )?;
        if line.relative_intensity < 0.0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "lines[{index}] relative intensity must be non-negative"
            )));
        }
        let (r, g, b) = wavelength_rgb(line.wavelength_nm);
        rgb[0] += r * line.relative_intensity;
        rgb[1] += g * line.relative_intensity;
        rgb[2] += b * line.relative_intensity;
    }
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    if max <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "no positive visible emission intensity".to_owned(),
        ));
    }
    let channel = |value: f64| ((value / max) * 255.0).round().clamp(0.0, 255.0) as u8;
    Ok(IllustrativeColour {
        red: channel(rgb[0]),
        green: channel(rgb[1]),
        blue: channel(rgb[2]),
        illustrative: true,
        warnings: vec![
            "Flame colour is an illustrative wavelength-to-RGB rendering, not an identification standard; matrix effects, line overlap and observer/display differences are not modelled."
                .to_owned(),
        ],
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn beer_lambert_matches_analytic_formula() {
        let species = [AbsorbingSpecies {
            concentration_mol_per_l: 2.0e-5,
            molar_absorptivity_l_per_mol_cm: 1.0e4,
        }];
        let settings = UvVisSettings {
            path_length_cm: 1.0,
            path_length_uncertainty_cm: None,
            stray_light_fraction: 0.0,
            blank_absorbance: 0.0,
            max_absorbance: Some(2.0),
        };
        let result = uv_vis_absorbance(&species, &settings).unwrap();
        assert!((result.ideal_absorbance - 0.2).abs() < 1.0e-12);
        assert!((result.observed_absorbance - 0.2).abs() < 1.0e-12);
        assert!(result.valid);
    }

    #[test]
    fn stray_light_and_saturation_limits_are_explicit() {
        let species = [AbsorbingSpecies {
            concentration_mol_per_l: 0.1,
            molar_absorptivity_l_per_mol_cm: 1.0e4,
        }];
        let settings = UvVisSettings {
            path_length_cm: 1.0,
            path_length_uncertainty_cm: Some(0.01),
            stray_light_fraction: 0.01,
            blank_absorbance: 0.0,
            max_absorbance: Some(1.0),
        };
        let result = uv_vis_absorbance(&species, &settings).unwrap();
        assert!(!result.valid);
        assert!(result.observed_absorbance < result.ideal_absorbance);
        assert!(result.warnings.iter().any(|w| w.contains("exceeds")));
    }

    #[test]
    fn missing_uv_data_is_error_not_default() {
        let settings = UvVisSettings {
            path_length_cm: 1.0,
            path_length_uncertainty_cm: None,
            stray_light_fraction: 0.0,
            blank_absorbance: 0.0,
            max_absorbance: None,
        };
        assert!(uv_vis_absorbance(&[], &settings).is_err());
    }

    #[test]
    fn calibrated_concentration_inverts_linear_response() {
        let result = calibrated_concentration(
            "concentration",
            0.45,
            2.0,
            0.05,
            Some(0.01),
            Some(0.01),
            2.0,
        )
        .unwrap();
        assert!((result.value.unwrap() - 0.4).abs() < 1.0e-12);
        assert!(result.uncertainty.unwrap() > 0.0);
    }

    #[test]
    fn flame_colour_is_marked_illustrative() {
        let lines = [EmissionLine {
            wavelength_nm: 589.0,
            relative_intensity: 1.0,
        }];
        let colour = illustrative_flame_colour(&lines).unwrap();
        assert!(colour.illustrative);
        assert!(!colour.warnings.is_empty());
        assert!(colour.red > 0 || colour.green > 0);
    }
}
