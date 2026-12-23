#![windows_subsystem = "windows"]

mod ai;
mod app;
mod away;
mod diag;
mod dialogs;
mod help_page;
#[cfg(test)]
mod pictures;
mod rings;
mod rules_page;
mod snap;
mod usage;
mod usage_page;
mod win;
slint::include_modules!();

use app::App;
use countlet_core::{feedback::Crash, health::Problem};
use std::path::PathBuf;

/// Something failed that the user has not been told about. The interface asks for it when it is ready.
fn hub_news() {
    win::hub::tell(win::hub::News::Failure);
}

fn settings_path() -> PathBuf {
    settings_in(std::env::var_os("APPDATA").map(PathBuf::from))
}

/// Beside the user's other data that stays on this computer and is not copied to others.
fn usage_path() -> PathBuf {
    countlet_folder(std::env::var_os("LOCALAPPDATA").map(PathBuf::from)).join("usage.db")
}

fn log_folder() -> PathBuf {
    usage_path().with_file_name("Logs")
}

fn settings_in(folder: Option<PathBuf>) -> PathBuf {
    countlet_folder(folder).join("settings.json")
}

/// Without a usable folder, for example an empty one, files must not land wherever Countlet was started.
fn countlet_folder(base: Option<PathBuf>) -> PathBuf {
    base.filter(|f| f.is_absolute()).unwrap_or_else(std::env::temp_dir).join("Countlet")
}

/// Libraries that Windows loads later on also come only from its own folder, not from beside Countlet.
fn trust_only_windows() {
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS};
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS) };
}

fn main() {
    trust_only_windows();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if countlet_core::browser::is_call(&args) {
        note_crashes_beside();
        // The extension sees by itself that the link is gone.
        if let Err(e) = win::link::relay() {
            diag::failed(Problem::LinkRelay, e.code().0);
        }
        return;
    }
    if args.first().is_some_and(|a| a == "--mcp") {
        note_crashes_beside();
        ai::serve(&settings_path(), &usage_path());
        return;
    }
    // For the installer.
    let browser = usage_path().with_file_name("Browser");
    match args.first().map(String::as_str) {
        Some("--quit") => {
            win::leave::end_others(&browser);
            return diag::was_ended(&log_folder());
        }
        Some("--uninstall") => return win::leave::clean_up(&browser),
        _ => {}
    }
    if !win::single::claim() {
        return;
    }
    let last = diag::start(&log_folder());
    report_crashes();
    if let Err(e) = run(last) {
        diag::failed(Problem::Start, 0);
        win::window::report_failure("Countlet couldn't start.", &e.to_string());
    }
    diag::end();
}

/// Without this, a fault would make the widget vanish without a word.
fn report_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |fault| {
        usual(fault);
        win::crash::panicked(fault);
        // On its own thread, so that no more of Countlet's code runs while the message is open.
        let shown = std::thread::Builder::new()
            .spawn(|| win::window::report_failure("Countlet closed unexpectedly.", "When you open it again, you can review and send a crash report."));
        if let Ok(t) = shown {
            let _ = t.join();
        }
    }));
}

/// The processes that talk to a browser or an AI app have no window to say anything in.
fn note_crashes_beside() {
    diag::start_beside(&log_folder());
    std::panic::set_hook(Box::new(win::crash::panicked));
}

fn run(last: Option<Crash>) -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(win::window::attributes)
        .select()?;

    let app = App::new(settings_path(), usage_path())?;
    app.show()?;
    app.show_tray()?;
    app.start_usage();
    win::startup::repair();
    app.greet(last);
    slint::run_event_loop_until_quit()?;
    app.end_usage();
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
