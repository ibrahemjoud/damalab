//! Gesture-only Virtual Lab HPLC bench (Milestone H6).
//!
//! No sliders or numeric input fields are used. Taps choose method cards,
//! challenge cards and sample loading; holding the run control advances the
//! live chromatogram. All numerical outcomes come from the HPLC engine.
//! The example method values are a synthetic teaching fixture, explicitly not
//! scientific data.

use egui::{Color32, Pos2, RichText, Sense, Stroke, Ui, pos2, vec2};
use sim_core::analytical::hplc::{
    BaselineNoise, Column, EfficiencyModel, IsocraticAnalyte, IsocraticRun, LssRetention,
    PeakShape, measure_peak, plate_selectivity_resolution, simulate_isocratic,
    simulation_disclaimer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HplcChallenge {
    Separation,
    Tailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailingFix {
    None,
    Tubing,
    Dilute,
    Column,
}

const PHASES: [(&str, f64, &str); 3] = [
    ("20% organic", 0.20, "may exceed 10 min"),
    ("50% organic", 0.50, "synthetic teaching starting point"),
    ("80% organic", 0.80, "fast but may co-elute"),
];

#[derive(Debug, Clone)]
struct RunOutcome {
    time_s: Vec<f64>,
    signal: Vec<f64>,
    peak_retention_s: Vec<f64>,
    min_resolution: Option<f64>,
    max_retention_s: f64,
    max_tailing: Option<f64>,
    passed: bool,
    message: String,
}

/// Interactive Virtual Lab HPLC bench state.
pub struct HplcLabState {
    challenge: HplcChallenge,
    phase_index: usize,
    sample_loaded: bool,
    tailing_fix: TailingFix,
    outcome: Option<RunOutcome>,
    progress: f32,
    completed: bool,
    science_view: bool,
    status: Option<String>,
    cosmetic_animation_phase: f32,
}

impl Default for HplcLabState {
    fn default() -> Self {
        Self::new()
    }
}

impl HplcLabState {
    /// Create a fresh HPLC bench state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            challenge: HplcChallenge::Separation,
            phase_index: 1,
            sample_loaded: false,
            tailing_fix: TailingFix::None,
            outcome: None,
            progress: 0.0,
            completed: false,
            science_view: false,
            status: None,
            cosmetic_animation_phase: 0.0,
        }
    }

    fn synthetic_column() -> Column {
        let area = std::f64::consts::PI * 0.0023_f64.powi(2);
        let flow = area * 0.1 * 0.65 / 10.0; // t0 = 10 s synthetic fixture
        Column {
            id: "synthetic-hplc-teaching-column".to_owned(),
            length_m: 0.1,
            internal_diameter_m: 0.0046,
            particle_diameter_m: 5.0e-6,
            porosity_total: 0.65,
            external_porosity: 0.40,
            flow_m3_per_s: flow,
            temperature_k: 298.15,
            efficiency: EfficiencyModel::PlateCount { n: 1000.0 },
            valid_temperature_range_k: Some((288.15, 308.15)),
            max_pressure_pa: Some(40_000_000.0),
        }
    }

    fn synthetic_analytes() -> Vec<IsocraticAnalyte> {
        [3.5, 3.7, 3.9]
            .iter()
            .enumerate()
            .map(|(index, log10_kw)| IsocraticAnalyte {
                id: format!("synthetic-{}", index + 1),
                retention: LssRetention {
                    log10_kw: *log10_kw,
                    s: 5.0,
                    phi_min: 0.1,
                    phi_max: 0.9,
                },
                injected_amount_mol: 1.0e-9,
                response_factor_area_per_mol: 1.0e8,
                shape: PeakShape::Gaussian,
                extra_column_variance_s2: 0.0,
                overload_limit_mol: Some(5.0e-9),
            })
            .collect()
    }

    fn base_run(phi: f64, duration_s: f64) -> IsocraticRun {
        IsocraticRun {
            mobile_phase_organic_fraction: phi,
            run_time_s: duration_s,
            sampling_interval_s: 0.5,
            viscosity_pa_s: None,
            imperfections: BaselineNoise {
                baseline_offset: 0.0,
                drift_per_s: 0.0,
                noise_sigma: 0.0,
                seed: 1,
            },
            accuracy_basis: sim_core::AccuracyLabel::Estimated,
        }
    }

    fn separation_outcome(&self) -> Result<RunOutcome, String> {
        let column = Self::synthetic_column();
        let analytes = Self::synthetic_analytes();
        let phi = PHASES[self.phase_index].1;
        let mut ks = Vec::new();
        for analyte in &analytes {
            ks.push(
                analyte
                    .retention
                    .retention_factor(phi)
                    .map_err(|error| error.to_string())?,
            );
        }
        let t0 = column.hold_up_time_s().map_err(|error| error.to_string())?;
        let max_retention_s = ks.iter().map(|k| t0 * (1.0 + k)).fold(0.0_f64, f64::max);
        let duration_s = (max_retention_s + 60.0).clamp(120.0, 1500.0);
        let run = Self::base_run(phi, duration_s);
        let chromatogram =
            simulate_isocratic(&column, &analytes, &run).map_err(|error| error.to_string())?;
        let mut min_resolution: Option<f64> = None;
        for pair in chromatogram.peaks.windows(2) {
            let rs = plate_selectivity_resolution(
                column.plate_number().map_err(|error| error.to_string())?,
                pair[0].retention_factor,
                pair[1].retention_factor,
            )
            .map_err(|error| error.to_string())?;
            min_resolution = Some(min_resolution.map_or(rs, |current| current.min(rs)));
        }
        let rs_value = min_resolution.unwrap_or(0.0);
        let passed = rs_value >= 1.5 && max_retention_s <= 600.0;
        let message = if passed {
            format!(
                "Pass: minimum Rs {rs_value:.2} >= 1.5 and last retention {max_retention_s:.1} s <= 600 s."
            )
        } else if rs_value < 1.5 {
            format!(
                "Not yet: minimum Rs {rs_value:.2} < 1.5 (last retention {max_retention_s:.1} s)."
            )
        } else {
            format!(
                "Not yet: last retention {max_retention_s:.1} s exceeds 600 s (minimum Rs {rs_value:.2})."
            )
        };
        Ok(RunOutcome {
            time_s: chromatogram.time_s,
            signal: chromatogram.signal,
            peak_retention_s: chromatogram
                .peaks
                .iter()
                .map(|peak| peak.retention_time_s)
                .collect(),
            min_resolution,
            max_retention_s,
            max_tailing: None,
            passed,
            message,
        })
    }

    fn tailing_outcome(&self) -> Result<RunOutcome, String> {
        let column = Self::synthetic_column();
        let phi = 0.50;
        // Tailing is caused by extra-column mixing; only the tubing fix
        // physically removes the exponential contribution.
        let tau_s = match self.tailing_fix {
            TailingFix::Tubing => 0.2,
            TailingFix::None | TailingFix::Dilute | TailingFix::Column => 5.0,
        };
        let extra_variance = match self.tailing_fix {
            TailingFix::Tubing => 0.0,
            _ => 4.0,
        };
        let analyte = IsocraticAnalyte {
            id: "synthetic-tailing-peak".to_owned(),
            retention: LssRetention {
                log10_kw: 3.0,
                s: 5.0,
                phi_min: 0.1,
                phi_max: 0.9,
            },
            injected_amount_mol: 1.0e-9,
            response_factor_area_per_mol: 1.0e8,
            shape: PeakShape::Emg { tau_s },
            extra_column_variance_s2: extra_variance,
            overload_limit_mol: Some(5.0e-9),
        };
        let run = Self::base_run(phi, 300.0);
        let chromatogram =
            simulate_isocratic(&column, &[analyte], &run).map_err(|error| error.to_string())?;
        let measurement = measure_peak(&chromatogram.time_s, &chromatogram.signal, 0.0, 300.0)
            .map_err(|error| error.to_string())?;
        let passed = measurement.tailing_factor <= 1.2;
        let message = if passed {
            format!(
                "Pass: tailing factor {:.2} after replacing the tubing; extra-column mixing removed.",
                measurement.tailing_factor
            )
        } else if self.tailing_fix == TailingFix::None {
            format!(
                "Not yet: tailing factor {:.2}. Try a physical fix and run again.",
                measurement.tailing_factor
            )
        } else {
            format!(
                "Not fixed: tailing factor {:.2}. The selected action does not remove extra-column mixing.",
                measurement.tailing_factor
            )
        };
        Ok(RunOutcome {
            time_s: chromatogram.time_s,
            signal: chromatogram.signal,
            peak_retention_s: chromatogram
                .peaks
                .iter()
                .map(|peak| peak.retention_time_s)
                .collect(),
            min_resolution: None,
            max_retention_s: chromatogram.peaks[0].retention_time_s,
            max_tailing: Some(measurement.tailing_factor),
            passed,
            message,
        })
    }

    fn recompute_outcome(&mut self) {
        let result = match self.challenge {
            HplcChallenge::Separation => self.separation_outcome(),
            HplcChallenge::Tailing => self.tailing_outcome(),
        };
        match result {
            Ok(outcome) => {
                self.status = Some(outcome.message.clone());
                self.outcome = Some(outcome);
                self.progress = 0.0;
                self.completed = false;
            }
            Err(error) => {
                self.outcome = None;
                self.status = Some(format!("Engine error: {error}"));
            }
        }
    }

    /// Headless helper used by unit tests and deterministic state checks.
    pub fn prepare_and_complete_run(&mut self) {
        self.sample_loaded = true;
        self.recompute_outcome();
        self.progress = 1.0;
        self.completed = true;
    }

    /// Select the HPLC challenge, clearing the current run.
    pub fn select_challenge(&mut self, challenge: HplcChallenge) {
        self.challenge = challenge;
        self.outcome = None;
        self.completed = false;
        self.progress = 0.0;
        self.status = None;
    }

    /// Select a mobile-phase card by index (0..=2).
    pub fn select_phase(&mut self, index: usize) {
        if index < PHASES.len() {
            self.phase_index = index;
            self.outcome = None;
            self.completed = false;
            self.progress = 0.0;
        }
    }

    /// Apply a physical troubleshooting action to the tailing challenge.
    pub fn apply_tailing_fix(&mut self, fix: TailingFix) {
        self.tailing_fix = fix;
        self.outcome = None;
        self.completed = false;
        self.progress = 0.0;
    }

    /// Current run completion/pass state for headless tests.
    #[must_use]
    pub fn outcome_summary(&self) -> Option<(bool, Option<f64>, f64, Option<f64>)> {
        self.outcome.as_ref().map(|outcome| {
            (
                outcome.passed,
                outcome.min_resolution,
                outcome.max_retention_s,
                outcome.max_tailing,
            )
        })
    }

    /// Draw the gesture-only HPLC bench. Returns true when the user tapped
    /// "Back to Virtual Lab".
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let mut exit = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading("HPLC Virtual Bench");
            ui.label(
                RichText::new("simulated model of a typical method; not a prediction of a specific real column")
                    .small(),
            );
            if ui.button("Back to Virtual Lab").clicked() {
                exit = true;
            }
            if ui
                .button(if self.science_view {
                    "Hide science view"
                } else {
                    "Science view"
                })
                .clicked()
            {
                self.science_view = !self.science_view;
            }
            ui.label(RichText::new("Estimated").strong());
        });
        ui.label(
            "Synthetic teaching fixture values — not scientific data. No sliders or numeric fields: tap cards, tap sample, hold Run.",
        );
        if self.science_view {
            self.show_science_view(ui);
            return exit;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Challenge:").strong());
            if ui
                .selectable_label(
                    self.challenge == HplcChallenge::Separation,
                    "Separate 3 in <10 min",
                )
                .clicked()
            {
                self.select_challenge(HplcChallenge::Separation);
            }
            if ui
                .selectable_label(
                    self.challenge == HplcChallenge::Tailing,
                    "Find cause of tailing",
                )
                .clicked()
            {
                self.select_challenge(HplcChallenge::Tailing);
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mobile phase bottle cards (tap):").strong());
            for (index, (label, _phi, note)) in PHASES.iter().enumerate() {
                if ui
                    .selectable_label(self.phase_index == index, format!("{label} — {note}"))
                    .clicked()
                {
                    self.select_phase(index);
                }
            }
        });
        if self.challenge == HplcChallenge::Tailing {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Troubleshooting action (tap):").strong());
                for (fix, label) in [
                    (TailingFix::Tubing, "Replace tubing"),
                    (TailingFix::Dilute, "Dilute sample"),
                    (TailingFix::Column, "Replace column"),
                ] {
                    if ui
                        .selectable_label(self.tailing_fix == fix, label)
                        .clicked()
                    {
                        self.apply_tailing_fix(fix);
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.sample_loaded, "Load sample vial (tap)")
                .clicked()
            {
                self.sample_loaded = true;
                self.status =
                    Some("Sample vial loaded into injector. Hold Run to start.".to_owned());
            }
            let (rect, response) =
                ui.allocate_exact_size(vec2(150.0, 34.0), Sense::click_and_drag());
            let held = response.is_pointer_button_down_on();
            let painter = ui.painter_at(rect);
            painter.rect_filled(
                rect,
                egui::CornerRadius::same(5),
                if held {
                    Color32::from_rgb(70, 150, 120)
                } else {
                    Color32::from_rgb(45, 80, 100)
                },
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "HOLD TO RUN",
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
            if held && self.sample_loaded && self.outcome.is_none() {
                self.recompute_outcome();
            }
            if held
                && self.sample_loaded
                && let Some(outcome) = &self.outcome
            {
                let dt = ui.input(|input| input.stable_dt).min(0.1);
                let step =
                    dt * 0.8 / (outcome.time_s.last().copied().unwrap_or(1.0) / 300.0 + 0.2) as f32;
                self.progress = (self.progress + step).min(1.0);
                if self.progress >= 1.0 && !self.completed {
                    self.completed = true;
                    self.status = Some(outcome.message.clone());
                }
                ui.ctx().request_repaint();
            }
            if held && !self.sample_loaded {
                self.status = Some("Tap 'Load sample vial' first.".to_owned());
            }
            if let Some(outcome) = &self.outcome {
                ui.label(format!("Run progress: {:.0}%", self.progress * 100.0));
                if self.completed {
                    ui.colored_label(
                        if outcome.passed {
                            Color32::from_rgb(100, 220, 140)
                        } else {
                            Color32::from_rgb(240, 180, 100)
                        },
                        &outcome.message,
                    );
                }
            } else {
                ui.small("Load sample, then hold Run. The chromatogram computes in the engine.");
            }
        });
        if let Some(status) = &self.status {
            ui.small(status);
        }
        ui.separator();
        self.draw_chromatogram(ui);
        if self.cosmetic_animation_phase < 1.0 {
            self.cosmetic_animation_phase += 0.01;
        }
        exit
    }

    fn draw_chromatogram(&self, ui: &mut Ui) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 240.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(6),
            Color32::from_rgb(20, 27, 36),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_rgb(60, 80, 100)),
            egui::StrokeKind::Inside,
        );
        let plot = rect.shrink2(vec2(38.0, 18.0));
        let axis = Color32::from_rgb(140, 160, 178);
        painter.text(
            pos2(rect.left() + 6.0, rect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            "Detector signal (engine) vs time (s)",
            egui::FontId::proportional(10.0),
            axis,
        );
        let Some(outcome) = &self.outcome else {
            painter.text(
                plot.center(),
                egui::Align2::CENTER_CENTER,
                "Load sample and hold Run",
                egui::FontId::proportional(13.0),
                axis,
            );
            return;
        };
        let t_max = outcome.time_s.last().copied().unwrap_or(1.0).max(1.0);
        let y_min = outcome
            .signal
            .iter()
            .copied()
            .fold(0.0_f64, f64::min)
            .min(0.0);
        let y_max = outcome
            .signal
            .iter()
            .copied()
            .fold(0.0_f64, f64::max)
            .max(y_min + 1.0e-12);
        let visible = ((self.progress.clamp(0.0, 1.0) * outcome.time_s.len() as f32).ceil()
            as usize)
            .clamp(1, outcome.time_s.len());
        let to_screen = |t: f64, y: f64| -> Pos2 {
            let x = plot.left() + (t / t_max).clamp(0.0, 1.0) as f32 * plot.width();
            let y_norm = ((y - y_min) / (y_max - y_min)).clamp(0.0, 1.0) as f32;
            pos2(x, plot.bottom() - y_norm * plot.height())
        };
        let points: Vec<Pos2> = (0..visible)
            .map(|index| to_screen(outcome.time_s[index], outcome.signal[index]))
            .collect();
        if points.len() >= 2 {
            painter.add(egui::Shape::line(
                points,
                Stroke::new(2.0, Color32::from_rgb(120, 210, 190)),
            ));
        }
        for (index, retention) in outcome.peak_retention_s.iter().enumerate() {
            let x = plot.left() + (*retention / t_max).clamp(0.0, 1.0) as f32 * plot.width();
            painter.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, Color32::from_rgb(180, 150, 90)),
            );
            painter.text(
                pos2(x + 2.0, plot.top() + 4.0 + index as f32 * 12.0),
                egui::Align2::LEFT_TOP,
                format!("P{} {:.1}s", index + 1, retention),
                egui::FontId::monospace(9.0),
                Color32::from_rgb(230, 200, 130),
            );
        }
        painter.text(
            pos2(plot.left(), plot.bottom() + 4.0),
            egui::Align2::LEFT_TOP,
            "0 s",
            egui::FontId::monospace(9.0),
            axis,
        );
        painter.text(
            pos2(plot.right(), plot.bottom() + 4.0),
            egui::Align2::RIGHT_TOP,
            format!("{t_max:.0} s"),
            egui::FontId::monospace(9.0),
            axis,
        );
        if let Some(rs) = outcome.min_resolution {
            painter.text(
                pos2(plot.right(), plot.top() + 4.0),
                egui::Align2::RIGHT_TOP,
                format!("min Rs {rs:.2}"),
                egui::FontId::monospace(10.0),
                axis,
            );
        }
        if let Some(tailing) = outcome.max_tailing {
            painter.text(
                pos2(plot.right(), plot.top() + 18.0),
                egui::Align2::RIGHT_TOP,
                format!("tailing {tailing:.2}"),
                egui::FontId::monospace(10.0),
                axis,
            );
        }
    }

    fn show_science_view(&self, ui: &mut Ui) {
        ui.label(RichText::new("Science view — parameters, sources and assumptions").strong());
        ui.small(simulation_disclaimer());
        ui.small("All numerical parameter values below are a synthetic teaching fixture (not scientific data); computed outputs come from sim-core HPLC models.");
        ui.small("Column: synthetic 100 mm x 4.6 mm, 5 um particles, total porosity 0.65, external porosity 0.40, flow set for t0 = 10 s, N = 1000 (synthetic fixture).");
        ui.small("Mobile-phase cards: organic fractions 0.20, 0.50, 0.80 (synthetic fixture).");
        ui.small("Separation analytes: log10 kw = 3.5, 3.7, 3.9; S = 5.0; Gaussian peaks; phi validity 0.1..=0.9 (synthetic fixture).");
        ui.small("Tailing analyte: log10 kw = 3.0, S = 5.0; EMG tau 5 s for the unfixed extra-column mixing case, 0.2 s after tubing replacement; extra-column variance 4 s^2 vs 0 (synthetic fixture).");
        ui.small("Models: LSS retention, t0=V0/F, plate/selectivity Rs, Gaussian/EMG peaks, seeded baseline/noise infrastructure, detector UV Beer-Lambert module available.");
        ui.small("Accuracy: all displayed results are Estimated, never Measured. No regulatory compliance claim is made.");
        ui.separator();
        ui.label(RichText::new("Cosmetic-only elements").strong());
        ui.small("Panel colours, card styling, chromatogram grid/line colours, peak-label positioning, the cosmetic animation phase field, and the drawing of static plot axes are presentation only. They are not used in any scientific calculation.");
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn separation_challenge_passes_at_middle_mobile_phase_and_fails_fast_or_slow() {
        let mut state = HplcLabState::new();
        state.select_challenge(HplcChallenge::Separation);
        state.select_phase(1);
        state.prepare_and_complete_run();
        let (passed, rs, max_t, _) = state.outcome_summary().unwrap();
        assert!(passed, "status {:?}", state.status);
        assert!(rs.unwrap() >= 1.5);
        assert!(max_t <= 600.0);

        state.select_phase(2);
        state.prepare_and_complete_run();
        let (passed, rs, max_t, _) = state.outcome_summary().unwrap();
        assert!(!passed);
        assert!(rs.unwrap() < 1.5 || max_t > 600.0);

        state.select_phase(0);
        state.prepare_and_complete_run();
        let (passed, rs, max_t, _) = state.outcome_summary().unwrap();
        assert!(!passed);
        assert!(rs.unwrap() < 1.5 || max_t > 600.0);
    }

    #[test]
    fn hplc_bench_renders_headlessly_with_science_view() {
        let mut state = HplcLabState::new();
        state.prepare_and_complete_run();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();
        state.science_view = true;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn tailing_challenge_requires_tubing_fix() {
        let mut state = HplcLabState::new();
        state.select_challenge(HplcChallenge::Tailing);
        state.prepare_and_complete_run();
        let (passed, _, _, tailing) = state.outcome_summary().unwrap();
        assert!(!passed);
        assert!(tailing.unwrap() > 1.2);

        state.apply_tailing_fix(TailingFix::Dilute);
        state.prepare_and_complete_run();
        let (passed, _, _, tailing) = state.outcome_summary().unwrap();
        assert!(!passed);
        assert!(tailing.unwrap() > 1.2);

        state.apply_tailing_fix(TailingFix::Tubing);
        state.prepare_and_complete_run();
        let (passed, _, _, tailing) = state.outcome_summary().unwrap();
        assert!(passed, "status {:?}", state.status);
        assert!(tailing.unwrap() <= 1.2);
    }
}
