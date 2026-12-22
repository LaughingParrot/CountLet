#![windows_subsystem = "windows"]

mod app;
mod win;
slint::include_modules!();

use app::App;
use std::path::PathBuf;

fn settings_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("Countlet").join("settings.json")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(win::window::attributes)
        .select()?;

    let app = App::new(settings_path())?;
    let news = std::rc::Rc::downgrade(&app);
    win::hub::start(move |n| {
        if let Some(app) = news.upgrade() {
            app.news(n);
        }
    })?;
    app.show()?;
    let args: Vec<String> = std::env::args().collect();
    if let Some(n) = args.iter().position(|a| a == "--demo").and_then(|i| args.get(i + 1)?.parse().ok()) {
        app.demo(n);
    }
    slint::run_event_loop_until_quit()?;
    app.save_now();
    Ok(())
}
