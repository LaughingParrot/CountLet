#![windows_subsystem = "windows"]

#[macro_use]
mod win;

mod ai;
mod announcer;
mod app;
mod browsers;
mod extension;
mod face;
mod diag;
mod glance;
mod gray;
mod lists;
mod page_question;
mod pages;
mod parts;
#[cfg(test)]
mod fields;
#[cfg(test)]
mod looks;
#[cfg(test)]
mod pictures;
mod reminders;
mod rest;
#[cfg(test)]
#[path = "../../scratch.rs"]
mod scratch;
mod signal;
mod timing;
mod tracking;
mod updates;
mod usage;
mod vitals;
mod widget;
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

/// Without a usable folder, for example an empty one, files must not land wherever CountLet was started.
fn countlet_folder(base: Option<PathBuf>) -> PathBuf {
    base.filter(|f| f.is_absolute()).unwrap_or_else(std::env::temp_dir).join("CountLet")
}

/// Libraries that Windows loads later on also come only from its own folder, not from beside CountLet.
fn trust_only_windows() {
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS};
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS) };
}

fn main() {
    trust_only_windows();
    win::com::keep();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if countlet_core::browser::is_call(&args) {
        note_crashes_beside();
        // The extension sees by itself that the link is gone.
        if let Err(e) = win::link::relay(|ask| ai::for_chat(&settings_path(), &usage_path(), ask)) {
            diag::failed(Problem::LinkRelay, e.code().0);
        }
        return;
    }
    if args.first().is_some_and(|a| a == "--mcp") {
        note_crashes_beside();
        ai::serve(&settings_path(), &usage_path());
        return;
    }
    if args.first().is_some_and(|a| a == win::crash::TELL) {
        let next = "When you open it again, you can review and send a crash report.";
        return win::shell::report_failure("CountLet closed unexpectedly.", next);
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
    if let Some(job) = face::Job::of(&args) {
        let code = choose_drawing().map_or(face::ORDINARY, |()| job.run());
        std::process::exit(code);
    }
    if !win::single::claim() {
        return;
    }
    let last = diag::start(&log_folder());
    report_crashes();
    if let Err(e) = run(last) {
        diag::failed(Problem::Start, 0);
        win::shell::report_failure("CountLet couldn't start.", &e.to_string());
    }
    diag::end();
}

/// Without this, a fault would make the widget vanish without a word.
fn report_crashes() {
    win::crash::tell_user();
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |fault| {
        usual(fault);
        win::crash::give_up(fault);
    }));
}

/// The processes that talk to a browser or an AI app have no window to say anything in.
fn note_crashes_beside() {
    diag::start_beside(&log_folder());
    std::panic::set_hook(Box::new(win::crash::give_up));
}

fn choose_drawing() -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(win::window::attributes)
        .select()
}

fn run(last: Option<Crash>) -> Result<(), Box<dyn std::error::Error>> {
    choose_drawing()?;
    let app = App::new(settings_path(), usage_path())?;
    app.start(last)?;
    let result = slint::run_event_loop_until_quit();
    app.end();
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_never_depend_on_the_current_folder() {
        assert_eq!(settings_in(Some("C:\\data".into())), PathBuf::from("C:\\data\\CountLet\\settings.json"));
        for bad in [None, Some(""), Some("data"), Some("\\data")] {
            let path = settings_in(bad.map(PathBuf::from));
            assert!(path.starts_with(std::env::temp_dir()), "{bad:?} gave {path:?}");
        }
    }
}
