//! Shared eframe application wrapper.

use eframe::egui;
use sim_view::DamaLabShell;

/// Application icon for desktop windows and the Android activity window.
///
/// Raw 256x256 straight-alpha RGBA generated from `DamaLab.png` by
/// `scripts/generate-icons.py`.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub(crate) fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../assets/damalab-256.rgba").to_vec(),
        width: 256,
        height: 256,
    }
}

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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::app_icon;

    #[test]
    fn app_icon_matches_declared_dimensions() {
        let icon = app_icon();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
    }
}
