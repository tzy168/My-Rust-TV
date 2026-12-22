#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod binance;
mod chart_widget;
mod drawing;
mod model;
mod transform;

use app::MyRustTvApp;
use egui::{FontData, FontDefinitions, FontFamily, Visuals};

fn setup_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(24, 28, 39);
    visuals.window_fill = egui::Color32::from_rgb(30, 34, 45);
    ctx.set_visuals(visuals);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title("My-Rust-TV — Binance 合约本地看盘"),
        ..Default::default()
    };

    eframe::run_native(
        "My-Rust-TV",
        options,
        Box::new(|cc| {
            setup_fonts_and_style(&cc.egui_ctx);
            Ok(Box::new(MyRustTvApp::new()))
        }),
    )
}
