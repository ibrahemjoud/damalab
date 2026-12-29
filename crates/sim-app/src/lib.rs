//! Android native library entry point for DamaLab.
//!
//! The desktop and web binaries live in `main.rs`; this library exists so
//! `cargo apk` can build the Android `cdylib`.

#[cfg(target_os = "android")]
mod app;

/// Android NativeActivity entry point.
///
/// The `no_mangle` export requires `unsafe_code` to be allowed for this one
/// function; the rest of the workspace forbids unsafe code.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let options = eframe::NativeOptions {
        android_app: Some(app),
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("org.damalab.app")
            .with_icon(app::app_icon()),
        ..Default::default()
    };
    if let Err(error) = eframe::run_native(
        "DamaLab",
        options,
        Box::new(|cc| Ok(Box::new(app::DamaLabApp::new(cc)))),
    ) {
        eprintln!("DamaLab failed to start: {error}");
    }
}
