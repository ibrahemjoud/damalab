//! UV detector model for HPLC (Milestone H4).
//!
//! Reuses the existing Beer–Lambert/stray-light implementation in
//! `sim_core::analytical::optical` and adds a declared first-order detector
//! time-constant response.

use crate::analytical::hplc::HplcError;
use crate::analytical::optical::{AbsorbingSpecies, UvVisSettings, uv_vis_absorbance};

/// Detector settings beyond the optical cell/settings.
#[derive(Debug, Clone, PartialEq)]
pub struct UvDetectorSettings {
    /// Optical cell path length/blank/stray-light/saturation settings.
    pub optical: UvVisSettings,
    /// First-order detector time constant in seconds (0 = instant).
    pub time_constant_s: f64,
}

/// Compute absorbance/transmittance through the existing optical model.
pub fn detector_absorbance(
    species: &[AbsorbingSpecies],
    settings: &UvDetectorSettings,
) -> Result<f64, HplcError> {
    if !settings.time_constant_s.is_finite() || settings.time_constant_s < 0.0 {
        return Err(HplcError::InvalidInput(
            "detector time constant must be finite and non-negative".to_owned(),
        ));
    }
    let result = uv_vis_absorbance(species, &settings.optical)?;
    Ok(result.observed_absorbance)
}

/// Apply a first-order detector time constant to uniformly sampled signal.
///
/// `y[n] = alpha*x[n] + (1-alpha)*y[n-1]`, `alpha = 1-exp(-dt/tau)`. For
/// `tau=0` the signal is returned unchanged. This is a causal low-pass model
/// that broadens and delays peaks without changing the DC gain.
pub fn apply_detector_time_constant(
    time_s: &[f64],
    signal: &[f64],
    time_constant_s: f64,
) -> Result<Vec<f64>, HplcError> {
    if time_s.len() != signal.len() || time_s.is_empty() {
        return Err(HplcError::InvalidInput(
            "time and signal arrays must be non-empty and equal length".to_owned(),
        ));
    }
    if !time_constant_s.is_finite() || time_constant_s < 0.0 {
        return Err(HplcError::InvalidInput(
            "detector time constant must be finite and non-negative".to_owned(),
        ));
    }
    if time_constant_s == 0.0 {
        return Ok(signal.to_vec());
    }
    let mut output = Vec::with_capacity(signal.len());
    let mut state = signal[0];
    output.push(state);
    for index in 1..signal.len() {
        let dt = time_s[index] - time_s[index - 1];
        if !dt.is_finite() || dt <= 0.0 {
            return Err(HplcError::InvalidInput(
                "time grid must be strictly increasing".to_owned(),
            ));
        }
        let alpha = -(-dt / time_constant_s).exp_m1();
        state += alpha * (signal[index] - state);
        output.push(state);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn detector_time_constant_broadens_peak_without_changing_dc_gain() {
        let times: Vec<f64> = (0..100).map(|index| index as f64 * 0.1).collect();
        let pulse = vec![0.0; 100];
        let mut signal = vec![0.0; 100];
        for value in signal.iter_mut().take(60).skip(40) {
            *value = 1.0;
        }
        let filtered = apply_detector_time_constant(&times, &signal, 0.5).unwrap();
        let tail_sum: f64 = filtered[60..80].iter().sum();
        let original_tail_sum: f64 = pulse[60..80].iter().sum();
        assert!(tail_sum > original_tail_sum + 0.1);
        assert!((filtered.last().unwrap() - 0.0).abs() < 0.05);
        let instant = apply_detector_time_constant(&times, &signal, 0.0).unwrap();
        assert_eq!(instant, signal);
    }

    #[test]
    fn detector_absorbance_uses_beer_lambert() {
        let settings = UvDetectorSettings {
            optical: UvVisSettings {
                path_length_cm: 1.0,
                path_length_uncertainty_cm: None,
                stray_light_fraction: 0.0,
                blank_absorbance: 0.0,
                max_absorbance: Some(2.0),
            },
            time_constant_s: 0.1,
        };
        let absorbance = detector_absorbance(
            &[AbsorbingSpecies {
                concentration_mol_per_l: 1.0e-5,
                molar_absorptivity_l_per_mol_cm: 1.0e4,
            }],
            &settings,
        )
        .unwrap();
        assert!((absorbance - 0.1).abs() < 1.0e-12);
    }
}
