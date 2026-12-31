//! Peak measurement/integration helpers for generated chromatograms.

use crate::analytical::chromatography::plate_number_half_height;

use super::HplcError;

/// Measured peak figures derived only from a generated/observed time series.
#[derive(Debug, Clone, PartialEq)]
pub struct PeakMeasurement {
    /// Peak apex time in seconds.
    pub retention_time_s: f64,
    /// Peak height above the local linear baseline.
    pub height: f64,
    /// Full width at half height in seconds.
    pub half_height_width_s: f64,
    /// Full width at 5% height in seconds.
    pub five_percent_width_s: f64,
    /// Distance from 5% front edge to apex in seconds.
    pub front_width_s: f64,
    /// USP tailing factor `W_0.05 / (2 f)`.
    pub tailing_factor: f64,
    /// Apparent plate number `5.54 * (tR / w_half)^2`.
    pub plate_number: f64,
}

fn finite(value: f64, label: &str) -> Result<(), HplcError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(HplcError::InvalidInput(format!("{label} must be finite")))
    }
}

fn interpolate_crossing(t0: f64, t1: f64, y0: f64, y1: f64, threshold: f64) -> Option<f64> {
    if (y1 - y0).abs() <= f64::EPSILON {
        return None;
    }
    let fraction = (threshold - y0) / (y1 - y0);
    Some(t0 + fraction * (t1 - t0))
}

fn left_crossing(time: &[f64], y: &[f64], apex: usize, edge: usize, threshold: f64) -> Option<f64> {
    if apex <= edge {
        return Some(time[edge]);
    }
    for index in (edge..apex).rev() {
        if y[index] < threshold && y[index + 1] >= threshold {
            return interpolate_crossing(
                time[index],
                time[index + 1],
                y[index],
                y[index + 1],
                threshold,
            );
        }
    }
    if y[edge] < threshold {
        Some(time[edge])
    } else {
        None
    }
}

fn right_crossing(
    time: &[f64],
    y: &[f64],
    apex: usize,
    edge: usize,
    threshold: f64,
) -> Option<f64> {
    if apex >= edge {
        return Some(time[edge]);
    }
    for index in (apex + 1)..=edge {
        if y[index] < threshold && y[index - 1] >= threshold {
            return interpolate_crossing(
                time[index - 1],
                time[index],
                y[index - 1],
                y[index],
                threshold,
            );
        }
    }
    if y[edge] < threshold {
        Some(time[edge])
    } else {
        None
    }
}

/// Integrate a time series between two times with the trapezoid rule.
pub fn integrate_trapezoid(
    time_s: &[f64],
    signal: &[f64],
    start_s: f64,
    end_s: f64,
) -> Result<f64, HplcError> {
    if time_s.len() != signal.len() || time_s.len() < 2 {
        return Err(HplcError::InvalidInput(
            "time and signal arrays must have the same length >= 2".to_owned(),
        ));
    }
    finite(start_s, "start_s")?;
    finite(end_s, "end_s")?;
    if end_s <= start_s {
        return Err(HplcError::InvalidInput(
            "integration end_s must exceed start_s".to_owned(),
        ));
    }
    let mut area = 0.0;
    for (times, values) in time_s.windows(2).zip(signal.windows(2)) {
        let [t0, t1] = times else { continue };
        let [y0, y1] = values else { continue };
        if !t0.is_finite() || !t1.is_finite() || !y0.is_finite() || !y1.is_finite() {
            return Err(HplcError::InvalidInput(
                "time/signal values must be finite".to_owned(),
            ));
        }
        let left = t0.max(start_s);
        let right = t1.min(end_s);
        if right <= left {
            continue;
        }
        let fraction0 = (left - t0) / (t1 - t0);
        let fraction1 = (right - t0) / (t1 - t0);
        let yl = y0 + fraction0 * (y1 - y0);
        let yr = y0 + fraction1 * (y1 - y0);
        area += 0.5 * (yl + yr) * (right - left);
    }
    Ok(area)
}

/// Measure one isolated peak within a time window using its local linear
/// baseline and width thresholds.
pub fn measure_peak(
    time_s: &[f64],
    signal: &[f64],
    window_start_s: f64,
    window_end_s: f64,
) -> Result<PeakMeasurement, HplcError> {
    if time_s.len() != signal.len() || time_s.len() < 5 {
        return Err(HplcError::InvalidInput(
            "time and signal arrays must have the same length >= 5".to_owned(),
        ));
    }
    finite(window_start_s, "window_start_s")?;
    finite(window_end_s, "window_end_s")?;
    if window_end_s <= window_start_s {
        return Err(HplcError::InvalidInput(
            "peak measurement window must be positive".to_owned(),
        ));
    }
    let start = time_s
        .iter()
        .position(|t| *t >= window_start_s)
        .ok_or_else(|| HplcError::InvalidInput("window start outside time grid".to_owned()))?;
    let end = time_s
        .iter()
        .rposition(|t| *t <= window_end_s)
        .ok_or_else(|| HplcError::InvalidInput("window end outside time grid".to_owned()))?;
    if end <= start + 2 {
        return Err(HplcError::InvalidInput(
            "peak measurement window is too narrow".to_owned(),
        ));
    }
    let y_start = signal[start];
    let y_end = signal[end];
    let t_start = time_s[start];
    let t_end = time_s[end];
    let span = t_end - t_start;
    if span <= 0.0 {
        return Err(HplcError::InvalidInput(
            "degenerate measurement window".to_owned(),
        ));
    }
    let mut baseline_corrected = Vec::with_capacity(end - start + 1);
    for (index, value) in signal.iter().enumerate().take(end + 1).skip(start) {
        let baseline = y_start + (y_end - y_start) * (time_s[index] - t_start) / span;
        baseline_corrected.push(value - baseline);
    }
    let mut apex_offset = 0usize;
    let mut height = f64::NEG_INFINITY;
    for (offset, value) in baseline_corrected.iter().enumerate() {
        if *value > height {
            height = *value;
            apex_offset = offset;
        }
    }
    if height <= 0.0 || !height.is_finite() {
        return Err(HplcError::Solver(
            "no positive peak found in measurement window".to_owned(),
        ));
    }
    let time_slice = &time_s[start..=end];
    let apex_index = start + apex_offset;
    let t_apex = time_s[apex_index];
    let last_index = baseline_corrected.len() - 1;
    let half = left_crossing(
        time_slice,
        &baseline_corrected,
        apex_offset,
        0,
        height * 0.5,
    )
    .ok_or_else(|| HplcError::Solver("peak half-height left crossing not found".to_owned()))?;
    let half_right = right_crossing(
        time_slice,
        &baseline_corrected,
        apex_offset,
        last_index,
        height * 0.5,
    )
    .ok_or_else(|| HplcError::Solver("peak half-height right crossing not found".to_owned()))?;
    let five_left = left_crossing(
        time_slice,
        &baseline_corrected,
        apex_offset,
        0,
        height * 0.05,
    )
    .ok_or_else(|| HplcError::Solver("peak 5% left crossing not found".to_owned()))?;
    let five_right = right_crossing(
        time_slice,
        &baseline_corrected,
        apex_offset,
        last_index,
        height * 0.05,
    )
    .ok_or_else(|| HplcError::Solver("peak 5% right crossing not found".to_owned()))?;
    let half_height_width_s = half_right - half;
    let five_percent_width_s = five_right - five_left;
    let front_width_s = t_apex - five_left;
    if half_height_width_s <= 0.0 || front_width_s <= 0.0 {
        return Err(HplcError::Solver(
            "peak width calculation produced non-positive width".to_owned(),
        ));
    }
    let tailing_factor = five_percent_width_s / (2.0 * front_width_s);
    let plate_number =
        plate_number_half_height(t_apex, half_height_width_s).map_err(HplcError::from)?;
    Ok(PeakMeasurement {
        retention_time_s: t_apex,
        height,
        half_height_width_s,
        five_percent_width_s,
        front_width_s,
        tailing_factor,
        plate_number,
    })
}

/// Integrate a peak with a straight baseline/drop line joining the signal
/// values at the window endpoints.
pub fn integrate_with_linear_baseline(
    time_s: &[f64],
    signal: &[f64],
    start_s: f64,
    end_s: f64,
) -> Result<f64, HplcError> {
    if time_s.len() != signal.len() || time_s.len() < 2 {
        return Err(HplcError::InvalidInput(
            "time and signal arrays must have the same length >= 2".to_owned(),
        ));
    }
    finite(start_s, "start_s")?;
    finite(end_s, "end_s")?;
    if end_s <= start_s {
        return Err(HplcError::InvalidInput(
            "baseline integration end_s must exceed start_s".to_owned(),
        ));
    }
    let left_index = time_s
        .iter()
        .position(|time| *time >= start_s)
        .ok_or_else(|| HplcError::InvalidInput("start outside time grid".to_owned()))?;
    let right_index = time_s
        .iter()
        .rposition(|time| *time <= end_s)
        .ok_or_else(|| HplcError::InvalidInput("end outside time grid".to_owned()))?;
    if right_index <= left_index + 1 {
        return Err(HplcError::InvalidInput(
            "baseline integration window is too narrow".to_owned(),
        ));
    }
    let t_left = time_s[left_index];
    let t_right = time_s[right_index];
    let y_left = signal[left_index];
    let y_right = signal[right_index];
    if !t_left.is_finite()
        || !t_right.is_finite()
        || !y_left.is_finite()
        || !y_right.is_finite()
        || t_right <= t_left
    {
        return Err(HplcError::InvalidInput(
            "invalid baseline endpoints".to_owned(),
        ));
    }
    let baseline =
        |time: f64| -> f64 { y_left + (y_right - y_left) * (time - t_left) / (t_right - t_left) };
    let mut area = 0.0;
    for index in left_index..right_index {
        let t0 = time_s[index];
        let t1 = time_s[index + 1];
        if t0 < start_s || t1 > end_s {
            return Err(HplcError::InvalidInput(
                "integration window must align to time-grid points for drop-line baseline"
                    .to_owned(),
            ));
        }
        let y0 = signal[index] - baseline(t0);
        let y1 = signal[index + 1] - baseline(t1);
        if !y0.is_finite() || !y1.is_finite() {
            return Err(HplcError::InvalidInput(
                "baseline-corrected signal is not finite".to_owned(),
            ));
        }
        area += 0.5 * (y0 + y1) * (t1 - t0);
    }
    Ok(area)
}

/// Resolution from half-height widths: `1.18 (tR2 - tR1) / (w_h1 + w_h2)`.
#[must_use]
pub fn resolution_half_height(first: &PeakMeasurement, second: &PeakMeasurement) -> f64 {
    1.18 * (second.retention_time_s - first.retention_time_s).abs()
        / (first.half_height_width_s + second.half_height_width_s)
}
