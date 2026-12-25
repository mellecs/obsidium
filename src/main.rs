use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let root = std::env::args_os().nth(1).map(PathBuf::from);
    if let Some(r) = root.as_ref().filter(|r| !r.is_dir()) {
        eprintln!("Usage: obsidium [FOLDER]\nNot a folder: {}", r.display());
        std::process::exit(2);
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Obsidium")
            .with_app_id("obsidium")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/obsidium.png")).unwrap_or_default())
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native("obsidium", opts, Box::new(|cc| Ok(Box::new(obsidium::ui::app::App::new(&cc.egui_ctx, root, true)))))
}
