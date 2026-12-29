#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

// When compiling natively:
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([640.0, 480.0])
            .with_app_id("org.damalab.app")
            .with_icon(app::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "DamaLab",
        native_options,
        Box::new(|cc| Ok(Box::new(app::DamaLabApp::new(cc)))),
    )
}

// When compiling to web using Trunk:
#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    let web_options = eframe::WebOptions::default();

    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(canvas) = document
            .get_element_by_id("the_canvas_id")
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            if let Some(loading_text) = document.get_element_by_id("loading_text") {
                loading_text.set_text_content(Some("Canvas element not found."));
            }
            return;
        };

        let result = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|cc| Ok(Box::new(app::DamaLabApp::new(cc)))),
            )
            .await;

        if let Some(loading_text) = document.get_element_by_id("loading_text") {
            match result {
                Ok(()) => {
                    loading_text.remove();
                }
                Err(error) => {
                    loading_text
                        .set_text_content(Some(&format!("DamaLab failed to start: {error:?}")));
                }
            }
        }
    });
}
