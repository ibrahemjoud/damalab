//! Mass-spectrometry forward helpers: exact mass, isotope patterns and
//! instrument-resolution overlap.
//!
//! Nuclide masses/abundances are supplied by the caller from approved or
//! user-defined records. No isotope table is hardcoded in this module.

use std::collections::BTreeMap;

use crate::accuracy::AccuracyLabel;
use crate::analytical::{AnalyticalError, Measurement};

/// One isotope record for an element.
#[derive(Debug, Clone, PartialEq)]
pub struct Isotope {
    /// Mass number (integer nucleon count).
    pub mass_number: u32,
    /// Exact isotopic mass in unified atomic mass units (u).
    pub exact_mass_u: f64,
    /// Natural abundance fraction (0..=1). For a synthetic single-isotope
    /// record this may be 1.0.
    pub abundance: f64,
}

/// Also likely species names — declared here so the formula map is readable.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementIsotopes {
    /// Element symbol.
    pub element: String,
    /// Isotopes in any order; mass_number is used deterministically.
    pub isotopes: Vec<Isotope>,
}

impl ElementIsotopes {
    /// Validate the isotope table (non-empty, finite positive masses,
    /// abundances in 0..=1 summing to 1 within the source-rounding tolerance).
    pub fn validate(&self) -> Result<(), AnalyticalError> {
        if self.element.trim().is_empty() || self.isotopes.is_empty() {
            return Err(AnalyticalError::InvalidInput(
                "element isotope table needs an element and at least one isotope".to_owned(),
            ));
        }
        let mut sum = 0.0;
        for (index, isotope) in self.isotopes.iter().enumerate() {
            if !isotope.exact_mass_u.is_finite()
                || isotope.exact_mass_u <= 0.0
                || !isotope.abundance.is_finite()
                || !(0.0..=1.0).contains(&isotope.abundance)
            {
                return Err(AnalyticalError::InvalidInput(format!(
                    "isotope {index} has invalid mass or abundance"
                )));
            }
            sum += isotope.abundance;
        }
        // Source tables round abundances (for example IAEA percentages to
        // limited decimal places); retain the values and allow the small
        // rounding discrepancy. The pattern calculation normalizes its final
        // probabilities explicitly.
        if (sum - 1.0).abs() > 2.0e-4 {
            return Err(AnalyticalError::InvalidInput(format!(
                "isotope abundances for {} sum to {sum:.9}, expected 1 within 2e-4 source-rounding tolerance",
                self.element
            )));
        }
        Ok(())
    }

    fn lightest(&self) -> &Isotope {
        self.isotopes
            .iter()
            .min_by_key(|isotope| isotope.mass_number)
            .unwrap_or(&self.isotopes[0])
    }
}

/// One peak in an isotope envelope.
#[derive(Debug, Clone, PartialEq)]
pub struct IsotopePeak {
    /// Exact neutral/ion mass in u (electron correction applied for ions).
    pub exact_mass_u: f64,
    /// m/z for the declared charge magnitude; equal to mass for neutral.
    pub mz: f64,
    /// Relative probability normalized so the largest peak is 1.0.
    pub relative_probability: f64,
    /// Absolute probability of this isotopologue combination.
    pub probability: f64,
}

/// Result of an exact-mass/isotope-pattern calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct MassSpectrumResult {
    /// Monoisotopic neutral exact mass in u (lightest isotope per element).
    pub monoisotopic_mass_u: f64,
    /// Monoisotopic m/z after charge/electron correction.
    pub monoisotopic_mz: f64,
    /// Charge used (signed nonzero or zero for neutral).
    pub charge: i32,
    /// Peaks sorted by m/z.
    pub peaks: Vec<IsotopePeak>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Assumptions/warnings.
    pub assumptions: Vec<String>,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Method description.
    pub method: String,
}

/// Nominal electron mass in u for ion m/z correction.
pub const ELECTRON_MASS_U: f64 = 0.000_548_579_909_65;

/// Compute exact monoisotopic mass and m/z for a formula.
pub fn monoisotopic_mass(
    formula: &BTreeMap<String, u32>,
    isotopes: &[ElementIsotopes],
    charge: i32,
) -> Result<(f64, f64), AnalyticalError> {
    if formula.is_empty() {
        return Err(AnalyticalError::InvalidInput(
            "formula must contain at least one element".to_owned(),
        ));
    }
    let mut table = BTreeMap::new();
    for element in isotopes {
        element.validate()?;
        table.insert(element.element.as_str(), element);
    }
    let mut mass = 0.0;
    for (element, count) in formula {
        if *count == 0 {
            continue;
        }
        let entry = table
            .get(element.as_str())
            .ok_or_else(|| AnalyticalError::MissingParameter(format!("isotopes.{element}")))?;
        mass += f64::from(*count) * entry.lightest().exact_mass_u;
    }
    let mz = if charge == 0 {
        mass
    } else {
        (mass - f64::from(charge) * ELECTRON_MASS_U) / f64::from(charge.abs())
    };
    Ok((mass, mz))
}

/// Compute the isotope envelope by convolution of elemental isotope
/// distributions. The most probable peak is normalized to 1.0.
pub fn isotope_pattern(
    formula: &BTreeMap<String, u32>,
    isotopes: &[ElementIsotopes],
    charge: i32,
) -> Result<MassSpectrumResult, AnalyticalError> {
    if formula.is_empty() {
        return Err(AnalyticalError::InvalidInput(
            "formula must contain at least one element".to_owned(),
        ));
    }
    let mut table = BTreeMap::new();
    for element in isotopes {
        element.validate()?;
        table.insert(element.element.as_str(), element);
    }
    let mut distribution: Vec<(f64, f64)> = vec![(0.0, 1.0)];
    for (element, count) in formula {
        if *count == 0 {
            continue;
        }
        let entry = table
            .get(element.as_str())
            .ok_or_else(|| AnalyticalError::MissingParameter(format!("isotopes.{element}")))?;
        for _ in 0..*count {
            let mut next = Vec::with_capacity(distribution.len() * entry.isotopes.len());
            for (mass, probability) in &distribution {
                for isotope in &entry.isotopes {
                    if isotope.abundance == 0.0 {
                        continue;
                    }
                    next.push((mass + isotope.exact_mass_u, probability * isotope.abundance));
                }
            }
            if next.len() > 20_000 {
                return Err(AnalyticalError::InvalidInput(
                    "isotope envelope exceeds 20,000 isotopologue entries; increase coarse-graining or simplify formula"
                        .to_owned(),
                ));
            }
            distribution = merge_peaks(next, 1.0e-8);
        }
    }
    if distribution.is_empty() {
        return Err(AnalyticalError::InvalidInput(
            "isotope envelope is empty".to_owned(),
        ));
    }
    let max_probability = distribution.iter().map(|(_, p)| *p).fold(0.0_f64, f64::max);
    let total: f64 = distribution.iter().map(|(_, p)| *p).sum();
    let mut peaks: Vec<IsotopePeak> = distribution
        .into_iter()
        .map(|(mass, probability)| {
            let mz = if charge == 0 {
                mass
            } else {
                (mass - f64::from(charge) * ELECTRON_MASS_U) / f64::from(charge.abs())
            };
            IsotopePeak {
                exact_mass_u: mass,
                mz,
                relative_probability: if max_probability > 0.0 {
                    probability / max_probability
                } else {
                    0.0
                },
                probability: if total > 0.0 {
                    probability / total
                } else {
                    0.0
                },
            }
        })
        .collect();
    peaks.sort_by(|a, b| a.mz.partial_cmp(&b.mz).unwrap_or(std::cmp::Ordering::Equal));
    let (monoisotopic_mass_u, monoisotopic_mz) = monoisotopic_mass(formula, isotopes, charge)?;
    Ok(MassSpectrumResult {
        monoisotopic_mass_u,
        monoisotopic_mz,
        charge,
        peaks,
        accuracy: AccuracyLabel::Calculated,
        assumptions: vec![
            "Isotope masses/abundances and electron mass are supplied records; natural abundance is treated as representative of the molecule."
                .to_owned(),
            "Ion m/z applies electron-mass correction for the declared charge and ignores adducts unless included in the formula."
                .to_owned(),
        ],
        warnings: vec![
            "Natural isotope abundances are population values; measured isotope ratios may be biased by instrument discrimination."
                .to_owned(),
        ],
        method: "Exact monoisotopic mass and multinomial isotope envelope by convolution of supplied isotope records; electron-mass correction for declared ion charge".to_owned(),
    })
}

fn merge_peaks(peaks: Vec<(f64, f64)>, tolerance_u: f64) -> Vec<(f64, f64)> {
    let mut sorted = peaks;
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (mass, probability) in sorted {
        if let Some(last) = merged.last_mut()
            && (last.0 - mass).abs() <= tolerance_u
        {
            let total = last.1 + probability;
            if total > 0.0 {
                last.0 = (last.0 * last.1 + mass * probability) / total;
            }
            last.1 = total;
        } else {
            merged.push((mass, probability));
        }
    }
    merged
}

/// Whether two m/z values are resolved for an instrument resolving power `R`.
pub fn peaks_resolved(mz_a: f64, mz_b: f64, resolving_power: f64) -> Result<bool, AnalyticalError> {
    if !mz_a.is_finite() || !mz_b.is_finite() || mz_a <= 0.0 || mz_b <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "m/z values must be finite and positive".to_owned(),
        ));
    }
    if !resolving_power.is_finite() || resolving_power <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "resolving power must be finite and positive".to_owned(),
        ));
    }
    let mean_mz = (mz_a + mz_b) * 0.5;
    Ok((mz_a - mz_b).abs() >= mean_mz / resolving_power)
}

/// Apply a declared ion-suppression fraction to a clean detector response.
pub fn apply_ion_suppression(
    clean_response: f64,
    suppression_fraction: f64,
) -> Result<f64, AnalyticalError> {
    if !clean_response.is_finite() || clean_response < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "clean response must be finite and non-negative".to_owned(),
        ));
    }
    if !suppression_fraction.is_finite() || !(0.0..=1.0).contains(&suppression_fraction) {
        return Err(AnalyticalError::InvalidInput(
            "ion suppression fraction must be finite and within 0..=1".to_owned(),
        ));
    }
    Ok(clean_response * (1.0 - suppression_fraction))
}

/// Measure a target m/z with a declared mass calibration offset and resolution.
pub fn mass_measurement(
    true_mz: f64,
    resolving_power: f64,
    calibration_offset_da: f64,
    mass_uncertainty_da: Option<f64>,
) -> Result<Measurement, AnalyticalError> {
    if !true_mz.is_finite() || true_mz <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "true m/z must be finite and positive".to_owned(),
        ));
    }
    if !resolving_power.is_finite() || resolving_power <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "resolving power must be finite and positive".to_owned(),
        ));
    }
    if !calibration_offset_da.is_finite() {
        return Err(AnalyticalError::InvalidInput(
            "calibration offset must be finite".to_owned(),
        ));
    }
    let observed = true_mz + calibration_offset_da;
    let resolution_width = true_mz / resolving_power;
    let mut warnings = vec![
        "Observed m/z includes the declared calibration offset; peak overlap is assessed with m/Δm resolution."
            .to_owned(),
    ];
    if mass_uncertainty_da.is_none() {
        warnings.push("mass uncertainty Unknown: no mass-accuracy record supplied".to_owned());
    }
    let mut measurement = Measurement::known(
        "m/z",
        observed,
        "m/z",
        mass_uncertainty_da,
        AccuracyLabel::Estimated,
        "Mass-spectrometry m/z: true m/z + declared calibration offset; resolution width = m/R",
        vec![
            "Observed m/z is reported with the declared offset; resolving power is reported separately and does not sharpen the centroid."
                .to_owned(),
        ],
        warnings,
        Vec::new(),
        true,
    );
    measurement.assumptions.push(format!(
        "resolution width (m/Δm) = {resolution_width:.6e} m/z"
    ));
    Ok(measurement)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn synthetic_table() -> Vec<ElementIsotopes> {
        vec![
            ElementIsotopes {
                element: "X".to_owned(),
                isotopes: vec![
                    Isotope {
                        mass_number: 10,
                        exact_mass_u: 10.0,
                        abundance: 0.8,
                    },
                    Isotope {
                        mass_number: 11,
                        exact_mass_u: 11.0,
                        abundance: 0.2,
                    },
                ],
            },
            ElementIsotopes {
                element: "Y".to_owned(),
                isotopes: vec![Isotope {
                    mass_number: 20,
                    exact_mass_u: 20.0,
                    abundance: 1.0,
                }],
            },
        ]
    }

    #[test]
    fn exact_mass_and_isotope_pattern_are_combinatorial() {
        let table = synthetic_table();
        let mut formula = BTreeMap::new();
        formula.insert("X".to_owned(), 2);
        formula.insert("Y".to_owned(), 1);
        let result = isotope_pattern(&formula, &table, 0).unwrap();
        assert!((result.monoisotopic_mass_u - 40.0).abs() < 1.0e-12);
        // X2: 0.64 at 20, 0.32 at 21, 0.04 at 22; plus Y(20) => 40/41/42.
        assert_eq!(result.peaks.len(), 3);
        let probabilities: Vec<f64> = result.peaks.iter().map(|p| p.probability).collect();
        assert!((probabilities[0] - 0.64).abs() < 1.0e-12);
        assert!((probabilities[1] - 0.32).abs() < 1.0e-12);
        assert!((probabilities[2] - 0.04).abs() < 1.0e-12);
        assert!((result.peaks[0].relative_probability - 1.0).abs() < 1.0e-12);
    }

    #[test]
    fn charge_applies_electron_mass_correction_and_scales_mz() {
        let table = synthetic_table();
        let mut formula = BTreeMap::new();
        formula.insert("Y".to_owned(), 1);
        let (mass, mz) = monoisotopic_mass(&formula, &table, 2).unwrap();
        assert!((mass - 20.0).abs() < 1.0e-12);
        let expected = (20.0 - 2.0 * ELECTRON_MASS_U) / 2.0;
        assert!((mz - expected).abs() < 1.0e-15);
        let result = isotope_pattern(&formula, &table, 1).unwrap();
        assert!((result.monoisotopic_mz - (20.0 - ELECTRON_MASS_U)).abs() < 1.0e-12);
    }

    #[test]
    fn missing_isotope_data_and_bad_abundance_are_rejected() {
        let table = synthetic_table();
        let mut formula = BTreeMap::new();
        formula.insert("Z".to_owned(), 1);
        assert!(matches!(
            isotope_pattern(&formula, &table, 0),
            Err(AnalyticalError::MissingParameter(_))
        ));
        let mut bad = table.clone();
        bad[0].isotopes[0].abundance = 0.9;
        assert!(isotope_pattern(&formula, &bad, 0).is_err());
    }

    #[test]
    fn resolution_and_offset_are_reported() {
        assert!(peaks_resolved(100.0, 100.01, 50_000.0).unwrap());
        assert!(!peaks_resolved(100.0, 100.001, 50_000.0).unwrap());
        let measured = mass_measurement(100.0, 50_000.0, 0.002, Some(0.001)).unwrap();
        assert!((measured.value.unwrap() - 100.002).abs() < 1.0e-12);
        assert!(
            measured
                .assumptions
                .iter()
                .any(|a| a.contains("resolution width"))
        );
        assert!((apply_ion_suppression(100.0, 0.2).unwrap() - 80.0).abs() < 1.0e-12);
        assert!(apply_ion_suppression(100.0, 1.2).is_err());
    }
}
