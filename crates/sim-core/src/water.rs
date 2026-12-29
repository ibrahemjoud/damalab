//! IAPWS water-property correlations for temperature-dependent activity
//! parameters.
//!
//! Density of liquid water at 0.1 MPa uses the IAPWS SR6-08(2011) Revised
//! Supplementary Release on Properties of Liquid Water at 0.1 MPa. The static
//! dielectric constant uses the IAPWS R8-97 Release on the Static Dielectric
//! Constant of Ordinary Water Substance (238-873 K, up to 1000 MPa).
//!
//! The Debye-Huckel A parameter is derived from the density and dielectric
//! constant with SI constants; the Pitzer A_phi parameter follows the Pitzer
//! relation `A_phi = A * ln(10) / 3`. No temperature polynomial is fitted or
//! invented here.

use std::fmt;

/// Minimum temperature of the IAPWS SR6-08(2011) liquid-water correlation.
pub const IAPWS_LIQUID_T_MIN_K: f64 = 253.15;
/// Maximum temperature of the IAPWS SR6-08(2011) liquid-water correlation.
pub const IAPWS_LIQUID_T_MAX_K: f64 = 383.15;
/// Minimum temperature of the IAPWS R8-97 static-dielectric correlation.
pub const IAPWS_DIELECTRIC_T_MIN_K: f64 = 238.0;
/// Maximum temperature of the IAPWS R8-97 static-dielectric correlation.
pub const IAPWS_DIELECTRIC_T_MAX_K: f64 = 873.0;

/// Error returned by the IAPWS water-property helpers.
#[derive(Debug, Clone, PartialEq)]
pub enum WaterPropertyError {
    /// Requested temperature lies outside the correlation's range.
    UnsupportedTemperature {
        /// Requested temperature in kelvin.
        temperature_k: f64,
        /// Minimum supported temperature in kelvin.
        min_k: f64,
        /// Maximum supported temperature in kelvin.
        max_k: f64,
    },
    /// Density input is invalid.
    InvalidDensity {
        /// Bad density in kg/m^3.
        density_kg_per_m3: f64,
    },
    /// Correlation produced a non-finite or non-positive result.
    Numerical(String),
}

impl fmt::Display for WaterPropertyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            } => write!(
                f,
                "temperature {temperature_k} K is outside the IAPWS range [{min_k}, {max_k}] K"
            ),
            Self::InvalidDensity { density_kg_per_m3 } => {
                write!(f, "invalid water density {density_kg_per_m3} kg/m^3")
            }
            Self::Numerical(message) => write!(f, "water-property numerical error: {message}"),
        }
    }
}

impl std::error::Error for WaterPropertyError {}

/// Water density at 0.1 MPa from IAPWS SR6-08(2011), in kg/m^3.
///
/// Valid over 253.15-383.15 K (the SR6-08 range, including metastable liquid
/// above the normal boiling point).
pub fn liquid_water_density_0_1mpa(temperature_k: f64) -> Result<f64, WaterPropertyError> {
    if !temperature_k.is_finite()
        || temperature_k < IAPWS_LIQUID_T_MIN_K - 1.0e-9
        || temperature_k > IAPWS_LIQUID_T_MAX_K + 1.0e-9
    {
        return Err(WaterPropertyError::UnsupportedTemperature {
            temperature_k,
            min_k: IAPWS_LIQUID_T_MIN_K,
            max_k: IAPWS_LIQUID_T_MAX_K,
        });
    }
    // SR6-08(2011) coefficients for the specific volume at P = 0.1 MPa.
    const A: [f64; 16] = [
        0.0,
        -1.661_470_539e5,
        2.708_781_640e6,
        -1.557_191_544e8,
        0.0,
        1.937_631_57e-2,
        6.744_584_46e3,
        -2.225_216_04e5,
        1.002_312_47e8,
        -1.635_521_18e9,
        8.322_996_58e9,
        -7.524_587_8e-6,
        -1.376_741_8e-2,
        1.062_729_3e1,
        -2.045_779_5e2,
        1.203_741_4e3,
    ];
    const B: [f64; 18] = [
        0.0,
        -8.237_426_256e-1,
        1.908_956_353,
        -2.017_597_384,
        8.546_361_348e-1,
        5.785_452_92e-3,
        -1.531_956_65e-2,
        3.113_378_59e-2,
        -4.235_462_41e-2,
        3.387_135_07e-2,
        -1.199_467_61e-2,
        -3.109_147_0e-6,
        2.896_491_9e-5,
        -1.311_276_3e-4,
        3.041_045_3e-4,
        -3.903_459_4e-4,
        2.340_311_7e-4,
        -4.851_010_1e-5,
    ];
    const N: [u32; 16] = [0, 4, 5, 7, 0, 0, 4, 5, 7, 8, 9, 1, 3, 5, 6, 7];
    const M: [u32; 18] = [0, 2, 3, 4, 5, 1, 2, 3, 4, 5, 6, 1, 3, 4, 5, 6, 7, 9];
    const R_GAS_KJ_PER_KG_K: f64 = 0.461_518_05;
    const T_REFERENCE_K: f64 = 10.0;
    const PRESSURE_MPA: f64 = 0.1;

    let alpha = T_REFERENCE_K / (593.0 - temperature_k);
    let beta = T_REFERENCE_K / (temperature_k - 232.0);
    if !alpha.is_finite() || !beta.is_finite() {
        return Err(WaterPropertyError::Numerical(
            "SR6-08 alpha/beta singularity".to_owned(),
        ));
    }
    let mut sum_a = 0.0_f64;
    for index in 6..=10 {
        sum_a += A[index] * alpha.powi(i32::try_from(N[index]).unwrap_or(0));
    }
    let mut sum_b = 0.0_f64;
    for index in 5..=10 {
        sum_b += B[index] * beta.powi(i32::try_from(M[index]).unwrap_or(0));
    }
    let specific_volume =
        R_GAS_KJ_PER_KG_K * T_REFERENCE_K / PRESSURE_MPA / 1000.0 * (A[5] + sum_a + sum_b);
    if !specific_volume.is_finite() || specific_volume <= 0.0 {
        return Err(WaterPropertyError::Numerical(
            "SR6-08 specific volume is not finite and positive".to_owned(),
        ));
    }
    Ok(1.0 / specific_volume)
}

/// Static dielectric constant of ordinary water from IAPWS R8-97.
///
/// Valid for 238-873 K within the IAPWS R8-97 pressure range; this helper
/// checks the temperature range and requires a finite positive density.
pub fn static_dielectric_constant(
    temperature_k: f64,
    density_kg_per_m3: f64,
) -> Result<f64, WaterPropertyError> {
    if !temperature_k.is_finite()
        || temperature_k < IAPWS_DIELECTRIC_T_MIN_K - 1.0e-9
        || temperature_k > IAPWS_DIELECTRIC_T_MAX_K + 1.0e-9
    {
        return Err(WaterPropertyError::UnsupportedTemperature {
            temperature_k,
            min_k: IAPWS_DIELECTRIC_T_MIN_K,
            max_k: IAPWS_DIELECTRIC_T_MAX_K,
        });
    }
    if !density_kg_per_m3.is_finite() || density_kg_per_m3 <= 0.0 {
        return Err(WaterPropertyError::InvalidDensity { density_kg_per_m3 });
    }
    // IAPWS R8-97 constants and interaction parameters.
    const T_CRITICAL_K: f64 = 647.096;
    const RHO_CRITICAL_KG_PER_M3: f64 = 322.0;
    const MOLAR_MASS_G_PER_MOL: f64 = 18.015_268;
    const BOLTZMANN_J_PER_K: f64 = 1.380_658e-23;
    const AVOGADRO_PER_MOL: f64 = 6.022_136_7e23;
    const POLARIZABILITY: f64 = 1.636e-40;
    const VACUUM_PERMITTIVITY: f64 = 8.854_187_817e-12;
    const DIPOLE_MOMENT: f64 = 6.138e-30;
    const I_EXPONENTS: [i32; 11] = [1, 1, 1, 2, 3, 3, 4, 5, 6, 7, 10];
    const J_EXPONENTS: [f64; 11] = [0.25, 1.0, 2.5, 1.5, 1.5, 2.5, 2.0, 2.0, 5.0, 0.5, 10.0];
    const N_COEFFICIENTS: [f64; 11] = [
        0.978_224_486_826,
        -0.957_771_379_375,
        0.237_511_794_148,
        0.714_692_244_396,
        -0.298_217_036_956,
        -0.108_863_472_196,
        0.094_932_748_826_4,
        -0.009_804_698_165_09,
        0.000_016_516_763_497_0,
        0.000_093_735_979_577_2,
        -0.123_179_218_72e-9,
    ];

    let delta = density_kg_per_m3 / RHO_CRITICAL_KG_PER_M3;
    let tau = T_CRITICAL_K / temperature_k;
    let mut g = 1.0 + 0.196_096_504_426e-2 * delta / (temperature_k / 228.0 - 1.0).powf(1.2);
    for index in 0..I_EXPONENTS.len() {
        g += N_COEFFICIENTS[index] * delta.powi(I_EXPONENTS[index]) * tau.powf(J_EXPONENTS[index]);
    }
    let molecule_factor = 1000.0 / MOLAR_MASS_G_PER_MOL;
    let a_term =
        AVOGADRO_PER_MOL * DIPOLE_MOMENT * DIPOLE_MOMENT * density_kg_per_m3 * g * molecule_factor
            / (VACUUM_PERMITTIVITY * BOLTZMANN_J_PER_K * temperature_k);
    let b_term = AVOGADRO_PER_MOL * POLARIZABILITY * density_kg_per_m3 * 1000.0
        / (3.0 * MOLAR_MASS_G_PER_MOL * VACUUM_PERMITTIVITY);
    let discriminant = 9.0
        + 2.0 * a_term
        + 18.0 * b_term
        + a_term * a_term
        + 10.0 * a_term * b_term
        + 9.0 * b_term * b_term;
    if !a_term.is_finite() || !b_term.is_finite() || discriminant < 0.0 {
        return Err(WaterPropertyError::Numerical(
            "IAPWS R8-97 dielectric expression produced invalid terms".to_owned(),
        ));
    }
    let epsilon = (1.0 + a_term + 5.0 * b_term + discriminant.sqrt()) / (4.0 * (1.0 - b_term));
    if !epsilon.is_finite() || epsilon <= 0.0 {
        return Err(WaterPropertyError::Numerical(
            "IAPWS R8-97 dielectric constant is not finite and positive".to_owned(),
        ));
    }
    Ok(epsilon)
}

/// Debye-Huckel `A` parameter (log10, molality scale) in
/// `(mol/kg)^(-1/2)` derived from IAPWS water density and dielectric constant.
pub fn debye_huckel_a(temperature_k: f64) -> Result<f64, WaterPropertyError> {
    let density = liquid_water_density_0_1mpa(temperature_k)?;
    let epsilon = static_dielectric_constant(temperature_k, density)?;
    // SI defining constants (2019): e, k_B, N_A; vacuum permittivity CODATA.
    const ELEMENTARY_CHARGE_C: f64 = 1.602_176_634e-19;
    const BOLTZMANN_J_PER_K: f64 = 1.380_649e-23;
    const AVOGADRO_PER_MOL: f64 = 6.022_140_76e23;
    const VACUUM_PERMITTIVITY_F_PER_M: f64 = 8.854_187_812_8e-12;

    let length_m = ELEMENTARY_CHARGE_C * ELEMENTARY_CHARGE_C
        / (4.0
            * std::f64::consts::PI
            * VACUUM_PERMITTIVITY_F_PER_M
            * epsilon
            * BOLTZMANN_J_PER_K
            * temperature_k);
    let a = length_m.powf(1.5) * (2.0 * std::f64::consts::PI * AVOGADRO_PER_MOL * density).sqrt()
        / std::f64::consts::LN_10;
    if !a.is_finite() || a <= 0.0 {
        return Err(WaterPropertyError::Numerical(
            "Debye-Huckel A is not finite and positive".to_owned(),
        ));
    }
    Ok(a)
}

/// Pitzer `A_phi` parameter derived from the IAPWS-based Debye-Huckel `A`
/// using the Pitzer relation `A_phi = A * ln(10) / 3`.
pub fn pitzer_a_phi(temperature_k: f64) -> Result<f64, WaterPropertyError> {
    Ok(debye_huckel_a(temperature_k)? * std::f64::consts::LN_10 / 3.0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn iapws_water_properties_match_reference_values() {
        let density_0 = liquid_water_density_0_1mpa(273.15).unwrap();
        let density_25 = liquid_water_density_0_1mpa(298.15).unwrap();
        let density_100 = liquid_water_density_0_1mpa(373.15).unwrap();
        assert!((density_0 - 999.8424).abs() < 0.01, "{density_0}");
        assert!((density_25 - 997.0470).abs() < 0.01, "{density_25}");
        assert!((density_100 - 958.3484).abs() < 0.02, "{density_100}");

        let eps_25 = static_dielectric_constant(298.15, density_25).unwrap();
        assert!((eps_25 - 78.4084).abs() < 0.02, "{eps_25}");
        let eps_0 = static_dielectric_constant(273.15, density_0).unwrap();
        assert!((eps_0 - 87.9034).abs() < 0.05, "{eps_0}");
        let eps_100 = static_dielectric_constant(373.15, density_100).unwrap();
        assert!((eps_100 - 55.5266).abs() < 0.05, "{eps_100}");

        let a_25 = debye_huckel_a(298.15).unwrap();
        assert!((a_25 - 0.509776).abs() < 1.0e-4, "{a_25}");
        let a_phi_25 = pitzer_a_phi(298.15).unwrap();
        assert!((a_phi_25 - a_25 * std::f64::consts::LN_10 / 3.0).abs() < 1.0e-12);
        let a_0 = debye_huckel_a(273.15).unwrap();
        let a_100 = debye_huckel_a(373.15).unwrap();
        assert!(a_0 < a_25 && a_25 < a_100, "{a_0} {a_25} {a_100}");
        assert!(liquid_water_density_0_1mpa(200.0).is_err());
        assert!(static_dielectric_constant(298.15, 0.0).is_err());
    }
}
