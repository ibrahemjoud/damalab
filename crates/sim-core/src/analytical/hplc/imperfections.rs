//! Baseline and seeded-noise imperfections for the H1 isocratic model.

use super::HplcError;

/// Baseline offset, linear drift and seeded Gaussian noise.
#[derive(Debug, Clone, PartialEq)]
pub struct BaselineNoise {
    /// Constant additive baseline offset.
    pub baseline_offset: f64,
    /// Linear drift in signal units per second.
    pub drift_per_s: f64,
    /// Gaussian noise standard deviation in signal units.
    pub noise_sigma: f64,
    /// Base seed for deterministic noise streams.
    pub seed: u64,
}

impl BaselineNoise {
    /// Validate baseline/noise values.
    pub fn validate(&self) -> Result<(), HplcError> {
        for (value, label) in [
            (self.baseline_offset, "baseline_offset"),
            (self.drift_per_s, "drift_per_s"),
            (self.noise_sigma, "noise_sigma"),
        ] {
            if !value.is_finite() {
                return Err(HplcError::InvalidInput(format!("{label} must be finite")));
            }
        }
        if self.noise_sigma < 0.0 {
            return Err(HplcError::InvalidInput(
                "noise_sigma must be non-negative".to_owned(),
            ));
        }
        Ok(())
    }
}
