//! Physical fault models for HPLC troubleshooting (Milestone H4).

use crate::analytical::hplc::{Column, EfficiencyModel, HplcError};

/// A partial column/instrument blockage increases flow resistance and thus
/// backpressure by `(1 + blockage_fraction)` at fixed flow.
pub fn pressure_with_blockage(
    baseline_pressure_pa: f64,
    blockage_fraction: f64,
) -> Result<f64, HplcError> {
    if !baseline_pressure_pa.is_finite() || baseline_pressure_pa < 0.0 {
        return Err(HplcError::InvalidInput(
            "baseline pressure must be finite and non-negative".to_owned(),
        ));
    }
    if !blockage_fraction.is_finite() || blockage_fraction < 0.0 {
        return Err(HplcError::InvalidInput(
            "blockage fraction must be finite and non-negative".to_owned(),
        ));
    }
    Ok(baseline_pressure_pa * (1.0 + blockage_fraction))
}

/// An air bubble passing through the flow cell/pump.
#[derive(Debug, Clone, PartialEq)]
pub struct BubbleFault {
    /// Start time in seconds.
    pub start_s: f64,
    /// Duration in seconds.
    pub duration_s: f64,
    /// Pressure amplitude factor at the bubble centre (fraction of baseline).
    pub pressure_amplitude_fraction: f64,
    /// Baseline disturbance amplitude in signal units.
    pub baseline_amplitude: f64,
}

impl BubbleFault {
    fn weight(&self, time_s: f64) -> Result<f64, HplcError> {
        if !self.start_s.is_finite()
            || !self.duration_s.is_finite()
            || self.duration_s <= 0.0
            || !self.pressure_amplitude_fraction.is_finite()
            || !self.baseline_amplitude.is_finite()
        {
            return Err(HplcError::InvalidInput(
                "bubble fault parameters must be finite; duration must be positive".to_owned(),
            ));
        }
        let mid = self.start_s + 0.5 * self.duration_s;
        let sigma = self.duration_s / 6.0;
        Ok((-0.5 * ((time_s - mid) / sigma).powi(2)).exp())
    }

    /// Pressure with a transient bubble disturbance: `P0 * (1 + A*w(t))`.
    pub fn pressure_pa(&self, baseline_pressure_pa: f64, time_s: f64) -> Result<f64, HplcError> {
        if !baseline_pressure_pa.is_finite() || baseline_pressure_pa < 0.0 {
            return Err(HplcError::InvalidInput(
                "baseline pressure must be finite and non-negative".to_owned(),
            ));
        }
        if !time_s.is_finite() {
            return Err(HplcError::InvalidInput("time must be finite".to_owned()));
        }
        let weight = self.weight(time_s)?;
        Ok(baseline_pressure_pa * (1.0 + self.pressure_amplitude_fraction * weight))
    }

    /// Baseline disturbance contribution at time `t` (zero far from bubble).
    pub fn baseline_offset(&self, time_s: f64) -> Result<f64, HplcError> {
        if !time_s.is_finite() {
            return Err(HplcError::InvalidInput("time must be finite".to_owned()));
        }
        Ok(self.baseline_amplitude * self.weight(time_s)?)
    }
}

/// Column ageing as a progressive loss of efficiency: `N_aged = N0 *
/// (1 - ageing_fraction)^2` (a positive fraction lowers N monotonically).
pub fn aged_plate_number(initial_n: f64, ageing_fraction: f64) -> Result<f64, HplcError> {
    if !initial_n.is_finite() || initial_n <= 0.0 {
        return Err(HplcError::InvalidInput(
            "initial plate number must be finite and positive".to_owned(),
        ));
    }
    if !ageing_fraction.is_finite() || !(0.0..1.0).contains(&ageing_fraction) {
        return Err(HplcError::InvalidInput(
            "ageing fraction must be finite and within 0..1".to_owned(),
        ));
    }
    Ok(initial_n * (1.0 - ageing_fraction).powi(2))
}

/// Return a column with its efficiency reduced by column ageing.
pub fn aged_column(column: &Column, ageing_fraction: f64) -> Result<Column, HplcError> {
    column.validate()?;
    let mut aged = column.clone();
    aged.efficiency = match &column.efficiency {
        EfficiencyModel::PlateCount { n } => EfficiencyModel::PlateCount {
            n: aged_plate_number(*n, ageing_fraction)?,
        },
        EfficiencyModel::VanDeemter {
            a_m,
            b_m2_per_s,
            c_s,
        } => {
            // Ageing increases the eddy-diffusion/flow-resistance term; this
            // is a declared empirical aging mechanism, not a new efficiency law.
            let factor = 1.0 / (1.0 - ageing_fraction).powi(2);
            EfficiencyModel::VanDeemter {
                a_m: a_m * factor,
                b_m2_per_s: *b_m2_per_s,
                c_s: *c_s,
            }
        }
    };
    Ok(aged)
}

/// Add a bubble baseline disturbance to a sampled signal in place.
pub fn apply_bubble_baseline(
    time_s: &[f64],
    signal: &mut [f64],
    fault: &BubbleFault,
) -> Result<(), HplcError> {
    if time_s.len() != signal.len() {
        return Err(HplcError::InvalidInput(
            "time and signal arrays must have equal length".to_owned(),
        ));
    }
    for (time, value) in time_s.iter().zip(signal.iter_mut()) {
        *value += fault.baseline_offset(*time)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn bubble() -> BubbleFault {
        BubbleFault {
            start_s: 10.0,
            duration_s: 3.0,
            pressure_amplitude_fraction: 0.2,
            baseline_amplitude: -0.5,
        }
    }

    #[test]
    fn partial_blockage_raises_pressure_proportionally() {
        let base = 10_000_000.0;
        let return_25 = pressure_with_blockage(base, 0.25).unwrap();
        let return_50 = pressure_with_blockage(base, 0.50).unwrap();
        assert!((return_25 - 1.25 * base).abs() < 1.0e-6);
        assert!((return_50 - 1.50 * base).abs() < 1.0e-6);
        assert!((return_50 - base) / (return_25 - base) - 2.0 < 1e-12);
        assert!(pressure_with_blockage(base, -0.1).is_err());
    }

    #[test]
    fn bubble_disturbs_pressure_and_baseline_only_near_event() {
        let fault = bubble();
        let base = 10_000_000.0;
        let centre = fault.start_s + 0.5 * fault.duration_s;
        let pressure_centre = fault.pressure_pa(base, centre).unwrap();
        let pressure_far = fault.pressure_pa(base, 100.0).unwrap();
        assert!(pressure_centre > base);
        assert!((pressure_far - base).abs() < 1.0e-6);
        let baseline_centre = fault.baseline_offset(centre).unwrap();
        let baseline_far = fault.baseline_offset(100.0).unwrap();
        assert!(baseline_centre.abs() > 0.4);
        assert!(baseline_far.abs() < 1.0e-6);
        // The disturbance is physically applied to a signal array.
        let times = [0.0, 9.0, 11.5, 20.0];
        let mut signal = [0.0; 4];
        apply_bubble_baseline(&times, &mut signal, &fault).unwrap();
        assert!(signal[0].abs() < 1.0e-6);
        assert!(signal[2].abs() > signal[1].abs());
    }

    #[test]
    fn column_ageing_lowers_plate_number() {
        let n = 10_000.0;
        let aged = aged_plate_number(n, 0.2).unwrap();
        assert!(aged < n);
        assert!((aged - n * 0.64).abs() < 1.0e-9);
        assert!(aged_plate_number(n, 1.0).is_err());
    }
}
