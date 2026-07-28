mod fonts;
mod settings;
mod ui;
mod viewer;

use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("slam-viewer"),
        ..Default::default()
    };

    eframe::run_native(
        "slam-viewer",
        options,
        Box::new(|cc| Ok(Box::new(viewer::SlamViewerApp::new(cc)))),
    )
}
