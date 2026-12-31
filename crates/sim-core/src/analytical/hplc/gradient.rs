//! Gradient-elution retention model with dwell time (Milestone H2).
//!
//! Fundamental migration equation used here (verified against standard
//! gradient-elution theory):
//!
//! `integral from 0 to tR - t0 of dt / (t0 * k(phi_col(t))) = 1`
//!
//! where `t0` is the column hold-up time, `tR` the total retention time and
//! `phi_col(t)` the mobile-phase composition reaching the column at time t.
//! With dwell time `tD = V_D / F`, the column composition is the program
//! composition delayed by `tD`: `phi_col(t) = phi_program(max(0, t - tD))`
//! while the program is running, holding the initial/final composition before
//! and after. This reduces to `tR = t0(1+k)` for constant k.

use crate::analytical::hplc::{Column, HplcError, LssRetention};

const LN_10: f64 = std::f64::consts::LN_10;

/// One linear gradient segment.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientSegment {
    /// Segment duration in seconds (>0).
    pub duration_s: f64,
    /// Organic fraction at segment start.
    pub start_phi: f64,
    /// Organic fraction at segment end.
    pub end_phi: f64,
}

/// Piecewise-linear gradient program.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientProgram {
    /// Contiguous segments starting at time 0.
    pub segments: Vec<GradientSegment>,
}

impl GradientProgram {
    /// Construct a single linear gradient from `start_phi` to `end_phi`.
    pub fn linear(start_phi: f64, end_phi: f64, duration_s: f64) -> Result<Self, HplcError> {
        let program = Self {
            segments: vec![GradientSegment {
                duration_s,
                start_phi,
                end_phi,
            }],
        };
        program.validate()?;
        Ok(program)
    }

    /// Validate segment durations/phi bounds and contiguity.
    pub fn validate(&self) -> Result<(), HplcError> {
        if self.segments.is_empty() {
            return Err(HplcError::MissingParameter("gradient.segments".to_owned()));
        }
        let mut previous_end: Option<f64> = None;
        for (index, segment) in self.segments.iter().enumerate() {
            if !segment.duration_s.is_finite() || segment.duration_s <= 0.0 {
                return Err(HplcError::InvalidInput(format!(
                    "gradient segment {index} duration must be finite and positive"
                )));
            }
            for value in [segment.start_phi, segment.end_phi] {
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err(HplcError::InvalidInput(format!(
                        "gradient segment {index} phi must be finite and in 0..=1"
                    )));
                }
            }
            if let Some(previous) = previous_end
                && (segment.start_phi - previous).abs() > 1.0e-12
            {
                return Err(HplcError::InvalidInput(format!(
                    "gradient segment {index} starts at phi {} but previous ends at {previous}",
                    segment.start_phi
                )));
            }
            previous_end = Some(segment.end_phi);
        }
        Ok(())
    }

    /// Total programmed gradient duration in seconds.
    #[must_use]
    pub fn total_duration_s(&self) -> f64 {
        self.segments.iter().map(|segment| segment.duration_s).sum()
    }

    /// Programmed organic fraction at program time `tau` (seconds); holds
    /// initial composition for negative tau and final composition after the
    /// last segment.
    pub fn phi_at(&self, tau: f64) -> Result<f64, HplcError> {
        self.validate()?;
        if !tau.is_finite() {
            return Err(HplcError::InvalidInput(
                "gradient time must be finite".to_owned(),
            ));
        }
        let first = self
            .segments
            .first()
            .ok_or_else(|| HplcError::MissingParameter("gradient.segments".to_owned()))?;
        if tau <= 0.0 {
            return Ok(first.start_phi);
        }
        let mut elapsed = 0.0;
        for segment in &self.segments {
            let end = elapsed + segment.duration_s;
            if tau <= end {
                let fraction = (tau - elapsed) / segment.duration_s;
                return Ok(segment.start_phi + fraction * (segment.end_phi - segment.start_phi));
            }
            elapsed = end;
        }
        Ok(self
            .segments
            .last()
            .map(|segment| segment.end_phi)
            .unwrap_or(first.start_phi))
    }

    /// Check every programmed phi lies inside the analyte's declared LSS
    /// validity interval.
    pub fn validate_against_lss(&self, retention: &LssRetention) -> Result<(), HplcError> {
        self.validate()?;
        retention.validate()?;
        for segment in &self.segments {
            for value in [segment.start_phi, segment.end_phi] {
                if value < retention.phi_min || value > retention.phi_max {
                    return Err(HplcError::OutOfRange(format!(
                        "gradient phi {value} is outside analyte validity {}..={}",
                        retention.phi_min, retention.phi_max
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Dwell time from dwell volume and flow: `tD = V_D / F`.
pub fn dwell_time_s(column: &Column, dwell_volume_m3: f64) -> Result<f64, HplcError> {
    column.validate()?;
    if !dwell_volume_m3.is_finite() || dwell_volume_m3 < 0.0 {
        return Err(HplcError::InvalidInput(
            "dwell volume must be finite and non-negative".to_owned(),
        ));
    }
    Ok(dwell_volume_m3 / column.flow_m3_per_s)
}

/// Result of gradient-retention root solve.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientRetentionResult {
    /// Total retention time tR in seconds.
    pub retention_time_s: f64,
    /// Migration-time root u = tR - t0 in seconds.
    pub migration_time_s: f64,
    /// Integration/root iterations.
    pub iterations: usize,
    /// Residual |I(u)-1|.
    pub integral_residual: f64,
    /// Integration tolerance used for the adaptive Simpson rule.
    pub integration_tolerance: f64,
    /// Method description.
    pub method: String,
}

fn phi_column(program: &GradientProgram, time_s: f64, dwell_time_s: f64) -> Result<f64, HplcError> {
    // Column composition is the program delayed by tD. For times before the
    // delay has elapsed the column still sees the initial program composition.
    if time_s <= dwell_time_s {
        return program.phi_at(0.0);
    }
    program.phi_at(time_s - dwell_time_s)
}

fn integrand(
    time_s: f64,
    t0: f64,
    program: &GradientProgram,
    dwell_time_s: f64,
    retention: &LssRetention,
) -> Result<f64, HplcError> {
    let phi = phi_column(program, time_s, dwell_time_s)?;
    if phi < retention.phi_min || phi > retention.phi_max {
        return Err(HplcError::OutOfRange(format!(
            "gradient column composition {phi} is outside validity {}..={}",
            retention.phi_min, retention.phi_max
        )));
    }
    let k = retention.retention_factor(phi)?;
    if k <= 0.0 || !k.is_finite() {
        return Err(HplcError::InvalidInput(
            "retention factor must be finite and positive during gradient integration".to_owned(),
        ));
    }
    Ok(1.0 / (t0 * k))
}

fn composite_simpson<F>(f: &F, a: f64, b: f64, panels: usize) -> Result<f64, HplcError>
where
    F: Fn(f64) -> Result<f64, HplcError>,
{
    // panels is always even (starts at 8 and doubles).
    let h = (b - a) / panels as f64;
    let mut total = f(a)? + f(b)?;
    for index in 1..panels {
        let x = a + h * index as f64;
        let weight = if index % 2 == 1 { 4.0 } else { 2.0 };
        total += weight * f(x)?;
    }
    Ok(total * h / 3.0)
}

fn integrate_smooth_interval<F>(
    f: &F,
    a: f64,
    b: f64,
    tolerance: f64,
) -> Result<(f64, usize), HplcError>
where
    F: Fn(f64) -> Result<f64, HplcError>,
{
    let mut panels = 8_usize;
    let mut previous = composite_simpson(f, a, b, panels)?;
    let mut iterations = 1;
    loop {
        panels *= 2;
        let current = composite_simpson(f, a, b, panels)?;
        iterations += 1;
        let error_estimate = (current - previous).abs() / 15.0;
        if error_estimate <= tolerance || panels >= 65_536 {
            return Ok((current, iterations));
        }
        previous = current;
    }
}

fn integrate_migration(
    upper_s: f64,
    t0: f64,
    program: &GradientProgram,
    dwell_s: f64,
    retention: &LssRetention,
    tolerance: f64,
) -> Result<(f64, usize), HplcError> {
    if upper_s <= 0.0 {
        return Ok((0.0, 0));
    }
    // Split at dwell end and every program segment boundary (shifted by dwell)
    // so each smooth piece is integrated with composite Simpson panel
    // refinement (error estimate |I_2n - I_n|/15, tolerance allocated per
    // smooth piece).
    let mut breakpoints = vec![0.0, upper_s];
    if dwell_s > 0.0 && dwell_s < upper_s {
        breakpoints.push(dwell_s);
    }
    let mut elapsed = 0.0;
    for segment in &program.segments {
        elapsed += segment.duration_s;
        let boundary = dwell_s + elapsed;
        if boundary > 0.0 && boundary < upper_s {
            breakpoints.push(boundary);
        }
    }
    breakpoints.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    breakpoints.dedup_by(|a, b| (*a - *b).abs() <= 1.0e-14 * upper_s.max(1.0));
    let piece_count = breakpoints.len().saturating_sub(1).max(1);
    let piece_tolerance = tolerance / piece_count as f64;
    let integrand_closure = |time: f64| integrand(time, t0, program, dwell_s, retention);
    let mut area = 0.0;
    let mut iterations = 0;
    for pair in breakpoints.windows(2) {
        let [a, b] = pair else { continue };
        if *b <= *a {
            continue;
        }
        let (piece, count) =
            integrate_smooth_interval(&integrand_closure, *a, *b, piece_tolerance)?;
        area += piece;
        iterations += count;
    }
    Ok((area, iterations))
}

/// Compute gradient retention time with adaptive numerical integration under
/// the fundamental gradient-elution equation.
///
/// The root is bracketed by expanding `u = tR - t0` and solved by bisection
/// (`atol=1e-9 s`, `rtol=1e-10` plus integral tolerance `1e-10`). If no root
/// is bracketed before `max_search_s`, an explicit error is returned.
pub fn gradient_retention_time(
    column: &Column,
    retention: &LssRetention,
    program: &GradientProgram,
    dwell_s: f64,
) -> Result<GradientRetentionResult, HplcError> {
    column.validate()?;
    retention.validate()?;
    program.validate_against_lss(retention)?;
    if !dwell_s.is_finite() || dwell_s < 0.0 {
        return Err(HplcError::InvalidInput(
            "dwell time must be finite and non-negative".to_owned(),
        ));
    }
    let t0 = column.hold_up_time_s()?;
    let tolerance = 1.0e-10;
    let k0 = retention.retention_factor(program.phi_at(0.0)?)?;
    let isocratic_u = t0 * k0;

    // If the band would elute before the delayed gradient reaches the column,
    // the exact isocratic branch applies.
    if isocratic_u <= dwell_s {
        let t_r = t0 + isocratic_u;
        return Ok(GradientRetentionResult {
            retention_time_s: t_r,
            migration_time_s: isocratic_u,
            iterations: 0,
            integral_residual: 0.0,
            integration_tolerance: tolerance,
            method: "Gradient migration integral; isocratic branch before dwell-delayed gradient reaches column".to_owned(),
        });
    }

    let target = 1.0;
    let mut low = 0.0;
    // Start with a modest bracket and double. Starting at the full isocratic
    // time can include an extreme gradient exponent and make adaptive
    // integration unnecessarily expensive before the root bracket is found.
    let mut high = (dwell_s + 1.0).max(1.0);
    let mut total_iterations = 0;
    let (mut high_integral, count) =
        integrate_migration(high, t0, program, dwell_s, retention, tolerance)?;
    total_iterations += count;
    let max_search_s = 1.0e9_f64;
    while high_integral < target && high < max_search_s {
        high *= 2.0;
        let (integral, count) =
            integrate_migration(high, t0, program, dwell_s, retention, tolerance)?;
        high_integral = integral;
        total_iterations += count;
    }
    if high_integral < target {
        return Err(HplcError::Solver(format!(
            "gradient root not bracketed within {max_search_s:.1e} s migration time"
        )));
    }
    let bisection_tolerance = 1.0e-10_f64.max(1.0e-9);
    let max_iterations = 200;
    let mut middle = 0.5 * (low + high);
    let mut middle_integral = 0.0;
    let mut iterations = 0;
    while (high - low).abs() > bisection_tolerance && iterations < max_iterations {
        middle = 0.5 * (low + high);
        let (integral, count) =
            integrate_migration(middle, t0, program, dwell_s, retention, tolerance)?;
        total_iterations += count;
        middle_integral = integral;
        if (integral - target).abs() < tolerance {
            break;
        }
        if integral < target {
            low = middle;
        } else {
            high = middle;
        }
        iterations += 1;
    }
    if (middle_integral - target).abs() > 1.0e-6 && iterations >= max_iterations {
        return Err(HplcError::Solver(
            "gradient root did not converge within maximum iterations".to_owned(),
        ));
    }
    let residual = (middle_integral - target).abs();
    Ok(GradientRetentionResult {
        retention_time_s: t0 + middle,
        migration_time_s: middle,
        iterations: total_iterations + iterations,
        integral_residual: residual,
        integration_tolerance: tolerance,
        method: "Gradient migration integral solved with adaptive Simpson integration (split at dwell/segment boundaries) and bisection root solve".to_owned(),
    })
}

/// Closed-form retention time for a single linear gradient while the analyte
/// elutes during the ramp (used as an independent check in H2).
///
/// For `phi(τ)=phi0+Bτ`, `B=(phi1-phi0)/t_g`, `a=S*B*ln(10)` and
/// `t0*k0 > tD`:
/// `tR = t0 + tD + (1/a) ln(1 + a (t0*k0 - tD))`,
/// provided the elution adjusted time minus dwell is within `t_g`.
pub fn linear_gradient_retention_time_closed_form(
    column: &Column,
    retention: &LssRetention,
    phi_start: f64,
    phi_end: f64,
    gradient_time_s: f64,
    dwell_s: f64,
) -> Result<GradientRetentionResult, HplcError> {
    column.validate()?;
    retention.validate()?;
    if !gradient_time_s.is_finite() || gradient_time_s <= 0.0 {
        return Err(HplcError::InvalidInput(
            "gradient time must be finite and positive".to_owned(),
        ));
    }
    if !dwell_s.is_finite() || dwell_s < 0.0 {
        return Err(HplcError::InvalidInput(
            "dwell time must be finite and non-negative".to_owned(),
        ));
    }
    for (value, label) in [(phi_start, "phi_start"), (phi_end, "phi_end")] {
        if !value.is_finite() || value < retention.phi_min || value > retention.phi_max {
            return Err(HplcError::OutOfRange(format!(
                "{label} {value} outside validity {}..={}",
                retention.phi_min, retention.phi_max
            )));
        }
    }
    let t0 = column.hold_up_time_s()?;
    let k0 = retention.retention_factor(phi_start)?;
    let adjusted_isocratic = t0 * k0;
    if adjusted_isocratic <= dwell_s {
        return Ok(GradientRetentionResult {
            retention_time_s: t0 + adjusted_isocratic,
            migration_time_s: adjusted_isocratic,
            iterations: 0,
            integral_residual: 0.0,
            integration_tolerance: 0.0,
            method: "Closed-form isocratic branch before dwell-delayed gradient reaches column"
                .to_owned(),
        });
    }
    let b = (phi_end - phi_start) / gradient_time_s;
    let a = retention.s * b * LN_10;
    if !a.is_finite() || a <= 0.0 {
        return Err(HplcError::InvalidInput(
            "closed-form gradient requires a positive increasing linear gradient (S>0, phi_end>phi_start)"
                .to_owned(),
        ));
    }
    let argument = 1.0 + a * (adjusted_isocratic - dwell_s);
    if argument <= 0.0 || !argument.is_finite() {
        return Err(HplcError::Solver(
            "closed-form gradient argument is not positive/finite".to_owned(),
        ));
    }
    let migration_after_dwell = argument.ln() / a;
    if migration_after_dwell > gradient_time_s {
        return Err(HplcError::OutOfRange(
            "closed-form solution requires elution during the linear gradient ramp; use numerical integration"
                .to_owned(),
        ));
    }
    let migration_time = dwell_s + migration_after_dwell;
    Ok(GradientRetentionResult {
        retention_time_s: t0 + migration_time,
        migration_time_s: migration_time,
        iterations: 0,
        integral_residual: 0.0,
        integration_tolerance: 0.0,
        method: "Closed-form LSS linear-gradient solution with dwell time".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::analytical::hplc::{Column, EfficiencyModel};

    fn column_with_t0(t0_s: f64) -> Column {
        let area = std::f64::consts::PI * (0.0023_f64).powi(2);
        let flow = area * 0.1 * 0.65 / t0_s;
        Column {
            id: "synthetic-gradient-column".to_owned(),
            length_m: 0.1,
            internal_diameter_m: 0.0046,
            particle_diameter_m: 5.0e-6,
            porosity_total: 0.65,
            external_porosity: 0.40,
            flow_m3_per_s: flow,
            temperature_k: 298.15,
            efficiency: EfficiencyModel::PlateCount { n: 8000.0 },
            valid_temperature_range_k: None,
            max_pressure_pa: None,
        }
    }

    fn lss(log10_kw: f64, s: f64) -> LssRetention {
        LssRetention {
            log10_kw,
            s,
            phi_min: 0.0,
            phi_max: 1.0,
        }
    }

    // Expected values independently generated with
    // scripts/hplc_gradient_reference.py (Python Decimal, 60 digits,
    // composite Simpson integration and bisection; 2026-12-31).
    #[test]
    fn linear_gradient_with_dwell_matches_high_precision_reference_and_closed_form() {
        let column = column_with_t0(10.0);
        let retention = lss(3.0, 15.0);
        let program = GradientProgram::linear(0.10, 0.90, 300.0).unwrap();
        let numeric = gradient_retention_time(&column, &retention, &program, 15.0).unwrap();
        let closed = linear_gradient_retention_time_closed_form(
            &column, &retention, 0.10, 0.90, 300.0, 15.0,
        )
        .unwrap();
        let reference = 61.463_718_838_690_87;
        assert!(
            (numeric.retention_time_s - reference).abs() < 1.0e-5,
            "numeric tR {} vs Decimal reference {reference}",
            numeric.retention_time_s
        );
        assert!(
            (closed.retention_time_s - reference).abs() < 1.0e-8,
            "closed tR {} vs reference {reference}",
            closed.retention_time_s
        );
        assert!(
            (numeric.retention_time_s - closed.retention_time_s).abs() < 1.0e-5,
            "numeric {} vs closed {}",
            numeric.retention_time_s,
            closed.retention_time_s
        );
        assert!(numeric.integral_residual < 1.0e-8);
        assert!(numeric.iterations > 0);
    }

    #[test]
    fn linear_gradient_without_dwell_matches_reference() {
        let column = column_with_t0(10.0);
        let retention = lss(3.0, 15.0);
        let program = GradientProgram::linear(0.10, 0.90, 300.0).unwrap();
        let numeric = gradient_retention_time(&column, &retention, &program, 0.0).unwrap();
        let closed =
            linear_gradient_retention_time_closed_form(&column, &retention, 0.10, 0.90, 300.0, 0.0)
                .unwrap();
        let reference = 46.973_411_951_419_2;
        assert!((numeric.retention_time_s - reference).abs() < 1.0e-5);
        assert!((closed.retention_time_s - reference).abs() < 1.0e-8);
    }

    #[test]
    fn analyte_eluting_before_dwell_uses_isocratic_branch() {
        let column = column_with_t0(10.0);
        let retention = lss(2.0, 15.0);
        let program = GradientProgram::linear(0.10, 0.90, 300.0).unwrap();
        let numeric = gradient_retention_time(&column, &retention, &program, 100.0).unwrap();
        let closed = linear_gradient_retention_time_closed_form(
            &column, &retention, 0.10, 0.90, 300.0, 100.0,
        )
        .unwrap();
        let k0 = retention.retention_factor(0.10).unwrap();
        let expected = 10.0 * (1.0 + k0);
        assert!((numeric.retention_time_s - expected).abs() < 1.0e-9);
        assert!((closed.retention_time_s - expected).abs() < 1.0e-12);
        assert!((expected - 41.622_776_601_683_79).abs() < 1.0e-8);
        assert!(numeric.iterations == 0);
    }

    #[test]
    fn second_linear_gradient_case_matches_reference() {
        let column = column_with_t0(8.0);
        let retention = lss(2.6, 12.0);
        let program = GradientProgram::linear(0.20, 0.70, 240.0).unwrap();
        let numeric = gradient_retention_time(&column, &retention, &program, 5.0).unwrap();
        let closed =
            linear_gradient_retention_time_closed_form(&column, &retention, 0.20, 0.70, 240.0, 5.0)
                .unwrap();
        let reference = 19.359_178_436_312_867;
        assert!((numeric.retention_time_s - reference).abs() < 1.0e-5);
        assert!((closed.retention_time_s - reference).abs() < 1.0e-8);
    }

    #[test]
    fn out_of_range_gradient_and_invalid_program_are_rejected() {
        let column = column_with_t0(10.0);
        let retention = LssRetention {
            log10_kw: 3.0,
            s: 15.0,
            phi_min: 0.1,
            phi_max: 0.8,
        };
        let program = GradientProgram::linear(0.1, 0.9, 300.0).unwrap();
        assert!(matches!(
            gradient_retention_time(&column, &retention, &program, 0.0),
            Err(HplcError::OutOfRange(_))
        ));
        let invalid = GradientProgram {
            segments: vec![
                GradientSegment {
                    duration_s: 10.0,
                    start_phi: 0.1,
                    end_phi: 0.2,
                },
                GradientSegment {
                    duration_s: 10.0,
                    start_phi: 0.3,
                    end_phi: 0.4,
                },
            ],
        };
        assert!(invalid.validate().is_err());
    }
}
