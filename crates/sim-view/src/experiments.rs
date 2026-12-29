//! Guided experiment cards and simple menu views (M6).

use egui::{Color32, RichText, Ui};

use crate::legacy_bench::LabExample;

/// Action requested from the Experiments view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentsAction {
    /// Load a guided recipe into the same full lab and switch to Lab/Bench.
    LoadBench(LabExample),
    /// Switch to the Decay Lab.
    OpenDecayLab,
}

/// Draw the Experiments view and return a requested action, if any.
#[must_use]
pub fn show_experiments(ui: &mut Ui) -> Option<ExperimentsAction> {
    ui.heading("Experiments");
    ui.label("Guided experiments using embedded, validated data packs. All numeric results are calculated by the offline solvers; illustrative visual effects are schematic.");
    let mut action = None;
    ui.separator();
    for experiment in LabExample::ALL {
        ui.group(|ui| {
            ui.label(RichText::new(experiment.label()).strong().size(16.0));
            ui.label(experiment.description());
            ui.small("Data pack: damalab-m6-lab-aqueous-davies-25c (combined full lab) | conditions: 298.15 K, 1 bar | timing: Unknown (equilibrium state only; heat estimates labelled estimated)");
            if ui.button("Load recipe in full lab").clicked() {
                action = Some(ExperimentsAction::LoadBench(experiment));
            }
        });
        ui.add_space(4.0);
    }
    ui.group(|ui| {
        ui.label(RichText::new("Co-60 half-life (decay)").strong().size(16.0));
        ui.label("Run one Co-60 half-life in the M2 Bateman Decay Lab using the embedded IAEA ground-state snapshot.");
        ui.small("Data pack: IAEA LiveChart ground_states (2023-10-18) | time is simulated by the decay solver");
        if ui.button("Open Decay Lab").clicked() {
            action = Some(ExperimentsAction::OpenDecayLab);
        }
    });
    action
}

/// Draw simple Settings view.
pub fn show_settings(ui: &mut Ui, effects_enabled: &mut bool) {
    ui.heading("Settings");
    ui.label("Session display settings for the offline DamaLab application.");
    ui.separator();
    ui.checkbox(
        effects_enabled,
        "Enable illustrative bench effects and animation",
    );
    ui.small("Illustrative effects only affect schematic colours, particles, bubbles and glow. They never alter computed scientific values.");
    ui.separator();
    ui.small("Reference conditions for the curated equilibrium data: 298.15 K and 1 bar.");
    ui.small("M3/M4 equilibrium data are restricted to 298.15 K; M4 heat figures are labelled estimated.");
}

/// Draw Add-ons placeholder view (M7).
pub fn show_addons(ui: &mut Ui) {
    ui.heading("Add-ons");
    ui.label("Add-ons and data packs are planned for milestone M7.");
    ui.small("No add-ons are loaded in this build. The current application runs entirely from embedded validated packs with no network access.");
}

/// Draw the 3D view placeholder.
pub fn show_3d_view(ui: &mut Ui) {
    ui.heading("3D view");
    ui.colored_label(
        Color32::from_rgb(220, 160, 60),
        "3D view is marked coming later.",
    );
    ui.label("Version one focuses on a 2D bench, species tables, history graphs and the accuracy inspector. No 3D scene renderer is included in M6.");
}
