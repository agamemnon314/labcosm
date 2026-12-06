#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use sim_app::app::PdLabApp;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut smoke_dir: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--smoke-screenshot"
            && let Some(dir) = args.next()
        {
            smoke_dir = Some(PathBuf::from(dir));
        }
    }
    if let Some(dir) = &smoke_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PD Lab World — 生物医药研发实验室仿真")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "PD Lab World",
        options,
        Box::new(move |cc| Ok(Box::new(PdLabApp::new(cc, smoke_dir, None)))),
    )
}
