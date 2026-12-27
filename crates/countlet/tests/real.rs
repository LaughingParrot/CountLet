//! The finished program as Windows runs it: its start and its ends, one copy at a time, and what browsers and
//! AI apps start. Everything inside the app is tested without a desktop in `src/scenarios`.
//!
//! The program gets folders of its own. While a CountLet of the user is open, these tests are left out,
//! because they would talk to that one.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            FindWindowExW, GetWindowDisplayAffinity, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
            WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_ENDSESSION, WM_HOTKEY,
        },
    },
};

#[path = "../../scratch.rs"]
mod scratch;

const HUB: PCWSTR = w!("CountLetHub");
const PATIENCE: Duration = Duration::from_secs(20);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn windows_of(class: PCWSTR) -> Vec<(HWND, u32)> {
    let (mut all, mut last) = (Vec::new(), None);
    while let Ok(w) = unsafe { FindWindowExW(None, last, class, None) } {
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(w, Some(&mut id)) };
        all.push((w, id));
        last = Some(w);
    }
    all
}

fn until<T>(what: &str, look: impl Fn() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < PATIENCE, "waited in vain until {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A user of its own, for one test.
struct Place {
    folder: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Place {
    /// Nothing if the user's own CountLet is open.
    fn new(name: &str) -> Option<Place> {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        if !windows_of(HUB).is_empty() || !windows_of(w!("CountLetLink")).is_empty() {
            eprintln!("left out, because CountLet is open");
            return None;
        }
        let folder = scratch::folder(&format!("real {name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("Roaming\\CountLet")).unwrap();
        fs::create_dir_all(folder.join("Local\\CountLet")).unwrap();
        Some(Place { folder, _turn: turn })
    }

    fn start(&self, args: &[&str]) -> Running {
        let child = Command::new(env!("CARGO_BIN_EXE_countlet"))
            .args(args)
            .env("APPDATA", self.folder.join("Roaming"))
            .env("LOCALAPPDATA", self.folder.join("Local"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Running(child)
    }

    /// Opens the app and waits until it is ready.
    fn open(&self) -> (Running, HWND) {
        let app = self.start(&[]);
        let id = app.0.id();
        let hub = until("the app is open", || windows_of(HUB).into_iter().find(|w| w.1 == id));
        (app, hub.0)
    }

    fn data(&self) -> PathBuf {
        self.folder.join("Local\\CountLet")
    }

    /// How CountLet opened and ended, from the log.
    fn log(&self) -> Vec<String> {
        let text = fs::read_to_string(self.data().join("Logs\\countlet.log")).unwrap_or_default();
        text.lines().filter_map(|l| l.split_whitespace().nth(3)).filter(|k| k.ends_with("OPENED") || k.ends_with("CLOSED")).map(str::to_owned).collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Never outlives its test.
struct Running(Child);

impl Running {
    fn end(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(end) = self.0.try_wait().unwrap() {
                return end;
            }
            assert!(start.elapsed() < PATIENCE, "it does not end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Says all this and then nothing more. Gives the answer after the program has ended.
    fn talk(mut self, said: &[u8]) -> (ExitStatus, Vec<u8>) {
        // It may end before it has heard everything.
        let _ = self.0.stdin.take().unwrap().write_all(said);
        let mut answer = Vec::new();
        self.0.stdout.take().unwrap().read_to_end(&mut answer).unwrap();
        (self.end(), answer)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn post(hub: HWND, message: u32, w: usize) {
    unsafe { PostMessageW(Some(hub), message, WPARAM(w), LPARAM(0)) }.unwrap();
}

fn json(file: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

#[test]
fn one_copy_runs_and_each_way_to_end_it_is_a_clean_one() {
    let Some(p) = Place::new("ends") else { return };
    let (mut first, hub) = p.open();
    assert!(p.start(&[]).end().success(), "a second copy only tells the first");
    assert_eq!(windows_of(HUB).len(), 1);
    assert!(first.0.try_wait().unwrap().is_none());
    post(hub, WM_CLOSE, 0);
    assert!(first.end().success());

    // The installer.
    let (mut app, _) = p.open();
    assert!(p.start(&["--quit"]).end().success());
    assert!(app.end().success());

    // Windows shuts down, and ends the program right after this message.
    let (mut app, hub) = p.open();
    post(hub, WM_ENDSESSION, 1);
    until("it is written down", || (p.log().len() == 6).then_some(()));
    app.0.kill().unwrap();
    app.end();
    let (_app, _) = p.open();
    assert_eq!(p.log(), ["OPENED", "CLOSED", "OPENED", "CLOSED", "OPENED", "CLOSED", "OPENED"]);
}

#[test]
fn a_killed_copy_is_noticed_and_nothing_is_lost() {
    let Some(p) = Place::new("killed") else { return };
    let settings = p.folder.join("Roaming\\CountLet\\settings.json");
    fs::write(&settings, r#"{"duration_secs": 77, "usage": {"on": true}}"#).unwrap();
    let (mut app, hub) = p.open();
    // Nothing here may depend on the database. It is only written once somebody uses the computer.
    for id in 0..3 {
        post(hub, WM_HOTKEY, id);
    }
    std::thread::sleep(Duration::from_millis(300));
    app.0.kill().unwrap();
    app.end();
    assert_eq!(json(&settings)["duration_secs"], 77);
    let (mut app, hub) = p.open();
    until("it is noticed", || p.log().contains(&"NOT-CLOSED".to_owned()).then_some(()));
    post(hub, WM_CLOSE, 0);
    assert!(app.end().success());
}

/// Only Windows can say whether it agrees, because TickLet's window is see-through.
#[test]
fn ticklet_can_be_missing_in_screenshots() {
    let Some(p) = Place::new("hidden") else { return };
    let settings = p.folder.join("Roaming\\CountLet\\settings.json");
    for (hide, wanted) in [(true, WDA_EXCLUDEFROMCAPTURE.0), (false, 0)] {
        fs::write(&settings, format!(r#"{{"privacy": {{"hide_in_captures": {hide}}}}}"#)).unwrap();
        let (mut app, hub) = p.open();
        let id = app.0.id();
        let seen = until("TickLet is on the screen", || {
            let all: Vec<_> = windows_of(PCWSTR::null()).into_iter().filter(|w| w.1 == id && unsafe { IsWindowVisible(w.0) }.as_bool()).collect();
            (!all.is_empty()).then_some(all)
        });
        for (w, _) in seen {
            let mut how = 0;
            unsafe { GetWindowDisplayAffinity(w, &mut how) }.unwrap();
            assert_eq!(how, wanted);
        }
        post(hub, WM_CLOSE, 0);
        assert!(app.end().success());
    }
}

#[test]
fn it_opens_whatever_its_files_hold() {
    let Some(p) = Place::new("damaged") else { return };
    let settings = p.folder.join("Roaming\\CountLet\\settings.json");
    fs::write(&settings, [0xFF; 3000]).unwrap();
    fs::write(p.data().join("usage.db"), [0xFF; 9000]).unwrap();
    // A folder where a file should be.
    fs::create_dir_all(p.data().join("Logs\\countlet.log")).unwrap();
    let (mut app, hub) = p.open();
    assert_eq!(fs::read(settings.with_file_name("settings.damaged.json")).unwrap(), [0xFF; 3000]);
    post(hub, WM_CLOSE, 0);
    assert!(app.end().success());
}

#[test]
fn an_ai_app_gets_answers_and_no_data_unasked() {
    let Some(p) = Place::new("ai") else { return };
    let said = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#, "\n",
        "this is no JSON\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"usage_summary","arguments":{}}}"#, "\n",
    );
    let (end, answer) = p.start(&["--mcp"]).talk(said.as_bytes());
    assert!(end.success());
    let answers: Vec<serde_json::Value> =
        String::from_utf8(answer).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let of = |id: i32| answers.iter().find(|a| a["id"] == id).unwrap();
    assert_eq!(of(1)["result"]["serverInfo"]["name"].as_str().map(str::to_lowercase).as_deref(), Some("countlet"));
    assert!(of(2)["result"]["tools"].as_array().unwrap().len() >= 2);
    assert_eq!(of(3)["result"]["isError"], true, "the user has not allowed it");
    assert!(!p.data().join("usage.db").exists());
}

#[test]
fn a_browser_can_say_anything() {
    let Some(p) = Place::new("browser") else { return };
    let id = format!("chrome-extension://{}/", countlet_core::browser::CHROMIUM_ID);
    let long = u32::MAX.to_le_bytes();
    for said in [&b""[..], &[1, 0], &[5, 0, 0, 0, b'{'], &[2, 0, 0, 0, 0xFF, 0xFE], &long, &[0; 64]] {
        let (end, _) = p.start(&[&id]).talk(said);
        assert!(end.success(), "{said:?}");
    }
    let ask = br#"{"is":"usage"}"#;
    let said = [&(ask.len() as u32).to_le_bytes()[..], ask].concat();
    let (end, answer) = p.start(&[&id]).talk(&said);
    assert!(end.success());
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&answer[4..]).unwrap()["usage"]["off"], true, "not allowed");
    assert!(windows_of(HUB).is_empty(), "the app itself did not open");
}
