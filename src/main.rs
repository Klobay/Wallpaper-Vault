#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod dither;
mod model;
mod platform;
mod show;
mod store;
mod ui;

use eframe::egui::{IconData, ViewportBuilder};

fn main() {
    if !platform::claim_single_instance() {
        return;
    }
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Wallpaper Vault")
            .set_description(e)
            .show();
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let hidden = std::env::args().any(|a| a == "--hidden");
    let root = store::Store::default_root();
    let store = store::Store::open(root.clone()).map_err(|e| format!("Could not open the library in {}: {e}", root.display()))?;
    let core = core::Core::start(store, platform::backend);

    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).map_err(|e| e.to_string())?.to_rgba8();
    let (width, height) = icon.dimensions();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Wallpaper Vault")
            .with_app_id("wallpaper-vault")
            .with_icon(IconData { rgba: icon.into_raw(), width, height })
            .with_decorations(false)
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size(ui::MIN_SIZE),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Wallpaper Vault", options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, core, hidden)))))
        .map_err(|e| format!("Could not open the window: {e}"))
}
