//! Column geometry, hold-up time, efficiency and backpressure model.

use crate::analytical::chromatography::{retention_time_s, van_deemter_plate_height_m};

use super::HplcError;

/// Column efficiency specification.
#[derive(Debug, Clone, PartialEq)]
pub enum EfficiencyModel {
    /// Direct declared plate count N.
    PlateCount {
        /// Plate number (dimensionless, >0).
        n: f64,
    },
    /// van Deemter coefficients `H = A + B/u + C*u`.
    VanDeemter {
        /// Eddy-diffusion term in metres.
        a_m: f64,
        /// Longitudinal-diffusion term in m^2/s.
        b_m2_per_s: f64,
        /// Mass-transfer term in seconds.
        c_s: f64,
    },
}

/// HPLC column and operating geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Column identifier.
    pub id: String,
    /// Column length in metres.
    pub length_m: f64,
    /// Internal diameter in metres.
    pub internal_diameter_m: f64,
    /// Particle diameter in metres.
    pub particle_diameter_m: f64,
    /// Total accessible porosity used for hold-up volume.
    pub porosity_total: f64,
    /// External/interparticle porosity used for backpressure.
    pub external_porosity: f64,
    /// Volumetric mobile-phase flow in m^3/s.
    pub flow_m3_per_s: f64,
    /// Column temperature in kelvin.
    pub temperature_k: f64,
    /// Efficiency model.
    pub efficiency: EfficiencyModel,
    /// Optional declared valid temperature range in kelvin.
    pub valid_temperature_range_k: Option<(f64, f64)>,
    /// Optional column pressure limit in pascals.
    pub max_pressure_pa: Option<f64>,
}

impl Column {
    /// Validate geometry, flow, temperature and efficiency parameters.
    pub fn validate(&self) -> Result<(), HplcError> {
        if self.id.trim().is_empty() {
            return Err(HplcError::InvalidInput(
                "column id must not be empty".to_owned(),
            ));
        }
        for (value, label) in [
            (self.length_m, "column.length_m"),
            (self.internal_diameter_m, "column.internal_diameter_m"),
            (self.particle_diameter_m, "column.particle_diameter_m"),
            (self.flow_m3_per_s, "column.flow_m3_per_s"),
            (self.temperature_k, "column.temperature_k"),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(HplcError::InvalidInput(format!(
                    "{label} must be finite and positive"
                )));
            }
        }
        for (value, label) in [
            (self.porosity_total, "column.porosity_total"),
            (self.external_porosity, "column.external_porosity"),
        ] {
            if !value.is_finite() || !(0.0..1.0).contains(&value) {
                return Err(HplcError::InvalidInput(format!(
                    "{label} must be finite and strictly between 0 and 1"
                )));
            }
        }
        if let Some((min_k, max_k)) = self.valid_temperature_range_k {
            if !min_k.is_finite() || !max_k.is_finite() || min_k >= max_k {
                return Err(HplcError::InvalidInput(
                    "column temperature range is invalid".to_owned(),
                ));
            }
            if self.temperature_k < min_k || self.temperature_k > max_k {
                return Err(HplcError::OutOfRange(format!(
                    "column temperature {} K is outside declared range {}..={} K",
                    self.temperature_k, min_k, max_k
                )));
            }
        }
        match &self.efficiency {
            EfficiencyModel::PlateCount { n } => {
                if !n.is_finite() || *n <= 0.0 {
                    return Err(HplcError::InvalidInput(
                        "plate count N must be finite and positive".to_owned(),
                    ));
                }
            }
            EfficiencyModel::VanDeemter {
                a_m,
                b_m2_per_s,
                c_s,
            } => {
                for (value, label) in [
                    (*a_m, "efficiency.a_m"),
                    (*b_m2_per_s, "efficiency.b_m2_per_s"),
                    (*c_s, "efficiency.c_s"),
                ] {
                    if !value.is_finite() || value < 0.0 {
                        return Err(HplcError::InvalidInput(format!(
                            "{label} must be finite and non-negative"
                        )));
                    }
                }
                if *b_m2_per_s == 0.0 && *c_s == 0.0 {
                    return Err(HplcError::InvalidInput(
                        "van Deemter B and C cannot both be zero".to_owned(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Empty-column cross-sectional area in m^2.
    #[must_use]
    pub fn cross_section_m2(&self) -> f64 {
        std::f64::consts::PI * (self.internal_diameter_m * 0.5).powi(2)
    }

    /// Mobile-phase hold-up volume `V0 = A_c L porosity_total` in m^3.
    #[must_use]
    pub fn hold_up_volume_m3(&self) -> f64 {
        self.cross_section_m2() * self.length_m * self.porosity_total
    }

    /// Hold-up time `t0 = V0 / F` in seconds.
    pub fn hold_up_time_s(&self) -> Result<f64, HplcError> {
        self.validate()?;
        retention_time_s(self.hold_up_volume_m3() / self.flow_m3_per_s, 0.0)
            .map_err(HplcError::from)
    }

    /// Superficial velocity `u_s = F / A_c` in m/s.
    #[must_use]
    pub fn superficial_velocity_m_per_s(&self) -> f64 {
        self.flow_m3_per_s / self.cross_section_m2()
    }

    /// Interstitial linear velocity `u = F / (A_c porosity_total)` in m/s.
    #[must_use]
    pub fn interstitial_velocity_m_per_s(&self) -> f64 {
        self.superficial_velocity_m_per_s() / self.porosity_total
    }

    /// Plate number from the declared efficiency model.
    pub fn plate_number(&self) -> Result<f64, HplcError> {
        self.validate()?;
        match &self.efficiency {
            EfficiencyModel::PlateCount { n } => Ok(*n),
            EfficiencyModel::VanDeemter {
                a_m,
                b_m2_per_s,
                c_s,
            } => {
                let u = self.interstitial_velocity_m_per_s();
                let h = van_deemter_plate_height_m(*a_m, *b_m2_per_s, *c_s, u)?;
                if h <= 0.0 || !h.is_finite() {
                    return Err(HplcError::InvalidInput(
                        "van Deemter plate height is not positive/finite".to_owned(),
                    ));
                }
                Ok(self.length_m / h)
            }
        }
    }

    /// Kozeny–Carman/Darcy backpressure in pascals.
    ///
    /// `ΔP = 180 η L (1-ε_e)^2 u_s / (d_p^2 ε_e^3)`.
    pub fn pressure_drop_pa(&self, viscosity_pa_s: f64) -> Result<f64, HplcError> {
        self.validate()?;
        if !viscosity_pa_s.is_finite() || viscosity_pa_s <= 0.0 {
            return Err(HplcError::InvalidInput(
                "viscosity must be finite and positive".to_owned(),
            ));
        }
        let eps = self.external_porosity;
        let u_s = self.superficial_velocity_m_per_s();
        let pressure = 180.0 * viscosity_pa_s * self.length_m * (1.0 - eps).powi(2) * u_s
            / (self.particle_diameter_m.powi(2) * eps.powi(3));
        if !pressure.is_finite() || pressure < 0.0 {
            return Err(HplcError::Solver(
                "backpressure calculation was non-finite".to_owned(),
            ));
        }
        Ok(pressure)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn column() -> Column {
        Column {
            id: "c".to_owned(),
            length_m: 0.1,
            internal_diameter_m: 0.0046,
            particle_diameter_m: 5.0e-6,
            porosity_total: 0.65,
            external_porosity: 0.40,
            flow_m3_per_s: 1.0e-8,
            temperature_k: 298.15,
            efficiency: EfficiencyModel::PlateCount { n: 10_000.0 },
            valid_temperature_range_k: Some((288.15, 308.15)),
            max_pressure_pa: Some(40_000_000.0),
        }
    }

    #[test]
    fn hold_up_and_velocity_follow_geometry() {
        let c = column();
        let area = std::f64::consts::PI * (0.0023_f64).powi(2);
        assert!((c.cross_section_m2() - area).abs() < 1.0e-15);
        let v0 = area * 0.1 * 0.65;
        assert!((c.hold_up_volume_m3() - v0).abs() < 1.0e-15);
        assert!((c.hold_up_time_s().unwrap() - v0 / 1.0e-8).abs() < 1.0e-9);
        assert!((c.superficial_velocity_m_per_s() - 1.0e-8 / area).abs() < 1.0e-12);
    }

    #[test]
    fn van_deemter_and_pressure_smoke() {
        let mut c = column();
        c.efficiency = EfficiencyModel::VanDeemter {
            a_m: 5.0e-6,
            b_m2_per_s: 2.0e-9,
            c_s: 0.001,
        };
        assert!(c.plate_number().unwrap() > 0.0);
        assert!(c.pressure_drop_pa(1.0e-3).unwrap() > 0.0);
        c.temperature_k = 250.0;
        assert!(matches!(c.validate(), Err(HplcError::OutOfRange(_))));
    }
}
