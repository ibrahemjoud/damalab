//! Isocratic LSS retention, selectivity and plate/selectivity resolution.

use super::HplcError;

/// Linear solvent strength records for one analyte/method.
#[derive(Debug, Clone, PartialEq)]
pub struct LssRetention {
    /// Extrapolated `log10 k` at organic fraction phi=0.
    pub log10_kw: f64,
    /// LSS slope `S` in log10 units per unit phi.
    pub s: f64,
    /// Lower declared valid organic fraction.
    pub phi_min: f64,
    /// Upper declared valid organic fraction.
    pub phi_max: f64,
}

impl LssRetention {
    /// Validate LSS values and declared phi range.
    pub fn validate(&self) -> Result<(), HplcError> {
        if !self.log10_kw.is_finite() {
            return Err(HplcError::InvalidInput(
                "log10_kw must be finite".to_owned(),
            ));
        }
        if !self.s.is_finite() || self.s < 0.0 {
            return Err(HplcError::InvalidInput(
                "S must be finite and non-negative".to_owned(),
            ));
        }
        for (value, label) in [(self.phi_min, "phi_min"), (self.phi_max, "phi_max")] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(HplcError::InvalidInput(format!(
                    "{label} must be finite and within 0..=1"
                )));
            }
        }
        if self.phi_min > self.phi_max {
            return Err(HplcError::InvalidInput(
                "phi_min must not exceed phi_max".to_owned(),
            ));
        }
        Ok(())
    }

    /// Compute `k = 10^(log10_kw - S*phi)` inside the declared range.
    pub fn retention_factor(&self, phi: f64) -> Result<f64, HplcError> {
        self.validate()?;
        if !phi.is_finite() {
            return Err(HplcError::InvalidInput(
                "mobile phase organic fraction must be finite".to_owned(),
            ));
        }
        if phi < self.phi_min || phi > self.phi_max {
            return Err(HplcError::OutOfRange(format!(
                "organic fraction {phi} is outside declared validity {}..={}",
                self.phi_min, self.phi_max
            )));
        }
        let exponent = self.log10_kw - self.s * phi;
        let k = 10.0_f64.powf(exponent);
        if !k.is_finite() || k < 0.0 {
            return Err(HplcError::InvalidInput(
                "computed retention factor is not finite/non-negative".to_owned(),
            ));
        }
        Ok(k)
    }
}

/// Selectivity `α = k2 / k1`; requires k1 > 0 and k2 >= k1 for the stated
/// later-eluting peak convention.
pub fn selectivity(k1: f64, k2: f64) -> Result<f64, HplcError> {
    if !k1.is_finite() || !k2.is_finite() || k1 <= 0.0 || k2 <= 0.0 {
        return Err(HplcError::InvalidInput(
            "selectivity requires finite positive retention factors".to_owned(),
        ));
    }
    if k2 < k1 {
        return Err(HplcError::InvalidInput(
            "k2 must be greater than or equal to k1 (later-eluting peak)".to_owned(),
        ));
    }
    Ok(k2 / k1)
}

/// Resolution from plate count, selectivity and second retention factor:
/// `Rs = sqrt(N)/4 * ((α-1)/α) * k2/(1+k2)`.
pub fn plate_selectivity_resolution(n: f64, k1: f64, k2: f64) -> Result<f64, HplcError> {
    if !n.is_finite() || n <= 0.0 {
        return Err(HplcError::InvalidInput(
            "plate count N must be finite and positive".to_owned(),
        ));
    }
    let alpha = selectivity(k1, k2)?;
    if alpha <= 0.0 {
        return Err(HplcError::InvalidInput(
            "selectivity must be positive".to_owned(),
        ));
    }
    Ok(n.sqrt() / 4.0 * ((alpha - 1.0) / alpha) * (k2 / (1.0 + k2)))
}
