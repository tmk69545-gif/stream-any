#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod builtin_player;
mod cs3_bridge;
mod icons;
mod images;
mod memory;
mod models;
mod player;
mod providers;
mod repos;
mod storage;
mod stream_proxy;
mod subtitles;
mod theme;
mod worker;
mod yuv_gl;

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

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "product_sans_regular".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/productsans_regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "product_sans_medium".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/productsans_medium.ttf")).into(),
    );
    fonts.font_data.insert(
        "product_sans_bold".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/productsans_bold.ttf")).into(),
    );
    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        prop.insert(0, "product_sans_regular".to_owned());
    }
    fonts.families.insert(
        egui::FontFamily::Name("medium".into()),
        vec!["product_sans_medium".to_owned(), "product_sans_regular".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("bold".into()),
        vec!["product_sans_bold".to_owned(), "product_sans_regular".to_owned()],
    );
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Stream Any")
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([700.0, 520.0]);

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
        Box::new(|cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(app::StreamAnyApp::new(cc)))
        }),
    )
}
