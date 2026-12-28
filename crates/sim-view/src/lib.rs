//! 2D/UI widgets and data views for DamaLab.
//!
//! The application currently provides the M3 Equilibrium Lab, M2 Decay Lab
//! and a Data Browser for the embedded generated packs. Future milestones add
//! the 2D bench, panels, and accuracy inspector.

pub mod browser;
pub mod decay_lab;
pub mod equilibrium_lab;
pub mod packs;

use std::sync::Arc;

use browser::DataBrowserState;
use decay_lab::DecayLabState;
use egui::{CentralPanel, FontData, FontDefinitions, FontFamily, Panel, RichText, Ui};
use equilibrium_lab::EquilibriumLabState;
use packs::{EQUILIBRIUM_PACK_KEY, IAEA_PACK_KEY, embedded_pack, load_embedded_pack};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    EquilibriumLab,
    DecayLab,
    DataBrowser,
}

/// DamaLab application view shown by every platform build.
#[derive(Debug)]
pub struct DamaLabShell {
    tab: Tab,
    equilibrium: EquilibriumLabState,
    decay: DecayLabState,
    browser: DataBrowserState,
}

impl DamaLabShell {
    /// Create the view and load the embedded equilibrium and IAEA packs.
    #[must_use]
    pub fn new() -> Self {
        let (pack, error) = match embedded_pack(IAEA_PACK_KEY).map(load_embedded_pack) {
            Some(Ok(pack)) => (Some(Arc::new(pack)), None),
            Some(Err(error)) => (None, Some(error)),
            None => (
                None,
                Some("embedded IAEA ground-state pack not found".to_owned()),
            ),
        };
        let (equilibrium_pack, equilibrium_error) =
            match embedded_pack(EQUILIBRIUM_PACK_KEY).map(load_embedded_pack) {
                Some(Ok(pack)) => (Some(Arc::new(pack)), None),
                Some(Err(error)) => (None, Some(error)),
                None => (
                    None,
                    Some("embedded curated equilibrium pack not found".to_owned()),
                ),
            };
        Self {
            tab: Tab::EquilibriumLab,
            equilibrium: EquilibriumLabState::new(equilibrium_pack, equilibrium_error),
            decay: DecayLabState::new(pack.clone(), error),
            browser: DataBrowserState::new(pack),
        }
    }

    /// Draw the application inside the eframe root UI.
    pub fn show(&mut self, ui: &mut Ui) {
        Panel::top("damalab_top_bar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("DamaLab").strong());
                ui.separator();
                if ui
                    .selectable_label(self.tab == Tab::EquilibriumLab, "Equilibrium Lab")
                    .clicked()
                {
                    self.tab = Tab::EquilibriumLab;
                }
                if ui
                    .selectable_label(self.tab == Tab::DecayLab, "Decay Lab")
                    .clicked()
                {
                    self.tab = Tab::DecayLab;
                }
                if ui
                    .selectable_label(self.tab == Tab::DataBrowser, "Data Browser")
                    .clicked()
                {
                    self.tab = Tab::DataBrowser;
                }
                ui.separator();
                ui.small("offline data + M3 equilibrium + M2 decay");
            });
        });
        CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::EquilibriumLab => self.equilibrium.show(ui),
            Tab::DecayLab => self.decay.show(ui),
            Tab::DataBrowser => self.browser.show(ui),
        });
    }
}

impl Default for DamaLabShell {
    fn default() -> Self {
        Self::new()
    }
}
