#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod flags;
mod icons;
mod mascot;
mod platform;
mod storage;
mod theme;
mod ui;

use app::FloweryApp;
use core::logger::AppLogger;
use core::models::AppPaths;
use platform::single_instance::SingleInstanceGuard;

const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_window.rgba");

fn main() -> eframe::Result<()> {
    let _guard = SingleInstanceGuard::acquire("Global\\FloweryXray_SingleInstance");
    if _guard.already_running {
        return Ok(());
    }

    let paths = AppPaths::resolve();
    let logger = AppLogger::new(paths.log_dir.clone());

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to create tokio runtime");
    let handle = rt.handle().clone();

    let icon = egui::IconData {
        rgba: WINDOW_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };

    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let viewport = egui::ViewportBuilder::default()
        .with_title("FloweryXray")
        .with_inner_size([1040.0, 680.0])
        .with_min_inner_size([880.0, 580.0])
        .with_transparent(true)
        .with_visible(!start_minimized)
        .with_icon(icon);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "FloweryXray",
        options,
        Box::new(move |cc| Ok(Box::new(FloweryApp::new(cc, handle, paths, logger)))),
    )
}
