#![windows_subsystem = "windows"]

mod app;
mod dialogs;
mod win;
slint::include_modules!();

use app::App;
use std::path::PathBuf;

fn settings_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("Countlet").join("settings.json")
}

fn main() {
    if !win::single::claim() {
        return;
    }
    if let Err(e) = run() {
        win::window::report_failure(&e.to_string());
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(win::window::attributes)
        .select()?;

    let app = App::new(settings_path())?;
    app.show()?;
    app.show_tray()?;
    win::startup::repair();
    slint::run_event_loop_until_quit()?;
    app.save_now();
    Ok(())
}
