//! X-ray diffraction forward helpers: unit-cell d-spacing, Bragg angles and
//! cell-based reflection positions.
//!
//! This module computes positions from an explicit unit cell. Structure-factor
//! intensities require sourced atomic coordinates/scattering factors and are
//! intentionally not invented here.

use crate::analytical::AnalyticalError;

/// Direct unit-cell parameters in angstroms and degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitCell {
    /// a axis length in angstroms.
    pub a_angstrom: f64,
    /// b axis length in angstroms.
    pub b_angstrom: f64,
    /// c axis length in angstroms.
    pub c_angstrom: f64,
    /// alpha angle (between b and c) in degrees.
    pub alpha_deg: f64,
    /// beta angle (between a and c) in degrees.
    pub beta_deg: f64,
    /// gamma angle (between a and b) in degrees.
    pub gamma_deg: f64,
}

impl UnitCell {
    fn validate(&self) -> Result<(), AnalyticalError> {
        for (value, label) in [
            (self.a_angstrom, "a_angstrom"),
            (self.b_angstrom, "b_angstrom"),
            (self.c_angstrom, "c_angstrom"),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(AnalyticalError::InvalidInput(format!(
                    "{label} must be finite and positive"
                )));
            }
        }
        for (value, label) in [
            (self.alpha_deg, "alpha_deg"),
            (self.beta_deg, "beta_deg"),
            (self.gamma_deg, "gamma_deg"),
        ] {
            if !value.is_finite() || value <= 0.0 || value >= 180.0 {
                return Err(AnalyticalError::InvalidInput(format!(
                    "{label} must be finite and strictly between 0 and 180 degrees"
                )));
            }
        }
        Ok(())
    }

    fn metric_tensor(&self) -> [[f64; 3]; 3] {
        let alpha = self.alpha_deg.to_radians();
        let beta = self.beta_deg.to_radians();
        let gamma = self.gamma_deg.to_radians();
        let a = self.a_angstrom;
        let b = self.b_angstrom;
        let c = self.c_angstrom;
        [
            [a * a, a * b * gamma.cos(), a * c * beta.cos()],
            [a * b * gamma.cos(), b * b, b * c * alpha.cos()],
            [a * c * beta.cos(), b * c * alpha.cos(), c * c],
        ]
    }
}

fn inverse_3x3(m: [[f64; 3]; 3]) -> Result<[[f64; 3]; 3], AnalyticalError> {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if !det.is_finite() || det.abs() <= 1.0e-18 {
        return Err(AnalyticalError::InvalidInput(
            "unit cell metric tensor is singular".to_owned(),
        ));
    }
    let inv_det = 1.0 / det;
    let cofactor = |r: usize, c: usize| -> f64 {
        let r1 = (r + 1) % 3;
        let r2 = (r + 2) % 3;
        let c1 = (c + 1) % 3;
        let c2 = (c + 2) % 3;
        let minor = m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
        if (r + c).is_multiple_of(2) {
            minor
        } else {
            -minor
        }
    };
    let mut inverse = [[0.0; 3]; 3];
    for (r, row) in inverse.iter_mut().enumerate() {
        for (c, value) in row.iter_mut().enumerate() {
            *value = cofactor(c, r) * inv_det;
        }
    }
    Ok(inverse)
}

/// Interplanar spacing `d_hkl` in angstroms for Miller indices.
pub fn d_spacing_angstrom(cell: &UnitCell, h: i32, k: i32, l: i32) -> Result<f64, AnalyticalError> {
    cell.validate()?;
    if h == 0 && k == 0 && l == 0 {
        return Err(AnalyticalError::InvalidInput(
            "Miller indices must not all be zero".to_owned(),
        ));
    }
    let g = cell.metric_tensor();
    let g_star = inverse_3x3(g)?;
    let hkl = [f64::from(h), f64::from(k), f64::from(l)];
    let mut value = 0.0;
    for (r, row) in g_star.iter().enumerate() {
        for (c, gij) in row.iter().enumerate() {
            value += hkl[r] * gij * hkl[c];
        }
    }
    if value <= 0.0 || !value.is_finite() {
        return Err(AnalyticalError::InvalidInput(
            "invalid reciprocal metric for reflection".to_owned(),
        ));
    }
    Ok(1.0 / value.sqrt())
}

/// Bragg angle `2 theta` in degrees for wavelength and d-spacing.
pub fn bragg_two_theta_deg(
    wavelength_angstrom: f64,
    d_angstrom: f64,
) -> Result<Option<f64>, AnalyticalError> {
    if !wavelength_angstrom.is_finite() || wavelength_angstrom <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "wavelength must be finite and positive".to_owned(),
        ));
    }
    if !d_angstrom.is_finite() || d_angstrom <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "d-spacing must be finite and positive".to_owned(),
        ));
    }
    let ratio = wavelength_angstrom / (2.0 * d_angstrom);
    if ratio > 1.0 {
        return Ok(None);
    }
    Ok(Some(2.0 * ratio.asin().to_degrees()))
}

/// Unique cell-based powder reflection positions for `h,k,l` in `-hmax..=hmax`.
/// Intensities are deliberately not computed without structure factors.
#[derive(Debug, Clone, PartialEq)]
pub struct PowderReflection {
    /// d-spacing in angstroms.
    pub d_angstrom: f64,
    /// Bragg `2 theta` in degrees.
    pub two_theta_deg: f64,
    /// Representative Miller indices (first in deterministic search order).
    pub h: i32,
    /// Representative Miller index.
    pub k: i32,
    /// Representative Miller index.
    pub l: i32,
}

/// Generate unique cell-based powder reflection positions.
pub fn powder_reflections(
    cell: &UnitCell,
    wavelength_angstrom: f64,
    hmax: i32,
) -> Result<Vec<PowderReflection>, AnalyticalError> {
    cell.validate()?;
    if hmax <= 0 || hmax > 12 {
        return Err(AnalyticalError::InvalidInput(
            "hmax must be between 1 and 12 for the bounded reflection search".to_owned(),
        ));
    }
    let mut reflections = Vec::new();
    for h in -hmax..=hmax {
        for k in -hmax..=hmax {
            for l in -hmax..=hmax {
                if h == 0 && k == 0 && l == 0 {
                    continue;
                }
                let d = d_spacing_angstrom(cell, h, k, l)?;
                let Some(two_theta) = bragg_two_theta_deg(wavelength_angstrom, d)? else {
                    continue;
                };
                if reflections
                    .iter()
                    .any(|existing: &PowderReflection| (existing.d_angstrom - d).abs() <= 1.0e-6)
                {
                    continue;
                }
                reflections.push(PowderReflection {
                    d_angstrom: d,
                    two_theta_deg: two_theta,
                    h,
                    k,
                    l,
                });
            }
        }
    }
    reflections.sort_by(|a, b| {
        a.two_theta_deg
            .partial_cmp(&b.two_theta_deg)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(reflections)
}

/// One atom site in a unit cell.
#[derive(Debug, Clone, PartialEq)]
pub struct AtomSite {
    /// Element symbol used to look up scattering factors.
    pub element: String,
    /// Fractional coordinates `[x, y, z]` in the unit cell.
    pub fractional: [f64; 3],
    /// Site occupancy (0..=1).
    pub occupancy: f64,
    /// Isotropic Debye–Waller factor in square angstroms.
    pub b_iso_angstrom2: f64,
}

/// One point of an atomic scattering-factor table in `s = sin(theta)/lambda`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScatteringPoint {
    /// `s = sin(theta)/lambda` in inverse angstroms.
    pub s_per_angstrom: f64,
    /// Scattering factor in electron units.
    pub f_electrons: f64,
}

/// Scattering-factor table for one element.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementScattering {
    /// Element symbol.
    pub element: String,
    /// Tabulated points sorted or sortable by `s`.
    pub points: Vec<ScatteringPoint>,
}

fn scattering_factor(
    tables: &[ElementScattering],
    element: &str,
    s: f64,
) -> Result<f64, AnalyticalError> {
    if !s.is_finite() || s < 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "scattering s must be finite and non-negative".to_owned(),
        ));
    }
    let table = tables
        .iter()
        .find(|table| table.element == element)
        .ok_or_else(|| {
            AnalyticalError::MissingParameter(format!("scattering_factors.{element}"))
        })?;
    if table.points.is_empty() {
        return Err(AnalyticalError::MissingParameter(format!(
            "scattering_factors.{element}"
        )));
    }
    let mut points = table.points.clone();
    points.sort_by(|a, b| {
        a.s_per_angstrom
            .partial_cmp(&b.s_per_angstrom)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (index, point) in points.iter().enumerate() {
        if !point.s_per_angstrom.is_finite() || !point.f_electrons.is_finite() {
            return Err(AnalyticalError::InvalidInput(format!(
                "scattering point {index} for {element} is non-finite"
            )));
        }
    }
    if s < points[0].s_per_angstrom || s > points[points.len() - 1].s_per_angstrom {
        return Err(AnalyticalError::InvalidInput(format!(
            "s={s} is outside the declared scattering-factor range for {element}"
        )));
    }
    for pair in points.windows(2) {
        let [left, right] = pair else { continue };
        if s >= left.s_per_angstrom && s <= right.s_per_angstrom {
            if (right.s_per_angstrom - left.s_per_angstrom).abs() <= f64::EPSILON {
                return Ok(left.f_electrons);
            }
            let t = (s - left.s_per_angstrom) / (right.s_per_angstrom - left.s_per_angstrom);
            return Ok(left.f_electrons + t * (right.f_electrons - left.f_electrons));
        }
    }
    Err(AnalyticalError::InvalidInput(format!(
        "scattering factor interpolation failed for {element} at s={s}"
    )))
}

/// Computed structure factor for one reflection.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureFactor {
    /// Real part in electron units.
    pub real: f64,
    /// Imaginary part in electron units.
    pub imaginary: f64,
    /// `|F|^2`.
    pub magnitude_squared: f64,
}

/// Compute `F_hkl = sum_j occ_j f_j(s) exp(-B_j s^2) exp(2 pi i (h x + k y + l z))`.
pub fn structure_factor(
    cell: &UnitCell,
    atoms: &[AtomSite],
    scattering_tables: &[ElementScattering],
    h: i32,
    k: i32,
    l: i32,
) -> Result<StructureFactor, AnalyticalError> {
    let d = d_spacing_angstrom(cell, h, k, l)?;
    let s = 1.0 / (2.0 * d);
    if atoms.is_empty() {
        return Err(AnalyticalError::MissingParameter(
            "diffraction.atom_sites".to_owned(),
        ));
    }
    let mut real = 0.0;
    let mut imaginary = 0.0;
    for (index, atom) in atoms.iter().enumerate() {
        if !atom.occupancy.is_finite()
            || !(0.0..=1.0).contains(&atom.occupancy)
            || !atom.b_iso_angstrom2.is_finite()
            || atom.b_iso_angstrom2 < 0.0
            || atom.fractional.iter().any(|value| !value.is_finite())
        {
            return Err(AnalyticalError::InvalidInput(format!(
                "atom site {index} has invalid occupancy/B/coordinates"
            )));
        }
        let f = scattering_factor(scattering_tables, &atom.element, s)?;
        let dw = (-atom.b_iso_angstrom2 * s * s).exp();
        let amplitude = atom.occupancy * f * dw;
        let phase = 2.0
            * std::f64::consts::PI
            * (f64::from(h) * atom.fractional[0]
                + f64::from(k) * atom.fractional[1]
                + f64::from(l) * atom.fractional[2]);
        real += amplitude * phase.cos();
        imaginary += amplitude * phase.sin();
    }
    let magnitude_squared = real * real + imaginary * imaginary;
    Ok(StructureFactor {
        real,
        imaginary,
        magnitude_squared,
    })
}

/// Powder Lorentz–polarisation factor for an unpolarised laboratory source.
pub fn lorentz_polarisation_factor(two_theta_deg: f64) -> Result<f64, AnalyticalError> {
    if !two_theta_deg.is_finite() || !(0.0..180.0).contains(&two_theta_deg) {
        return Err(AnalyticalError::InvalidInput(
            "2 theta must be finite and strictly between 0 and 180 degrees".to_owned(),
        ));
    }
    let theta = (two_theta_deg * 0.5).to_radians();
    let two_theta = two_theta_deg.to_radians();
    let sin_theta = theta.sin();
    let cos_theta = theta.cos();
    if sin_theta.abs() <= f64::EPSILON || cos_theta.abs() <= f64::EPSILON {
        return Err(AnalyticalError::InvalidInput(
            "Lorentz-polarisation factor is undefined at 0/180 degrees or theta=90".to_owned(),
        ));
    }
    Ok((1.0 + two_theta.cos().powi(2)) / (sin_theta * sin_theta * cos_theta))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn cubic(a: f64) -> UnitCell {
        UnitCell {
            a_angstrom: a,
            b_angstrom: a,
            c_angstrom: a,
            alpha_deg: 90.0,
            beta_deg: 90.0,
            gamma_deg: 90.0,
        }
    }

    #[test]
    fn cubic_d_spacing_matches_analytic_formula() {
        let cell = cubic(5.0);
        let d = d_spacing_angstrom(&cell, 1, 1, 0).unwrap();
        assert!((d - 5.0 / 2.0_f64.sqrt()).abs() < 1.0e-12);
        let d211 = d_spacing_angstrom(&cell, 2, 1, 1).unwrap();
        assert!((d211 - 5.0 / 6.0_f64.sqrt()).abs() < 1.0e-12);
        assert!(d_spacing_angstrom(&cell, 0, 0, 0).is_err());
    }

    #[test]
    fn bragg_angle_and_powder_positions_are_computed() {
        let two_theta = bragg_two_theta_deg(1.0, 5.0).unwrap().unwrap();
        let expected = 2.0 * (0.1_f64).asin().to_degrees();
        assert!((two_theta - expected).abs() < 1.0e-12);
        assert!(bragg_two_theta_deg(20.0, 5.0).unwrap().is_none());
        let peaks = powder_reflections(&cubic(5.0), 1.0, 2).unwrap();
        assert!(!peaks.is_empty());
        assert!(
            peaks
                .windows(2)
                .all(|w| w[0].two_theta_deg <= w[1].two_theta_deg)
        );
        // 100, 010 and 001 are symmetry-equivalent and must yield one unique d.
        let d100_count = peaks
            .iter()
            .filter(|peak| (peak.d_angstrom - 5.0).abs() < 1.0e-6)
            .count();
        assert_eq!(d100_count, 1);
    }

    #[test]
    fn structure_factor_intensities_follow_phases_and_occupancy() {
        let cell = cubic(5.0);
        let tables = [ElementScattering {
            element: "X".to_owned(),
            points: vec![
                ScatteringPoint {
                    s_per_angstrom: 0.0,
                    f_electrons: 10.0,
                },
                ScatteringPoint {
                    s_per_angstrom: 1.0,
                    f_electrons: 10.0,
                },
            ],
        }];
        let origin = [AtomSite {
            element: "X".to_owned(),
            fractional: [0.0, 0.0, 0.0],
            occupancy: 0.5,
            b_iso_angstrom2: 0.0,
        }];
        let f = structure_factor(&cell, &origin, &tables, 1, 0, 0).unwrap();
        assert!((f.magnitude_squared - 25.0).abs() < 1.0e-12);
        // Two identical atoms at 0 and 1/2 in x: h=1 cancels, h=2 adds.
        let pair = [
            origin[0].clone(),
            AtomSite {
                element: "X".to_owned(),
                fractional: [0.5, 0.0, 0.0],
                occupancy: 0.5,
                b_iso_angstrom2: 0.0,
            },
        ];
        let odd = structure_factor(&cell, &pair, &tables, 1, 0, 0).unwrap();
        let even = structure_factor(&cell, &pair, &tables, 2, 0, 0).unwrap();
        assert!(odd.magnitude_squared < 1.0e-20);
        assert!((even.magnitude_squared - 100.0).abs() < 1.0e-10);
        assert!(lorentz_polarisation_factor(20.0).unwrap() > 0.0);
        assert!(structure_factor(&cell, &pair, &[], 2, 0, 0).is_err());
    }

    #[test]
    fn invalid_cell_is_rejected() {
        let mut cell = cubic(5.0);
        cell.alpha_deg = 0.0;
        assert!(d_spacing_angstrom(&cell, 1, 0, 0).is_err());
        assert!(powder_reflections(&cubic(5.0), 1.0, 0).is_err());
    }
}
