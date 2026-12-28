//! 2D bench and graph widgets for DamaLab.
//!
//! M0 contains only the shell view. The bench, effects, panels, and
//! accuracy inspector arrive in M6.

use std::sync::Arc;

use egui::{CentralPanel, FontData, FontDefinitions, FontFamily, RichText, Ui};

/// Install DamaLab's bundled font (DejaVu Sans, Bitstream Vera/DejaVu licence).
///
/// egui's bundled default fonts are disabled so the dependency tree only
/// contains code under GPL-3.0-compatible licences.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "DejaVuSans".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/DejaVuSans.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Proportional, vec!["DejaVuSans".to_owned()]);
    fonts
        .families
        .insert(FontFamily::Monospace, vec!["DejaVuSans".to_owned()]);
    ctx.set_fonts(fonts);
}

/// Placeholder application shell shown by every platform build.
#[derive(Debug, Default)]
pub struct DamaLabShell;

impl DamaLabShell {
    /// Create the shell.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Draw the shell inside the eframe root UI.
    pub fn show(&mut self, ui: &mut Ui) {
        CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(96.0);
                ui.heading(RichText::new("DamaLab").strong().size(40.0));
                ui.add_space(12.0);
                ui.label("Offline chemistry lab simulator");
                ui.add_space(24.0);
                ui.label(RichText::new("M0 shell — no reactions or data loaded").weak());
            });
        });
    }
}
