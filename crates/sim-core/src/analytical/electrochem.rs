//! Electrochemical models: Nernst/ion-selective electrodes and reversible
//! cyclic-voltammetry diagnostics.
//!
//! These are explicit forward models using supplied electrode, selectivity,
//! diffusion and kinetic parameters. They do not identify a reaction
//! mechanism or invent missing electrode data.

use crate::accuracy::AccuracyLabel;
use crate::analytical::{AnalyticalError, Measurement};
use crate::equilibrium::GAS_CONSTANT_J_PER_MOL_K;

/// Faraday constant in C/mol (SI exact conversion constant).
pub const FARADAY_C_PER_MOL: f64 = 96_485.332_123_310;
/// Natural-log-to-base-10 factor.
const LN_10: f64 = std::f64::consts::LN_10;

fn finite(value: f64, label: &str) -> Result<f64, AnalyticalError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(AnalyticalError::InvalidInput(format!(
            "{label} must be finite"
        )))
    }
}

/// Nernst slope in volts per decade for charge `z` at temperature `t`.
pub fn nernst_slope_v_per_decade(z: i32, temperature_k: f64) -> Result<f64, AnalyticalError> {
    if z == 0 {
        return Err(AnalyticalError::InvalidInput(
            "Nernst slope requires a non-zero ion charge".to_owned(),
        ));
    }
    finite(temperature_k, "temperature_k")?;
    if temperature_k <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "temperature must be positive".to_owned(),
        ));
    }
    Ok(LN_10 * GAS_CONSTANT_J_PER_MOL_K * temperature_k
        / (z.unsigned_abs() as f64 * FARADAY_C_PER_MOL))
}

/// Nernst redox potential `E = E0 + (RT/(nF)) ln(Q)` in volts.
pub fn nernst_potential(
    standard_potential_v: f64,
    electron_count: u32,
    reaction_quotient: f64,
    temperature_k: f64,
) -> Result<f64, AnalyticalError> {
    finite(standard_potential_v, "standard_potential_v")?;
    finite(reaction_quotient, "reaction_quotient")?;
    finite(temperature_k, "temperature_k")?;
    if electron_count == 0 || temperature_k <= 0.0 || reaction_quotient <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "Nernst potential requires n > 0, T > 0 and Q > 0".to_owned(),
        ));
    }
    Ok(standard_potential_v
        + GAS_CONSTANT_J_PER_MOL_K * temperature_k
            / (f64::from(electron_count) * FARADAY_C_PER_MOL)
            * reaction_quotient.ln())
}

/// One interfering ion for Nikolsky–Eisenman selectivity.
#[derive(Debug, Clone, PartialEq)]
pub struct IseInterferent {
    /// Interferent charge.
    pub charge: i32,
    /// Interferent activity in mol/L (activity-based model).
    pub activity_mol_per_l: f64,
    /// Selectivity coefficient `K_ij` for interferent `j` relative to primary.
    pub selectivity_coefficient: f64,
}

/// Ion-selective electrode model settings.
#[derive(Debug, Clone, PartialEq)]
pub struct IseSettings {
    /// Standard/calibration potential in volts.
    pub standard_potential_v: f64,
    /// Primary ion charge.
    pub primary_charge: i32,
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Optional drift rate in volts per second.
    pub drift_v_per_s: Option<f64>,
    /// Elapsed time for drift in seconds.
    pub time_s: Option<f64>,
}

/// Evaluate an ion-selective electrode potential using the
/// Nikolsky–Eisenman extension of the Nernst equation.
pub fn ise_potential(
    settings: &IseSettings,
    primary_activity_mol_per_l: f64,
    interferents: &[IseInterferent],
) -> Result<Measurement, AnalyticalError> {
    if settings.primary_charge == 0 {
        return Err(AnalyticalError::InvalidInput(
            "ISE primary ion charge must be non-zero".to_owned(),
        ));
    }
    finite(primary_activity_mol_per_l, "primary_activity_mol_per_l")?;
    if primary_activity_mol_per_l < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "primary activity must be non-negative".to_owned(),
        ));
    }
    let mut effective_activity = primary_activity_mol_per_l;
    for (index, item) in interferents.iter().enumerate() {
        finite(
            item.activity_mol_per_l,
            &format!("interferents[{index}].activity_mol_per_l"),
        )?;
        finite(
            item.selectivity_coefficient,
            &format!("interferents[{index}].selectivity_coefficient"),
        )?;
        if item.activity_mol_per_l < 0.0 || item.selectivity_coefficient < 0.0 || item.charge == 0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "interferent {index} requires non-negative activity/selectivity and non-zero charge"
            )));
        }
        let exponent = settings.primary_charge as f64 / item.charge as f64;
        effective_activity += item.selectivity_coefficient * item.activity_mol_per_l.powf(exponent);
    }
    if effective_activity <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "effective ISE activity must be positive; zero primary activity gives an undefined log"
                .to_owned(),
        ));
    }
    let drift = match (settings.drift_v_per_s, settings.time_s) {
        (Some(rate), Some(time)) => {
            finite(rate, "drift_v_per_s")?;
            finite(time, "time_s")?;
            if time < 0.0 {
                return Err(AnalyticalError::InvalidInput(
                    "time_s must be non-negative".to_owned(),
                ));
            }
            rate * time
        }
        _ => 0.0,
    };
    let slope = nernst_slope_v_per_decade(settings.primary_charge, settings.temperature_k)?;
    let potential_v = settings.standard_potential_v + slope * effective_activity.log10() + drift;
    let mut warnings = Vec::new();
    if settings.drift_v_per_s.is_some() || settings.time_s.is_some() {
        if settings.drift_v_per_s.is_none() || settings.time_s.is_none() {
            warnings.push(
                "ISE drift requires both drift_v_per_s and time_s; drift was not applied"
                    .to_owned(),
            );
        } else {
            warnings.push(
                "ISE drift applied as a linear time-dependent voltage offset; hysteresis/response time not modelled"
                    .to_owned(),
            );
        }
    }
    Ok(Measurement::known(
        "potential",
        potential_v,
        "V",
        None,
        AccuracyLabel::Calculated,
        "Ion-selective electrode: Nikolsky-Eisenman extension of Nernst equation with declared linear drift",
        vec![
            "Activities must be supplied/calculated on the declared activity scale; junction potentials and response lag are not modelled."
                .to_owned(),
        ],
        warnings,
        Vec::new(),
        true,
    ))
}

/// Randles–Sevcik reversible peak current in amperes.
///
/// `i_p = 0.4463 * n * F * A * C * sqrt(n F v D / (R T))` with SI units:
/// A in m^2, C in mol/m^3, D in m^2/s, v in V/s.
pub fn randles_sevcik_peak_current(
    electron_count: u32,
    electrode_area_m2: f64,
    concentration_mol_per_m3: f64,
    diffusion_m2_per_s: f64,
    scan_rate_v_per_s: f64,
    temperature_k: f64,
) -> Result<f64, AnalyticalError> {
    if electron_count == 0 {
        return Err(AnalyticalError::InvalidInput(
            "electron count must be positive".to_owned(),
        ));
    }
    finite(electrode_area_m2, "electrode_area_m2")?;
    finite(concentration_mol_per_m3, "concentration_mol_per_m3")?;
    finite(diffusion_m2_per_s, "diffusion_m2_per_s")?;
    finite(scan_rate_v_per_s, "scan_rate_v_per_s")?;
    finite(temperature_k, "temperature_k")?;
    if electrode_area_m2 <= 0.0
        || concentration_mol_per_m3 < 0.0
        || diffusion_m2_per_s <= 0.0
        || scan_rate_v_per_s <= 0.0
        || temperature_k <= 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "CV parameters require positive area/diffusion/scan rate/temperature and non-negative concentration"
                .to_owned(),
        ));
    }
    let n = f64::from(electron_count);
    let inside = n * FARADAY_C_PER_MOL * scan_rate_v_per_s * diffusion_m2_per_s
        / (GAS_CONSTANT_J_PER_MOL_K * temperature_k);
    Ok(0.4463
        * n
        * FARADAY_C_PER_MOL
        * electrode_area_m2
        * concentration_mol_per_m3
        * inside.sqrt())
}

/// Reversible cyclic-voltammetry peak separation in volts.
pub fn reversible_peak_separation_v(
    electron_count: u32,
    temperature_k: f64,
) -> Result<f64, AnalyticalError> {
    if electron_count == 0 {
        return Err(AnalyticalError::InvalidInput(
            "electron count must be positive".to_owned(),
        ));
    }
    finite(temperature_k, "temperature_k")?;
    if temperature_k <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "temperature must be positive".to_owned(),
        ));
    }
    Ok(LN_10 * GAS_CONSTANT_J_PER_MOL_K * temperature_k
        / (f64::from(electron_count) * FARADAY_C_PER_MOL))
}

/// Inputs for a reversible planar-diffusion cyclic voltammogram.
#[derive(Debug, Clone, PartialEq)]
pub struct CvSettings {
    /// Starting potential in volts.
    pub start_potential_v: f64,
    /// Switching (vertex) potential in volts.
    pub vertex_potential_v: f64,
    /// Scan rate in volts per second (positive magnitude).
    pub scan_rate_v_per_s: f64,
    /// Formal potential in volts.
    pub formal_potential_v: f64,
    /// Electron count.
    pub electron_count: u32,
    /// Diffusion coefficient in m^2/s (equal for oxidised/reduced forms).
    pub diffusion_m2_per_s: f64,
    /// Bulk oxidised concentration in mol/m^3.
    pub concentration_mol_per_m3: f64,
    /// Electrode area in m^2.
    pub electrode_area_m2: f64,
    /// Temperature in kelvin.
    pub temperature_k: f64,
}

/// One point of a simulated cyclic voltammogram.
#[derive(Debug, Clone, PartialEq)]
pub struct CvPoint {
    /// Time in seconds.
    pub time_s: f64,
    /// Applied potential in volts.
    pub potential_v: f64,
    /// Current in amperes (positive = reduction current by convention).
    pub current_a: f64,
}

/// Simulated reversible cyclic voltammogram and peak diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct CyclicVoltammogram {
    /// Simulated current-potential points.
    pub points: Vec<CvPoint>,
    /// Forward-sweep peak current in amperes (maximum reduction current).
    pub forward_peak_current_a: f64,
    /// Reverse-sweep peak current magnitude in amperes.
    pub reverse_peak_current_a: f64,
    /// Forward peak potential in volts.
    pub forward_peak_potential_v: f64,
    /// Reverse peak potential in volts.
    pub reverse_peak_potential_v: f64,
    /// Observed peak separation in volts.
    pub peak_separation_v: f64,
    /// Analytic Randles–Sevcik peak current for comparison.
    pub randles_sevcik_current_a: f64,
    /// Method/assumption description.
    pub method: String,
    /// Assumptions.
    pub assumptions: Vec<String>,
    /// Warnings/validity limits.
    pub warnings: Vec<String>,
}

/// Simulate a reversible planar semi-infinite-diffusion cyclic voltammogram.
///
/// A one-dimensional explicit finite-difference diffusion grid is stepped
/// while the surface oxidised concentration follows the Nernst boundary
/// condition `C_O(0) = C* / (1 + exp(-nF(E-E0)/(RT)))` and the reduced form
/// has equal diffusion coefficient. The flux at the electrode gives current.
/// Equal diffusion coefficients, planar geometry, no adsorption, no coupled
/// chemistry, no uncompensated resistance and no double-layer current are
/// explicit assumptions.
pub fn simulate_cyclic_voltammogram(
    settings: &CvSettings,
) -> Result<CyclicVoltammogram, AnalyticalError> {
    if settings.electron_count == 0 {
        return Err(AnalyticalError::InvalidInput(
            "electron count must be positive".to_owned(),
        ));
    }
    for (value, label) in [
        (settings.start_potential_v, "start_potential_v"),
        (settings.vertex_potential_v, "vertex_potential_v"),
        (settings.scan_rate_v_per_s, "scan_rate_v_per_s"),
        (settings.formal_potential_v, "formal_potential_v"),
        (settings.diffusion_m2_per_s, "diffusion_m2_per_s"),
        (
            settings.concentration_mol_per_m3,
            "concentration_mol_per_m3",
        ),
        (settings.electrode_area_m2, "electrode_area_m2"),
        (settings.temperature_k, "temperature_k"),
    ] {
        finite(value, label)?;
    }
    if settings.scan_rate_v_per_s <= 0.0
        || settings.diffusion_m2_per_s <= 0.0
        || settings.concentration_mol_per_m3 < 0.0
        || settings.electrode_area_m2 <= 0.0
        || settings.temperature_k <= 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "CV simulation requires positive scan rate/D/area/T and non-negative concentration"
                .to_owned(),
        ));
    }
    let span = (settings.vertex_potential_v - settings.start_potential_v).abs();
    if span <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "start and vertex potentials must differ".to_owned(),
        ));
    }
    let total_time_s = 2.0 * span / settings.scan_rate_v_per_s;
    let diffusion_length = (settings.diffusion_m2_per_s * total_time_s).sqrt();
    let x_max = 6.0 * diffusion_length;
    let grid_points = 350_usize;
    let dx = x_max / grid_points as f64;
    let stable_dt = 0.4 * dx * dx / settings.diffusion_m2_per_s;
    let steps = ((total_time_s / stable_dt).ceil() as usize).clamp(200, 40_000);
    let dt = total_time_s / steps as f64;
    let r = settings.diffusion_m2_per_s * dt / (dx * dx);
    let n = f64::from(settings.electron_count);
    let nf_over_rt = n * FARADAY_C_PER_MOL / (GAS_CONSTANT_J_PER_MOL_K * settings.temperature_k);
    let bulk = settings.concentration_mol_per_m3;
    let mut concentration = vec![bulk; grid_points + 1];
    let mut next = concentration.clone();
    let mut points = Vec::with_capacity(steps + 1);
    points.push(CvPoint {
        time_s: 0.0,
        potential_v: settings.start_potential_v,
        current_a: 0.0,
    });
    let mut forward_peak = (0.0_f64, 0.0_f64);
    let mut reverse_peak = (0.0_f64, 0.0_f64);
    for step in 1..=steps {
        let time_s = step as f64 * dt;
        let half = total_time_s * 0.5;
        let potential_v = if time_s <= half {
            settings.start_potential_v
                + (settings.vertex_potential_v - settings.start_potential_v) * (time_s / half)
        } else {
            settings.vertex_potential_v
                + (settings.start_potential_v - settings.vertex_potential_v)
                    * ((time_s - half) / half)
        };
        let theta = (nf_over_rt * (potential_v - settings.formal_potential_v)).exp();
        let surface = bulk * theta / (1.0 + theta);
        next[0] = surface;
        for i in 1..grid_points {
            next[i] = concentration[i]
                + r * (concentration[i + 1] - 2.0 * concentration[i] + concentration[i - 1]);
        }
        next[grid_points] = bulk;
        let gradient = (-3.0 * next[0] + 4.0 * next[1] - next[2]) / (2.0 * dx);
        let current_a = n
            * FARADAY_C_PER_MOL
            * settings.electrode_area_m2
            * settings.diffusion_m2_per_s
            * gradient;
        std::mem::swap(&mut concentration, &mut next);
        points.push(CvPoint {
            time_s,
            potential_v,
            current_a,
        });
        if time_s <= half {
            if current_a > forward_peak.0 {
                forward_peak = (current_a, potential_v);
            }
        } else if current_a < reverse_peak.0 {
            reverse_peak = (current_a, potential_v);
        }
    }
    let analytic = randles_sevcik_peak_current(
        settings.electron_count,
        settings.electrode_area_m2,
        settings.concentration_mol_per_m3,
        settings.diffusion_m2_per_s,
        settings.scan_rate_v_per_s,
        settings.temperature_k,
    )?;
    let mut warnings = vec![
        "Planar semi-infinite diffusion with equal oxidised/reduced diffusion coefficients; no double-layer current, uncompensated resistance, adsorption, coupled chemistry or migration."
            .to_owned(),
    ];
    if settings.concentration_mol_per_m3 == 0.0 {
        warnings.push("zero bulk concentration gives zero current".to_owned());
    }
    Ok(CyclicVoltammogram {
        points,
        forward_peak_current_a: forward_peak.0,
        reverse_peak_current_a: reverse_peak.0.abs(),
        forward_peak_potential_v: forward_peak.1,
        reverse_peak_potential_v: reverse_peak.1,
        peak_separation_v: (reverse_peak.1 - forward_peak.1).abs(),
        randles_sevcik_current_a: analytic,
        method: "Reversible planar-diffusion cyclic voltammetry: 1D explicit finite-difference diffusion + Nernst surface boundary; second-order surface flux".to_owned(),
        assumptions: vec![
            "O + ne- <-> R is reversible and both forms have the same supplied diffusion coefficient."
                .to_owned(),
            "Semi-infinite planar electrode; uniform initial oxidised concentration and zero initial reduced concentration."
                .to_owned(),
            "The Randles-Sevcik current is reported as an analytic diagnostic, not fitted to the simulated curve."
                .to_owned(),
        ],
        warnings,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn nernst_slope_matches_expected_room_temperature_value() {
        let slope = nernst_slope_v_per_decade(1, 298.15).unwrap();
        assert!((slope - 0.059_159).abs() < 1.0e-5, "slope={slope}");
        let separation = reversible_peak_separation_v(1, 298.15).unwrap();
        assert!((separation - 0.059_159).abs() < 1.0e-5);
    }

    #[test]
    fn redox_nernst_potential_follows_formula() {
        let e = nernst_potential(0.5, 1, 10.0, 298.15).unwrap();
        let expected = 0.5 + nernst_slope_v_per_decade(1, 298.15).unwrap();
        assert!((e - expected).abs() < 1.0e-9);
    }

    #[test]
    fn ise_nernst_and_selectivity_are_computed() {
        let settings = IseSettings {
            standard_potential_v: 0.1,
            primary_charge: 1,
            temperature_k: 298.15,
            drift_v_per_s: None,
            time_s: None,
        };
        let primary = ise_potential(&settings, 1.0e-3, &[]).unwrap();
        let slope = nernst_slope_v_per_decade(1, 298.15).unwrap();
        assert!((primary.value.unwrap() - (0.1 + slope * -3.0)).abs() < 1.0e-9);
        let interfered = ise_potential(
            &settings,
            1.0e-3,
            &[IseInterferent {
                charge: 1,
                activity_mol_per_l: 1.0e-3,
                selectivity_coefficient: 0.1,
            }],
        )
        .unwrap();
        let expected = 0.1 + slope * (1.1e-3_f64).log10();
        assert!((interfered.value.unwrap() - expected).abs() < 1.0e-9);
    }

    #[test]
    fn ise_drift_requires_both_rate_and_time() {
        let mut settings = IseSettings {
            standard_potential_v: 0.1,
            primary_charge: 1,
            temperature_k: 298.15,
            drift_v_per_s: None,
            time_s: Some(10.0),
        };
        let no_drift = ise_potential(&settings, 1.0e-3, &[]).unwrap();
        assert!(no_drift.warnings.iter().any(|w| w.contains("not applied")));
        settings.drift_v_per_s = Some(1.0e-4);
        let drifted = ise_potential(&settings, 1.0e-3, &[]).unwrap();
        assert!((drifted.value.unwrap() - no_drift.value.unwrap() - 1.0e-3).abs() < 1.0e-12);
    }

    #[test]
    fn reversible_cv_simulation_matches_randles_sevcik_and_peak_separation() {
        let settings = CvSettings {
            start_potential_v: 0.4,
            vertex_potential_v: -0.2,
            scan_rate_v_per_s: 0.05,
            formal_potential_v: 0.0,
            electron_count: 1,
            diffusion_m2_per_s: 1.0e-9,
            concentration_mol_per_m3: 1.0,
            electrode_area_m2: 1.0e-4,
            temperature_k: 298.15,
        };
        let cv = simulate_cyclic_voltammogram(&settings).unwrap();
        assert!(cv.points.len() > 200);
        let ratio = cv.forward_peak_current_a / cv.randles_sevcik_current_a;
        assert!(
            (0.85..=1.15).contains(&ratio),
            "CV peak {:.6e} vs Randles-Sevcik {:.6e} (ratio {ratio:.4})",
            cv.forward_peak_current_a,
            cv.randles_sevcik_current_a
        );
        assert!(cv.reverse_peak_current_a > 0.0);
        let theoretical_sep = reversible_peak_separation_v(1, 298.15).unwrap();
        assert!(
            (cv.peak_separation_v - theoretical_sep).abs() < 0.03,
            "peak separation {:.4} vs theoretical {theoretical_sep:.4}",
            cv.peak_separation_v
        );
    }

    #[test]
    fn randles_sevcik_scales_with_sqrt_scan_rate() {
        let base = randles_sevcik_peak_current(1, 1.0e-4, 1.0, 1.0e-9, 0.01, 298.15).unwrap();
        let four = randles_sevcik_peak_current(1, 1.0e-4, 1.0, 1.0e-9, 0.04, 298.15).unwrap();
        assert!((four / base - 2.0).abs() < 1.0e-12);
        assert!(base > 0.0);
        assert!(randles_sevcik_peak_current(0, 1.0, 1.0, 1.0, 1.0, 298.15).is_err());
    }
}
