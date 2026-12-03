#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! `dev-forge-gui` — Native Desktop Graphical Orchestrator (`egui` / `eframe`).

mod app;
mod i18n;
mod state;
mod theme;

use app::{load_window_icon, ForgeGuiApp};
use eframe::egui;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        eprintln!("dev-forge-gui 1.0.0");
        return;
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        eprintln!(
            "dev-forge-gui 1.0.0 — Universal offline multi-language build forge GUI\n\n\
             Options:\n  \
               --reset-config   Reset GUI preferences in ~/.dev-forge/config.toml\n  \
               -V, --version    Show version\n  \
               -h, --help       Show help"
        );
        return;
    }

    let reset_cfg = args.iter().any(|a| a == "--reset-config");
    let screenshot_dir = args
        .windows(2)
        .find(|w| w[0] == "--dump-screenshots")
        .map(|w| PathBuf::from(&w[1]));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("dev-forge")
        .with_inner_size([1060.0, 680.0])
        .with_min_inner_size([840.0, 520.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "dev-forge",
        options,
        Box::new(move |cc| Ok(Box::new(ForgeGuiApp::new(cc, reset_cfg, screenshot_dir)))),
    ) {
        eprintln!("[dev-forge-gui : ERROR] {err}");
        std::process::exit(1);
    }
}
