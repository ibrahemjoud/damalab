//! Accuracy inspector panel for computed bench values.

use egui::{Color32, RichText, Ui};

/// One inspectable computed value and its justification metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectorEntry {
    /// Human-readable quantity name.
    pub title: String,
    /// Displayed value with unit.
    pub value: String,
    /// Accuracy label (`measured`, `calculated`, `estimated`, `scripted`, `unknown`).
    pub accuracy: String,
    /// Model / calculation method.
    pub method: String,
    /// Assumptions, conventions and limitations.
    pub assumptions: String,
    /// Data sources and licences.
    pub sources: String,
    /// Non-fatal warnings or model-range notes.
    pub warnings: String,
}

/// Shared accuracy inspector state.
#[derive(Debug, Default)]
pub struct AccuracyInspector {
    selected: Option<InspectorEntry>,
}

impl AccuracyInspector {
    /// Create an empty inspector.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Show a new selected entry.
    pub fn select(&mut self, entry: InspectorEntry) {
        self.selected = Some(entry);
    }

    /// Currently selected entry, if any.
    #[must_use]
    pub fn selected(&self) -> Option<&InspectorEntry> {
        self.selected.as_ref()
    }

    /// Clear selection.
    pub fn clear(&mut self) {
        self.selected = None;
    }

    /// Draw the inspector panel.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Accuracy inspector");
        ui.small("Click a computed value on the bench to inspect its label, method, assumptions and sources.");
        ui.separator();
        let Some(entry) = &self.selected else {
            ui.label("No value selected.");
            return;
        };
        ui.add(egui::Label::new(RichText::new(&entry.title).strong()).wrap());
        ui.add(egui::Label::new(RichText::new(&entry.value).monospace().size(15.0)).wrap());
        let accuracy_color = match entry.accuracy.as_str() {
            "measured" => Color32::from_rgb(70, 170, 90),
            "calculated" => Color32::from_rgb(80, 150, 210),
            "estimated" => Color32::from_rgb(220, 160, 50),
            "scripted" => Color32::from_rgb(170, 130, 220),
            _ => Color32::from_rgb(200, 110, 90),
        };
        ui.add(
            egui::Label::new(
                RichText::new(format!("Accuracy: {}", entry.accuracy))
                    .color(accuracy_color)
                    .strong(),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        ui.strong("Method");
        ui.add(egui::Label::new(&entry.method).wrap());
        ui.strong("Assumptions / limitations");
        ui.add(egui::Label::new(&entry.assumptions).wrap());
        ui.strong("Sources");
        ui.add(egui::Label::new(&entry.sources).wrap());
        if !entry.warnings.is_empty() {
            ui.strong("Warnings / notes");
            ui.add(
                egui::Label::new(
                    RichText::new(&entry.warnings).color(Color32::from_rgb(220, 150, 40)),
                )
                .wrap(),
            );
        }
    }
}
