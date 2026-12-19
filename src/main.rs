#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(dead_code)]

mod app;
mod charts;
mod control;
mod counters;
mod desktop;
mod export;
mod logs;
mod metrics;
mod process_icons;
mod system;
mod theme;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(desktop::app_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1080.0, 720.0])
            .with_position(egui::Pos2::new(40.0, 40.0))
            .with_decorations(true)
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "SSD Write Monitor",
        options,
        Box::new(|cc| {
            theme::apply_theme(&cc.egui_ctx);
            let desktop = desktop::Desktop::new(cc)?;
            Ok(Box::new(app::DiskWriteApp::new(desktop)))
        }),
    )
}
