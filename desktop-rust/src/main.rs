#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod images;
mod memory;
mod models;
mod player;
mod providers;
mod repos;
mod storage;
mod theme;
mod worker;

use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon-linux.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Stream Any")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([720.0, 500.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Stream Any",
        options,
        Box::new(|cc| Ok(Box::new(app::StreamAnyApp::new(cc)))),
    )
}
