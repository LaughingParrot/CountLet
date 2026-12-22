#![windows_subsystem = "windows"]

mod app;
mod dialogs;
// Used by the interface from the next steps on.
#[allow(dead_code)]
mod usage;
mod win;
slint::include_modules!();

use app::App;
use std::path::PathBuf;

fn settings_path() -> PathBuf {
    settings_in(std::env::var_os("APPDATA").map(PathBuf::from))
}

/// Without a usable folder, for example an empty one, settings must not land wherever Countlet was started.
fn settings_in(folder: Option<PathBuf>) -> PathBuf {
    let base = folder.filter(|f| f.is_absolute()).unwrap_or_else(std::env::temp_dir);
    base.join("Countlet").join("settings.json")
}

fn main() {
    if !win::single::claim() {
        return;
    }
    report_crashes();
    if let Err(e) = run() {
        win::window::report_failure("Countlet could not start.", &e.to_string());
    }
}

/// Without this, a fault would make the widget vanish without a word.
fn report_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |fault| {
        usual(fault);
        let why = fault.to_string();
        // On its own thread, so that no more of Countlet's code runs while the message is open.
        let shown = std::thread::Builder::new()
            .spawn(move || win::window::report_failure("Countlet had to close. Please open it again.", &why));
        if let Ok(t) = shown {
            let _ = t.join();
        }
    }));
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
    // Nothing can be shown any more, so give a busy file a little more time.
    for _ in 0..5 {
        if app.save_now().is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_never_depend_on_the_current_folder() {
        assert_eq!(settings_in(Some("C:\\data".into())), PathBuf::from("C:\\data\\Countlet\\settings.json"));
        for bad in [None, Some(""), Some("data"), Some("\\data")] {
            let path = settings_in(bad.map(PathBuf::from));
            assert!(path.starts_with(std::env::temp_dir()), "{bad:?} gave {path:?}");
        }
    }
}
