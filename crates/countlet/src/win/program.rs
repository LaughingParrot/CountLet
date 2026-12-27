//! Which program a window belongs to: its name, when it started and when it ends.

use std::{
    collections::HashMap,
    ffi::c_void,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
};
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{APPMODEL_ERROR_NO_APPLICATION, ERROR_SUCCESS, FILETIME, HANDLE, HWND, LPARAM},
        Storage::{
            FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
            Packaging::Appx::GetApplicationUserModelId,
        },
        System::{
            Com::CoTaskMemFree,
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
            },
            Threading::{
                GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
                TerminateProcess, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowTextLengthW,
                GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, WINDOW_EX_STYLE,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            },
        },
    },
};

/// Names CountLet gives to things that are not programs of their own.
pub const DESKTOP: &str = "desktop";
/// CountLet itself. TickLet never sits in a window of its own.
pub const OURS: &str = "countlet.exe";
const UNKNOWN: &str = "unknown";
const LONGEST_NAME: usize = 80;
/// From 1601 to 1970, in milliseconds.
const EPOCH: i64 = 11_644_473_600_000;

/// Parts of Windows that cover an app for a moment.
const SHELL: [&str; 9] = [
    "StartMenuExperienceHost.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "ShellExperienceHost.exe",
    "ShellHost.exe",
    "LockApp.exe",
    "TextInputHost.exe",
    "TabTip.exe",
    "ScreenClippingHost.exe",
];

pub enum Seen {
    App(Program),
    Shell,
    Nothing,
}

pub struct Program {
    pub pid: u32,
    /// The file name only.
    pub exe: String,
    /// UTC in milliseconds, or nothing if Windows does not tell.
    pub opened: Option<i64>,
    path: Option<PathBuf>,
    handle: Option<OwnedHandle>,
}

pub fn behind(window: HWND) -> Seen {
    let Some(mut pid) = owner(window) else { return Seen::Nothing };
    let mut p = Program::open(pid);
    if p.exe.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
        // The frame around a Store app. The app itself may take a moment to appear in it.
        pid = match inner_app(window, pid) {
            Some(inner) => inner,
            None => return Seen::Nothing,
        };
        p = Program::open(pid);
    }
    if SHELL.iter().any(|s| s.eq_ignore_ascii_case(&p.exe)) {
        return Seen::Shell;
    }
    if p.exe.eq_ignore_ascii_case("explorer.exe") {
        match class(window).as_str() {
            "Progman" | "WorkerW" => p.exe = DESKTOP.into(),
            "CabinetWClass" | "ExploreWClass" | "OperationStatusWindow" | "#32770" => {}
            _ => return Seen::Shell,
        }
    }
    Seen::App(p)
}

/// The file name of its app in lower case, or nothing.
pub fn exe_of(window: HWND) -> String {
    match behind(window) {
        Seen::App(p) => p.exe.to_lowercase(),
        _ => String::new(),
    }
}

/// The same for the window in use. Of CountLet's own only the pages are an app: TickLet, notes, the quick panel and
/// the screen of a break lie above what the user does.
pub fn in_front(window: HWND) -> Seen {
    let own = owner(window) == Some(std::process::id());
    if own && !is_page(WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32)) {
        return Seen::Shell;
    }
    behind(window)
}

fn is_page(style: WINDOW_EX_STYLE) -> bool {
    (style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST)).0 == 0
}

/// Whether an app with this file has a window open.
pub fn has_window(exe: &str) -> bool {
    pretend!(|d| d.open_apps.borrow().iter().any(|e| e == exe));
    let mut found = false;
    each_window(|_| false, |_, p| found |= p.exe.eq_ignore_ascii_case(exe));
    found
}

/// The window that was used last of one of these apps.
pub fn window_of(exes: &[String]) -> Option<HWND> {
    pretend!(|d| d.open_apps.borrow().iter().any(|e| exes.contains(e)).then(|| d.others()));
    let mut found = None;
    each_window(|_| false, |h, p| {
        if exes.contains(&p.exe.to_lowercase()) {
            found.get_or_insert(h);
        }
    });
    found
}

/// Every window of an app that the user could go to, the front one first. `hidden` also lets through what Windows
/// keeps out of sight, for example on another virtual desktop.
pub fn each_window(hidden: impl Fn(HWND) -> bool, mut look: impl FnMut(HWND, Program)) {
    unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
        let look = unsafe { &mut *(look.0 as *mut &mut dyn FnMut(HWND)) };
        look(window);
        true.into()
    }
    let mut with = |window: HWND| {
        let known = unsafe {
            let tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            IsWindowVisible(window).as_bool() && !tool && GetWindowTextLengthW(window) > 0
        };
        let own = owner(window) == Some(std::process::id());
        if known && !own && (!super::bars::is_cloaked(window) || hidden(window)) {
            if let Seen::App(p) = behind(window) {
                look(window, p);
            }
        }
    };
    let mut with: &mut dyn FnMut(HWND) = &mut with;
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut with as isize)) };
}

pub fn owner(window: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// What kind of window it is, a name that its program has chosen.
pub fn class(window: HWND) -> String {
    pretend!(|d| if d.is_other(window) { d.class.get().into() } else { String::new() });
    let mut text = [0u16; 128];
    let len = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(text.get(..len.max(0) as usize).unwrap_or_default())
}

fn inner_app(frame: HWND, frame_pid: u32) -> Option<u32> {
    unsafe extern "system" fn each(child: HWND, found: LPARAM) -> BOOL {
        let found = &mut *(found.0 as *mut (u32, Option<u32>));
        found.1 = owner(child).filter(|pid| *pid != found.0);
        found.1.is_none().into()
    }
    let mut found = (frame_pid, None);
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.1
}

impl Program {
    fn open(pid: u32) -> Program {
        let handle = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid)
                .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid))
                .ok()
                .map(|h| OwnedHandle::from_raw_handle(h.0))
        };
        let path = handle.as_ref().and_then(|h| image_path(HANDLE(h.as_raw_handle())));
        let exe = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| all().remove(&pid).map(|p| p.exe))
            .filter(|n| !n.is_empty() && !n.contains(['\\', '/']))
            .unwrap_or_else(|| UNKNOWN.into());
        let opened = handle.as_ref().and_then(|h| start_time(HANDLE(h.as_raw_handle())));
        Program { pid, exe, opened, path, handle }
    }

    pub fn handle(&self) -> Option<HANDLE> {
        self.handle.as_ref().map(|h| HANDLE(h.as_raw_handle()))
    }

    pub fn is_game(&self) -> bool {
        self.path.as_deref().is_some_and(|p| super::games::is_game(p, || self.name()))
    }

    /// Names it without telling where it is.
    pub fn key(&self) -> String {
        self.path.as_deref().map_or_else(|| self.exe.to_lowercase(), |p| countlet_core::settings::app_key(&p.to_string_lossy()))
    }

    /// Ends it without asking, and waits a moment until it is gone.
    pub fn stop(&self) {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, self.pid) else { return };
            let h = OwnedHandle::from_raw_handle(h.0);
            let _ = TerminateProcess(HANDLE(h.as_raw_handle()), 0);
            WaitForSingleObject(HANDLE(h.as_raw_handle()), 2000);
        }
    }

    /// The name people know. Reads files, so it is asked for once for each program.
    /// The calling thread must have COM running, or Store apps get their file name.
    pub fn name(&self) -> String {
        given_name(&self.exe).unwrap_or_else(|| {
            let said = self.handle().and_then(store_name).or_else(|| self.path.as_deref().and_then(description));
            tidy(said, &self.exe)
        })
    }
}

/// The names that CountLet gives by itself.
fn given_name(exe: &str) -> Option<String> {
    let name = match exe.to_lowercase().as_str() {
        DESKTOP => "Desktop",
        UNKNOWN => "Unknown app",
        "explorer.exe" => "File Explorer",
        _ => return None,
    };
    Some(name.into())
}

/// The name people know of an app that need not be open.
pub fn name_of_file(exe: &str, path: &Path) -> String {
    given_name(exe).unwrap_or_else(|| tidy(description(path), exe))
}

pub fn file_name_of(path: &Path) -> Option<String> {
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn tidy(said: Option<String>, exe: &str) -> String {
    let known = said
            .map(|n| n.replace(['\\', '/'], " ").chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect())
            .map(|n: String| n.trim().to_owned())
            .filter(|n| !n.is_empty());
        known.unwrap_or_else(|| exe.rsplit_once('.').map_or(exe, |(n, _)| n).to_owned())
}

fn image_path(process: HANDLE) -> Option<PathBuf> {
    let mut text = vec![0u16; 32_768];
    let mut len = text.len() as u32;
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut len) }.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(text.get(..len as usize)?)))
}

fn start_time(process: HANDLE) -> Option<i64> {
    let [mut opened, mut a, mut b, mut c] = [FILETIME::default(); 4];
    unsafe { GetProcessTimes(process, &mut opened, &mut a, &mut b, &mut c) }.ok()?;
    let ticks = i64::from(opened.dwHighDateTime) << 32 | i64::from(opened.dwLowDateTime);
    Some(ticks / 10_000 - EPOCH)
}

/// The name in the Start menu, for apps that came from the Store or with Windows.
fn store_name(process: HANDLE) -> Option<String> {
    let mut text = [0u16; 512];
    let mut len = text.len() as u32;
    let found = unsafe { GetApplicationUserModelId(process, &mut len, Some(PWSTR(text.as_mut_ptr()))) };
    if found == APPMODEL_ERROR_NO_APPLICATION || found != ERROR_SUCCESS {
        return None;
    }
    let id = String::from_utf16_lossy(text.get(..(len as usize).checked_sub(1)?)?);
    unsafe {
        let place = HSTRING::from(format!("shell:AppsFolder\\{id}"));
        let item: IShellItem = SHCreateItemFromParsingName(&place, None).ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const c_void));
        text
    }
}

/// The description a program carries in its file.
fn description(file: &Path) -> Option<String> {
    let file = HSTRING::from(file.as_os_str());
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let ask = |what: PCWSTR| {
            let (mut start, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
            let found = VerQueryValueW(data.as_ptr().cast(), what, &mut start, &mut len).as_bool();
            (found && !start.is_null() && len > 0).then_some((start.cast::<u16>(), len as usize))
        };
        let (language, _) = ask(w!("\\VarFileInfo\\Translation")).filter(|(_, bytes)| *bytes >= 4)?;
        let what = format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            language.read_unaligned(),
            language.add(1).read_unaligned()
        );
        let (start, len) = ask(PCWSTR(HSTRING::from(what).as_ptr()))?;
        let text = std::slice::from_raw_parts(start, len);
        Some(String::from_utf16_lossy(text.split(|c| *c == 0).next()?))
    }
}

/// Where a program lies and since when it runs, as far as Windows tells.
#[derive(Debug, Default)]
pub struct Place {
    /// Nothing for the many tools of Windows, which only happen to lie side by side.
    pub folder: Option<PathBuf>,
    pub opened: Option<i64>,
}

pub fn place(pid: u32) -> Place {
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return Place::default() };
    let h = unsafe { OwnedHandle::from_raw_handle(h.0) };
    let h = HANDLE(h.as_raw_handle());
    let folder = image_path(h).and_then(|p| p.parent().map(Path::to_path_buf));
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    let folder = folder.filter(|f| !windows.is_some_and(|w| f.starts_with(w)));
    Place { folder, opened: start_time(h) }
}

pub struct Listed {
    pub exe: String,
    pub parent: u32,
}

/// Every running program, including those Windows does not let CountLet open.
pub fn all() -> HashMap<u32, Listed> {
    let mut found = HashMap::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let _close = OwnedHandle::from_raw_handle(list.0);
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            let name = p.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
            let exe = String::from_utf16_lossy(name);
            found.insert(p.th32ProcessID, Listed { exe, parent: p.th32ParentProcessID });
            more = Process32NextW(list, &mut p).is_ok();
        }
    }
    found
}

/// Where a running program with this file name is.
pub fn path_of(exe: &str) -> Option<PathBuf> {
    all().iter().filter(|(_, l)| l.exe.eq_ignore_ascii_case(exe)).find_map(|(pid, _)| Program::open(*pid).path)
}

/// The other running copies of a program.
pub fn others_of(path: &Path) -> Vec<Program> {
    let me = std::process::id();
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let same = |pid| Some(Program::open(pid)).filter(|p| p.path.as_ref().is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(path)));
    all().iter().filter(|(pid, l)| **pid != me && l.exe.eq_ignore_ascii_case(&name)).filter_map(|(pid, _)| same(*pid)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::process::CommandExt, process::Command, time::Duration};
    use windows::Win32::{
        Foundation::WAIT_OBJECT_0,
        System::Threading::WaitForSingleObject,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_APPWINDOW, WS_OVERLAPPED},
    };

    /// What the usage thread waits for.
    fn has_ended(p: &Program) -> bool {
        p.handle().is_some_and(|h| unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0)
    }

    fn window() -> HWND {
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_OVERLAPPED, 0, 0, 9, 9, None, None, None, None,
            )
        }
        .unwrap()
    }

    #[test]
    fn describes_this_test_program() {
        let Seen::App(p) = behind(window()) else { panic!("not an app") };
        let me = std::env::current_exe().unwrap();
        assert_eq!(p.exe, me.file_name().unwrap().to_str().unwrap());
        assert_eq!((p.pid, has_ended(&p)), (std::process::id(), false));
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
        assert!((0..600_000).contains(&(now - p.opened.unwrap())));
        for text in [&p.exe, &p.name()] {
            assert!(!text.is_empty() && !text.contains(['\\', '/']), "{text}");
        }
    }

    #[test]
    fn knows_when_a_program_ends() {
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut child = Command::new("ping").args(["-n", "2", "127.0.0.1"]).creation_flags(NO_WINDOW).spawn().unwrap();
        let p = Program::open(child.id());
        assert_eq!((p.exe.to_lowercase().as_str(), has_ended(&p)), ("ping.exe", false));
        assert_eq!(p.name(), "TCP IP Ping Command");
        child.wait().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(has_ended(&p));
    }

    #[test]
    fn no_window_is_nothing() {
        let gone = window();
        unsafe { DestroyWindow(gone) }.unwrap();
        assert!(matches!(behind(HWND::default()), Seen::Nothing));
        assert!(matches!(behind(gone), Seen::Nothing));
    }

    /// Only a window that is worked in counts, not what lies above other apps.
    #[test]
    fn which_windows_of_countlet_count() {
        assert!(is_page(WINDOW_EX_STYLE::default()) && is_page(WS_EX_APPWINDOW));
        for above in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE, WS_EX_TOPMOST] {
            assert!(!is_page(above | WS_EX_APPWINDOW), "{above:?}");
        }
    }

    /// Windows' own core process refuses to be opened.
    #[test]
    fn a_program_that_cannot_be_opened_still_has_a_name() {
        let list = all();
        let (pid, _) = list.iter().find(|(_, p)| p.exe.eq_ignore_ascii_case("csrss.exe")).unwrap();
        let p = Program::open(*pid);
        assert_eq!((p.exe.to_lowercase().as_str(), has_ended(&p)), ("csrss.exe", false));
        assert!(!p.name().is_empty());
        let none = Program::open(3);
        assert_eq!((none.exe.as_str(), none.name().as_str()), (UNKNOWN, "Unknown app"));
    }

    /// Prints every window of this computer: `cargo test -p countlet list_windows -- --ignored --nocapture`
    #[test]
    #[ignore = "for looking at real windows"]
    fn list_windows() {
        use windows::Win32::{
            System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
            UI::WindowsAndMessaging::EnumWindows,
        };
        unsafe extern "system" fn each(window: HWND, lines: LPARAM) -> BOOL {
            let line = match behind(window) {
                Seen::App(p) => format!("APP     {} | {} | {}", p.exe, p.name(), class(window)),
                Seen::Shell => format!("SHELL   {}", class(window)),
                Seen::Nothing => format!("NOTHING {}", class(window)),
            };
            (*(lines.0 as *mut std::collections::BTreeSet<String>)).insert(line);
            true.into()
        }
        let mut lines = std::collections::BTreeSet::<String>::new();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            EnumWindows(Some(each), LPARAM(&mut lines as *mut _ as isize)).unwrap();
        }
        println!("{}", lines.into_iter().collect::<Vec<_>>().join("\n"));
    }
}
