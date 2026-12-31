//! Gaussian and exponentially modified Gaussian (EMG) peak profiles.

use super::HplcError;

/// Peak shape model.
#[derive(Debug, Clone, PartialEq)]
pub enum PeakShape {
    /// Symmetric Gaussian peak.
    Gaussian,
    /// Gaussian convolved with an exponential tail; `tau_s` is the decay.
    Emg {
        /// Exponential decay time constant in seconds (>0).
        tau_s: f64,
    },
}

/// Gaussian peak signal with the given area.
#[must_use]
pub fn gaussian_signal(t: f64, area: f64, center: f64, sigma: f64) -> f64 {
    if sigma <= 0.0
        || !area.is_finite()
        || !center.is_finite()
        || !sigma.is_finite()
        || !t.is_finite()
    {
        return 0.0;
    }
    area / (sigma * (2.0 * std::f64::consts::PI).sqrt())
        * (-0.5 * ((t - center) / sigma).powi(2)).exp()
}

/// Complementary error function approximation.
///
/// Uses the Abramowitz & Stegun 7.1.26 rational approximation (maximum
/// absolute error about 1.5e-7), sufficient for a documented chromatographic
/// peak model but not claimed to be exact special-function evaluation.
#[must_use]
pub fn erfc_approx(x: f64) -> f64 {
    if !x.is_finite() {
        return if x.is_sign_negative() { 2.0 } else { 0.0 };
    }
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let tau = t
        * (-z * z - 1.265_512_23
            + t * (1.000_023_68
                + t * (0.374_091_96
                    + t * (0.096_784_18
                        + t * (-0.186_288_06
                            + t * (0.278_868_07
                                + t * (-1.135_203_98
                                    + t * (1.488_515_87
                                        + t * (-0.822_152_23 + t * 0.170_872_77)))))))))
            .exp();
    if x >= 0.0 { tau } else { 2.0 - tau }
}

/// EMG peak profile with Gaussian component `sigma` and exponential tail
/// `tau`; `center` is the Gaussian component centroid. The area is preserved.
pub fn emg_signal(t: f64, area: f64, center: f64, sigma: f64, tau: f64) -> Result<f64, HplcError> {
    if !area.is_finite()
        || area < 0.0
        || !t.is_finite()
        || !center.is_finite()
        || !sigma.is_finite()
        || sigma <= 0.0
        || !tau.is_finite()
        || tau <= 0.0
    {
        return Err(HplcError::InvalidInput(
            "EMG requires finite non-negative area, finite center, sigma>0 and tau>0".to_owned(),
        ));
    }
    let exponent = sigma * sigma / (2.0 * tau * tau) - (t - center) / tau;
    if exponent > 700.0 {
        // The product with erfc(negative large) can still be finite, but the
        // direct expression overflows; return an explicit error rather than
        // silently producing an invalid value.
        return Err(HplcError::Solver(
            "EMG exponent overflowed for the requested parameters".to_owned(),
        ));
    }
    let arg = (sigma / tau - (t - center) / sigma) / std::f64::consts::SQRT_2;
    let value = area / (2.0 * tau) * exponent.exp() * erfc_approx(arg);
    if !value.is_finite() || value < 0.0 {
        return Err(HplcError::Solver(
            "EMG evaluation produced a non-finite/negative value".to_owned(),
        ));
    }
    Ok(value)
}

/// Effective Gaussian sigma from plate count and extra-column variance.
pub fn peak_sigma_s(
    retention_time_s: f64,
    plate_number: f64,
    extra_column_variance_s2: f64,
) -> Result<f64, HplcError> {
    if !retention_time_s.is_finite()
        || retention_time_s <= 0.0
        || !plate_number.is_finite()
        || plate_number <= 0.0
        || !extra_column_variance_s2.is_finite()
        || extra_column_variance_s2 < 0.0
    {
        return Err(HplcError::InvalidInput(
            "sigma requires positive tR/N and non-negative extra-column variance".to_owned(),
        ));
    }
    let variance = retention_time_s * retention_time_s / plate_number + extra_column_variance_s2;
    Ok(variance.sqrt())
}
