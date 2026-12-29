//! Shared eframe application wrapper.

use eframe::egui;
use sim_view::DamaLabShell;

/// eframe application wrapping the DamaLab shell view.
#[derive(Debug)]
pub struct DamaLabApp {
    shell: DamaLabShell,
}

impl DamaLabApp {
    /// Create the application from an eframe creation context.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        sim_view::install_fonts(&cc.egui_ctx);
        Self {
            shell: DamaLabShell::new_with_render_state(cc.wgpu_render_state.as_ref()),
        }
    }
}

impl eframe::App for DamaLabApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}
