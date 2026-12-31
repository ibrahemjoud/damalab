//! 2D/UI widgets and data views for DamaLab.
//!
//! M6 adds the 2D Bench, effects/probes, species/history panels, accuracy
//! inspector, guided Experiments, periodic table/isotopes browser and
//! menu/settings/placeholder views while keeping the M3 Equilibrium Lab,
//! M2 Decay Lab and Data Browser.

pub mod bench;
pub mod browser;
pub mod decay_lab;
pub mod equilibrium_lab;
pub mod experiments;
pub mod hplc_lab;
pub mod inspector;
pub mod legacy_bench;
pub mod packs;
pub mod periodic_table;
pub mod universal;
pub mod vessel;

use std::sync::Arc;

use bench::BenchScreen;
use bench::challenge::ChallengeSet;
use bench::data::GameData;
use bench::mystery::MysterySet;
use browser::DataBrowserState;
use decay_lab::DecayLabState;
use egui::{CentralPanel, FontData, FontDefinitions, FontFamily, Panel, RichText, Ui};
use equilibrium_lab::EquilibriumLabState;
use experiments::ExperimentsAction;
use legacy_bench::BenchState;
use packs::{IAEA_PACK_KEY, M6_LAB_PACK_KEY, embedded_pack, load_embedded_pack};
use periodic_table::PeriodicTableState;
use sim_data::DataPack;
use universal::{UniversalAction, UniversalLabState};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    UniversalLab,
    Bench,
    Challenges,
    Notebook,
    Mystery,
    LegacyBench,
    EquilibriumLab,
    DecayLab,
    Experiments,
    PeriodicTable,
    DataBrowser,
    Settings,
    AddOns,
    View3d,
}

/// DamaLab application view shown by every platform build.
#[derive(Debug)]
pub struct DamaLabShell {
    tab: Tab,
    universal: UniversalLabState,
    bench: BenchScreen,
    legacy_bench: BenchState,
    equilibrium: EquilibriumLabState,
    decay: DecayLabState,
    experiments_effects_enabled: bool,
    periodic_table: PeriodicTableState,
    browser: DataBrowserState,
    challenge_set: Option<ChallengeSet>,
    challenge_error: Option<String>,
    challenge_screen: Option<BenchScreen>,
    mystery_set: Option<MysterySet>,
    mystery_error: Option<String>,
    mystery_screen: Option<BenchScreen>,
}

fn load_pack(key: &str, label: &str) -> Result<Arc<DataPack>, String> {
    let descriptor =
        embedded_pack(key).ok_or_else(|| format!("embedded {label} pack `{key}` not found"))?;
    load_embedded_pack(descriptor)
        .map(Arc::new)
        .map_err(|error| format!("embedded {label} pack `{key}` failed to load: {error}"))
}

impl DamaLabShell {
    /// Create the view and load the embedded packs needed by the bench and labs.
    #[must_use]
    pub fn new() -> Self {
        Self::new_with_render_state(None)
    }

    /// Create the view and, when eframe provides a wgpu render state, install
    /// the custom scene painter for the direct-manipulation bench.
    #[must_use]
    pub fn new_with_render_state(render_state: Option<&egui_wgpu::RenderState>) -> Self {
        if let Some(render_state) = render_state {
            BenchScreen::install_renderer(render_state);
        }
        let (iaea_pack, iaea_error) = match load_pack(IAEA_PACK_KEY, "IAEA ground-state") {
            Ok(pack) => (Some(pack), None),
            Err(error) => (None, Some(error)),
        };
        let universal = UniversalLabState::new();
        let (lab_pack, lab_error) = match universal.default_auto_pack() {
            Some(pack) => (Some(Arc::new(pack)), None),
            None => match load_pack(M6_LAB_PACK_KEY, "M6 full-lab") {
                Ok(pack) => (Some(pack), None),
                Err(error) => (None, Some(error)),
            },
        };
        let (eq_pack, eq_error) = match lab_pack.as_ref() {
            Some(pack) => (Some(pack.clone()), None),
            None => (None, lab_error.clone()),
        };
        let game_data = GameData::load_embedded();
        let (challenge_set, challenge_error) = match game_data
            .as_ref()
            .map_err(Clone::clone)
            .and_then(ChallengeSet::load_embedded)
        {
            Ok(set) => (Some(set), None),
            Err(error) => (None, Some(format!("challenges unavailable: {error}"))),
        };
        let (mystery_set, mystery_error) = match game_data
            .as_ref()
            .map_err(Clone::clone)
            .and_then(MysterySet::load_embedded)
        {
            Ok(set) => (Some(set), None),
            Err(error) => (None, Some(format!("mysteries unavailable: {error}"))),
        };
        Self {
            tab: Tab::UniversalLab,
            universal,
            bench: BenchScreen::new(),
            legacy_bench: BenchState::new(lab_pack, lab_error),
            equilibrium: EquilibriumLabState::new(eq_pack, eq_error),
            decay: DecayLabState::new(iaea_pack.clone(), iaea_error.clone()),
            experiments_effects_enabled: true,
            periodic_table: PeriodicTableState::new(iaea_pack.clone(), iaea_error),
            browser: DataBrowserState::new(iaea_pack),
            challenge_set,
            challenge_error,
            challenge_screen: None,
            mystery_set,
            mystery_error,
            mystery_screen: None,
        }
    }

    /// Draw the application inside the eframe root UI.
    pub fn show(&mut self, ui: &mut Ui) {
        Panel::top("damalab_top_bar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("DamaLab").strong());
                ui.separator();
                let primary = [
                    (Tab::UniversalLab, "Universal Lab"),
                    (Tab::Bench, "Virtual Lab"),
                    (Tab::Challenges, "Challenges"),
                    (Tab::Mystery, "Mystery"),
                    (Tab::Experiments, "Experiments"),
                ];
                for (tab, label) in primary {
                    if ui
                        .selectable_label(self.tab == tab, RichText::new(label))
                        .clicked()
                    {
                        self.tab = tab;
                    }
                }
                let secondary = [
                    (Tab::Notebook, "Notebook"),
                    (Tab::EquilibriumLab, "Equilibrium"),
                    (Tab::DecayLab, "Decay"),
                    (Tab::PeriodicTable, "Periodic table"),
                    (Tab::DataBrowser, "Data Browser"),
                    (Tab::AddOns, "Add-ons"),
                    (Tab::Settings, "Settings"),
                    (Tab::View3d, "3D (later)"),
                ];
                let secondary_active = secondary.iter().find(|(tab, _)| *tab == self.tab);
                let menu_label = secondary_active
                    .map_or_else(|| "More ▾".to_owned(), |(_, label)| format!("{label} ▾"));
                ui.menu_button(RichText::new(menu_label).strong(), |ui| {
                    ui.set_min_width(170.0);
                    ui.small("Reference & setup");
                    ui.separator();
                    for (tab, label) in secondary {
                        if ui
                            .selectable_label(self.tab == tab, RichText::new(label))
                            .clicked()
                        {
                            self.tab = tab;
                            ui.close();
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("offline");
                });
            });
        });
        CentralPanel::default().show(ui, |ui| {
            if self.tab == Tab::Bench {
                self.bench.show(ui);
                return;
            }
            if self.tab == Tab::Notebook {
                if let Some(screen) = self.challenge_screen.as_mut() {
                    screen.show_notebook(ui);
                } else if let Some(screen) = self.mystery_screen.as_mut() {
                    screen.show_notebook(ui);
                } else {
                    self.bench.show_notebook(ui);
                }
                return;
            }
            if self.tab == Tab::Challenges && self.challenge_screen.is_some() {
                let mut leave = false;
                ui.horizontal(|ui| {
                    if ui.button("← All challenges").clicked() {
                        leave = true;
                    }
                    ui.small("Challenge mode: only listed reagents and tools are usable.");
                });
                if leave {
                    self.challenge_screen = None;
                    return;
                }
                if let Some(screen) = self.challenge_screen.as_mut() {
                    screen.show(ui);
                }
                return;
            }
            if self.tab == Tab::Mystery && self.mystery_screen.is_some() {
                let mut leave = false;
                ui.horizontal(|ui| {
                    if ui.button("← All mysteries").clicked() {
                        leave = true;
                    }
                    ui.small("Mystery mode: identify the hidden solution using engine tests.");
                });
                if leave {
                    self.mystery_screen = None;
                    return;
                }
                if let Some(screen) = self.mystery_screen.as_mut() {
                    screen.show(ui);
                }
                return;
            }
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            egui::ScrollArea::vertical()
                .id_salt(("damalab_tab_scroll", self.tab))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match self.tab {
                        Tab::UniversalLab => {
                            if let Some(action) = self.universal.show(ui) {
                                match action {
                                    UniversalAction::LoadAqueous(pack) => {
                                        self.legacy_bench.set_pack(Arc::new(pack));
                                        self.tab = Tab::LegacyBench;
                                    }
                                }
                            }
                        }
                        Tab::Bench => {}
                        Tab::Challenges => self.show_challenge_list(ui),
                        Tab::Notebook => {}
                        Tab::Mystery => self.show_mystery_list(ui),
                        Tab::LegacyBench => self.legacy_bench.show(ui),
                        Tab::EquilibriumLab => self.equilibrium.show(ui),
                        Tab::DecayLab => self.decay.show(ui),
                        Tab::Experiments => {
                            if let Some(action) = experiments::show_experiments(ui) {
                                match action {
                                    ExperimentsAction::LoadBench(experiment) => {
                                        self.legacy_bench.load_example(experiment, true);
                                        self.tab = Tab::LegacyBench;
                                    }
                                    ExperimentsAction::OpenDecayLab => {
                                        self.tab = Tab::DecayLab;
                                    }
                                }
                            }
                        }
                        Tab::PeriodicTable => self.periodic_table.show(ui),
                        Tab::DataBrowser => self.browser.show(ui),
                        Tab::Settings => {
                            experiments::show_settings(ui, &mut self.experiments_effects_enabled);
                            self.legacy_bench
                                .set_effects_enabled(self.experiments_effects_enabled);
                        }
                        Tab::AddOns => experiments::show_addons(ui),
                        Tab::View3d => experiments::show_3d_view(ui),
                    }
                    ui.add_space(24.0);
                });
        });
    }

    fn show_challenge_list(&mut self, ui: &mut Ui) {
        ui.heading("Challenges");
        ui.small("Each challenge fixes the initial vessel and restricts reagents/tools. Scores compare real solver states to targets; 1–3 stars use explicit game thresholds. Equilibrium state. Reaction timing: Unknown.");
        if let Some(error) = &self.challenge_error {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 100), error);
            return;
        }
        let Some(set) = self.challenge_set.clone() else {
            ui.label("No challenges available.");
            return;
        };
        let data = GameData::load_embedded().ok();
        ui.separator();
        for def in &set.challenges {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&def.title).strong().size(17.0));
                    ui.add(egui::Label::new(&def.brief).wrap());
                    if let Some(data) = &data {
                        let bottles: Vec<&str> = def.available_bottles.iter().filter_map(|id| data.bottle(id)).map(|b| b.label.as_str()).collect();
                        ui.small(format!("Available bottles: {}", if bottles.is_empty() { "none".to_owned() } else { bottles.join(", ") }));
                    }
                    ui.small(format!("Available tools: {}", if def.available_tools.is_empty() { "none".to_owned() } else { def.available_tools.join(", ") }));
                    ui.small(format!("Initial vessel: {} · {:.0} mL; initial reagents: {}", def.vessel, def.initial_fill_ml, if def.initial_reagents.is_empty() { "none".to_owned() } else { def.initial_reagents.iter().map(|r| format!("{:.6} mol {}", r.moles, r.formula)).collect::<Vec<_>>().join(", ") }));
                    ui.small("Targets, tolerances and star tiers are Scripted game rules scored from engine results.");
                    if ui.button("Start challenge").clicked() {
                        self.challenge_screen = Some(BenchScreen::new_challenge(def));
                    }
                });
            ui.add_space(8.0);
        }
    }

    fn show_mystery_list(&mut self, ui: &mut Ui) {
        ui.heading("Mystery mode");
        ui.small("A hidden colourless solution is loaded into the vessel. Use only tests the engine can run — pH readings, added reagents, precipitates, gas pressure and colour — to identify it. The friendly bench does not reveal the hidden composition; Science view unlocks after a correct identification.");
        if let Some(error) = &self.mystery_error {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 100), error);
            return;
        }
        let Some(set) = self.mystery_set.clone() else {
            ui.label("No mystery cases available.");
            return;
        };
        ui.separator();
        for case in &set.cases {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&case.title).strong().size(17.0));
                    ui.add(egui::Label::new(&case.brief).wrap());
                    ui.small(format!("Test reagents are restricted to the listed bottles/tools; every observation comes from the solver. Candidates: {}.", set.candidates.iter().map(|c| c.label.as_str()).collect::<Vec<_>>().join("; ")));
                    if ui.button("Start mystery").clicked() {
                        self.mystery_screen = Some(BenchScreen::new_mystery(case, &set.candidates));
                    }
                });
            ui.add_space(8.0);
        }
    }
}

impl Default for DamaLabShell {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn shell_loads_default_bench_and_renders_all_views_headlessly() {
        let mut shell = DamaLabShell::new();
        assert_eq!(shell.tab, Tab::UniversalLab);
        assert!(shell.legacy_bench.snapshot().is_some());
        assert!(shell.legacy_bench.snapshot().unwrap().ph().is_some());
        let tabs = [
            Tab::UniversalLab,
            Tab::Bench,
            Tab::Challenges,
            Tab::Notebook,
            Tab::Mystery,
            Tab::EquilibriumLab,
            Tab::DecayLab,
            Tab::Experiments,
            Tab::PeriodicTable,
            Tab::DataBrowser,
            Tab::Settings,
            Tab::AddOns,
            Tab::View3d,
        ];
        for tab in tabs {
            shell.tab = tab;
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| shell.show(ui));
            output.textures_delta.clear();
        }
    }
}
