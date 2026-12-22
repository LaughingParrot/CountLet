# Usage Tracking 1: Timeline and Files - Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Countlet can record which app is in front and for how long, and, if the user allows it, which file and page, in a private database the user fully controls.

**Architecture:** The rules (when a period starts and ends, file names from titles, how long to keep data) are plain Rust in `countlet-core`. In `countlet`, one separate "usage" thread owns the Windows events, the timers and the database. It exists only while tracking is on, and the interface talks to it through messages, so it cannot disturb the timer.

**Tech Stack:** Rust, Slint 1.19.1, `windows` 0.101, Windows' own SQLite (`winsqlite3.dll`) through a few hand-written declarations.

**Spec:** `docs/superpowers/specs/2026-12-23-usage-tracking-design.md`

## What this plan delivers

| In this plan | Later plans, in order |
|---|---|
| Main switch, also in the quick panel; pause | 2. Rings and Usage report |
| Timeline of apps: opened, in front, switched, came back, closed | 3. Websites and private windows, with the browser extension |
| Away, locked and sleep times | 4. AI access |
| Exceptions, keeping time, deleting | 5. Window titles |
| File names, and pages in SumatraPDF | |

Until plan 2 the page shows only one line of results: the time and visits recorded today. Options from later plans are **left out**, not shown as switches that do nothing.

## Global Constraints

- No Windows code in `countlet-core`. No new crate dependency; only more features of `windows`.
- Tracking is **off** at first. Off means no thread, event listener, timer or database, and `winsqlite3.dll` not loaded.
- Never save a folder, a full title, typing, clipboard, screen contents or file contents. Never write an excepted app's name to the database or to any log.
- Nothing leaves the computer.
- The timer's limits still hold: 60 frames per second, no visible stutter, under 0.5% of the processor while running.
- Database: `%LOCALAPPDATA%\Countlet\usage.db`. Times are UTC milliseconds.
- Defaults: away after 5 minutes (1 to 60), keep 1 year, no exceptions, file names off.
- A database fault must never close Countlet or stop the timer. The release build ends on any panic, so the usage code uses no `unwrap`, `expect` or unchecked index outside tests.
- Tests and live checks use their own `APPDATA` **and** `LOCALAPPDATA` folders, never the user's data. Live checks need no other Countlet running; do not close the user's copy without asking.
- Work on branch `part-1-working-timer`. Commit messages end with the usual `Co-Authored-By` line.

## Review Focus

1. The computer sleeps or Countlet is killed while an app is in front: no period may include the time asleep, and at most one minute is lost (Tasks 1, 5).
2. The user changes the clock or time zone: lengths stay correct and never negative (Task 1).
3. The database is damaged, locked, or the disk is full: Countlet keeps working, says so on the page, and sets a damaged file aside (Task 3).
4. An app is excepted while it is in front: recording stops at that moment and its name is not written afterwards (Tasks 1, 5).
5. An app Windows will not let Countlet open, such as one run as administrator: the time is still counted, under the name if known, otherwise "Unknown app" (Task 4).

## File Structure

```
crates/countlet-core/src/
  usage.rs            new: Tracker, periods, reasons, away rule
  files.rs            new: file name from a window title, page box text
  settings.rs         UsageSettings, Keep
crates/countlet/
  build.rs            loads winsqlite3.dll only on first use
  src/usage/mod.rs    new: Usage handle for the interface: start, stop, ask
  src/usage/store.rs  new: tables, writing, keeping time, deleting
  src/usage/watch.rs  new: the thread, its hidden window, Windows events
  src/win/sqlite.rs   new: thin, safe cover over winsqlite3.dll
  src/win/program.rs  new: file name, display name, start and end of a program
  src/win/audible.rs  new: whether a program is playing sound
  src/app.rs, dialogs.rs, ui/*.slint   switch, page, tooltip
```

---

### Task 1: The rules of the timeline

**Files:**
- Create: `crates/countlet-core/src/usage.rs` (tests in the same file, as elsewhere)
- Modify: `crates/countlet-core/src/lib.rs`

**Interfaces:**
- Produces:

```rust
/// `wall`: UTC milliseconds. `up`: milliseconds since Windows started, including sleep.
pub struct Stamp { pub wall: i64, pub up: i64 }

pub enum Ended { Unfinished, Switched, Closed, Away, Locked, Sleep, Paused, Off, Quit }   // Ended::code() -> &'static str, lower case

/// One running program. `id` is given by the caller and is unique while Countlet runs.
pub struct Front { pub run: Option<u64> }        // None: excepted, "not recorded"

pub struct Period { pub key: u64, pub start: i64, pub stop: i64, pub run: Option<u64>, pub ended: Ended }
pub struct Detail { pub key: u64, pub start: i64, pub stop: i64, pub text: String, pub page: Option<u32> }

pub struct Tracker;
impl Tracker {
    pub fn new() -> Self;
    pub fn front(&mut self, f: Front, old_window_gone: bool, at: Stamp);
    pub fn stop(&mut self, why: Ended, at: Stamp);      // nothing in front until the next `front`
    pub fn detail(&mut self, d: Option<(String, Option<u32>)>, at: Stamp);
    pub fn take(&mut self, at: Stamp) -> (Vec<Period>, Vec<Detail>);
}
```

`take` returns everything finished since the last call, plus the open period and detail with `ended: Unfinished` and `stop` set to now. The same `key` comes back later with the final values, so the database replaces that row. Lengths always come from `up`: `stop = start + (now.up - start.up)`, never below `start`.

- [ ] **Step 1: Write the failing tests.** One helper `at(ms)` gives equal `wall` and `up`.

| Test | Asserts |
|---|---|
| `switching_ends_one_period_and_starts_the_next` | A at 0, B at 5000: A is 0..5000 `Switched`, B open from 5000 |
| `another_window_of_the_same_app_is_not_a_switch` | A at 0, A at 3000, B at 5000: one period 0..5000 |
| `a_closed_window_is_named_as_the_reason` | B with `old_window_gone`: A ended `Closed` |
| `coming_back_is_a_new_period` | A, B, A: three periods, first and third with the same run |
| `an_excepted_app_leaves_only_a_gap` | `Front { run: None }`: period with `run: None`; `detail` during it is ignored |
| `excepting_the_app_in_front_ends_its_period` | A at 0, `None` at 4000: A is 0..4000 |
| `away_counts_from_the_last_input` | `stop(Away, at(60_000))` called when the time is 360000: period ends at 60000 |
| `a_stop_before_the_start_gives_no_period` | A at 5000, `stop(Away, at(4000))`: nothing returned |
| `changing_the_clock_does_not_change_lengths` | `wall` jumps by plus and minus one hour while `up` moves 1000: length 1000 both times |
| `an_open_period_is_saved_and_later_replaced` | `take` twice, then B: same key, `Unfinished`, `Unfinished`, `Switched` |
| `nothing_new_gives_nothing` | after `stop` and one `take`, the next `take` is empty |
| `details_follow_the_app` | file x at 1000, file y at 2000, B at 3000: x 1000..2000, y 2000..3000 |
| `the_same_detail_again_changes_nothing` | the same file and page twice: one detail |

- [ ] **Step 2:** Run `cargo test -p countlet-core usage`. Expected: does not compile, `Tracker` not found.
- [ ] **Step 3: Implement** `usage.rs` with the signatures above and add `pub mod usage;`.
- [ ] **Step 4:** Run the same command. Expected: 13 passed. Then `cargo test -p countlet-core`: all pass.
- [ ] **Step 5: Commit** `feat: rules for the usage timeline`.

### Task 2: Choices, keeping time and file names

**Files:**
- Modify: `crates/countlet-core/src/settings.rs`, `lib.rs`
- Create: `crates/countlet-core/src/files.rs`

**Interfaces:**
- Produces:

```rust
pub enum Unit { Days, Months, Years }
pub enum Keep { Forever, For(u16, Unit) }            // limits 1..=999, repaired on load
impl Keep { pub fn days(self) -> Option<u32>; }      // month = 30, year = 365
pub struct UsageSettings {                           // Settings.usage, #[serde(default)]
    pub on: bool, pub paused_until: Option<i64>, pub away_mins: u8,
    pub keep: Keep, pub excepted: BTreeSet<String>, pub files: bool,
}
impl UsageSettings {
    pub fn is_excepted(&self, exe: &str) -> bool;    // ignores capital letters; stored in lower case
    pub fn runs_at(&self, wall: i64) -> bool;        // on, and any pause is over
}
// files.rs
pub fn file_in_title(exe: &str, title: &str) -> Option<String>;
pub fn reads_titles_of(exe: &str) -> bool;
pub fn page_of(edit: &str, total: &str) -> Option<u32>;   // "3", " / 4" -> 3
```

- [ ] **Step 1: Read the real titles** of the installed apps among SumatraPDF, VS Code, Notepad, Notepad++, Word, Excel, PowerPoint, Acrobat Reader and VLC, each with a made-up file `countlet-test.*` in the scratchpad. Only apps seen here get a rule. Write the titles into the tests.
- [ ] **Step 2: Write the failing tests.**
  - `tracking_is_off_at_first`: defaults equal `false, None, 5, For(1, Years), empty, false`, also for `{}` and for a settings file from today's version.
  - `limits_for_usage`: `away_mins` 0 becomes 1 and 200 becomes 60; `For(0, Days)` becomes `For(1, Days)`.
  - `exceptions_ignore_capitals`: `Discord.EXE` matches `discord.exe`.
  - `a_pause_ends_by_itself`: `paused_until: Some(1000)` gives false at 999 and true at 1000.
  - `sumatra`: `countlet-test.pdf - [Any title - here] - SumatraPDF` gives `countlet-test.pdf`; `SumatraPDF` alone gives `None`.
  - `one_rule_for_each_app_seen`: the titles from step 1, with and without the unsaved mark.
  - `a_folder_is_never_returned`: a title with `C:\Users\someone\x.txt` gives `x.txt`.
  - `unknown_apps_give_nothing`: `chrome.exe` and `slack.exe` with any title give `None`.
  - `strange_titles_are_safe`: empty text, only separators, 10,000 characters, emoji and right-to-left text never panic; results are at most 255 characters.
  - `pages`: (`3`, ` / 4`) gives 3; (`iv`, ` / 9`), (`0`, ` / 4`) and (`9`, ` / 4`) give `None`.
  - Extend `a_thousand_broken_files_load_safely` with the limits above.
- [ ] **Step 3:** Run `cargo test -p countlet-core`. Expected: does not compile.
- [ ] **Step 4: Implement.** Repair values in `Settings::load`, next to the existing limits.
- [ ] **Step 5:** Run again. Expected: all pass. **Commit** `feat: usage settings and file names from titles`.

### Task 3: The database

**Files:**
- Create: `crates/countlet/src/win/sqlite.rs`, `crates/countlet/src/usage/store.rs`, `crates/countlet/src/usage/mod.rs`
- Modify: `crates/countlet/build.rs`, `src/win/mod.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `Period`, `Detail`, `Keep`.
- Produces:

```rust
// win/sqlite.rs
pub struct Db; pub struct Fault { pub code: i32, pub text: String }
pub enum Value<'a> { Null, Int(i64), Text(&'a str) }
impl Db {
    pub fn open(path: &Path) -> Result<Db, Fault>;                         // busy timeout 2000 ms
    pub fn run(&self, sql: &str, values: &[Value]) -> Result<(), Fault>;   // one statement
    pub fn rows<T>(&self, sql: &str, values: &[Value], each: impl FnMut(&Row) -> T) -> Result<Vec<T>, Fault>;
}   // Row::int(i) -> Option<i64>, Row::text(i) -> Option<String>; Drop closes
// usage/store.rs
pub struct RunInfo { pub id: u64, pub exe: String, pub name: String, pub opened: i64, pub closed: Option<i64> }
pub struct KnownApp { pub exe: String, pub name: String }
pub struct Today { pub secs: u64, pub visits: u32 }
impl Store {
    pub fn open(path: &Path) -> Result<Store, Fault>;
    pub fn write(&mut self, runs: &[RunInfo], periods: &[Period], details: &[Detail]) -> Result<(), Fault>;
    pub fn forget_older(&mut self, before: i64) -> Result<(), Fault>;
    pub fn forget_app(&mut self, exe: &str) -> Result<(), Fault>;
    pub fn forget_files(&mut self) -> Result<(), Fault>;
    pub fn apps(&self) -> Result<Vec<KnownApp>, Fault>;
    pub fn since(&self, start: i64) -> Result<Today, Fault>;
}
pub fn delete_all(path: &Path) -> Result<(), Fault>;
```

Tables, with `PRAGMA user_version = 1`, `journal_mode = WAL`, `synchronous = NORMAL`, `secure_delete = ON`, `foreign_keys = ON`:

```sql
CREATE TABLE app   (id INTEGER PRIMARY KEY, file TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL) STRICT;
CREATE TABLE run   (id INTEGER PRIMARY KEY, app INTEGER NOT NULL REFERENCES app, opened INTEGER NOT NULL, closed INTEGER) STRICT;
CREATE TABLE focus (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, run INTEGER REFERENCES run, ended TEXT NOT NULL) STRICT;
CREATE TABLE text  (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, UNIQUE (kind, text)) STRICT;
CREATE TABLE detail(id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, text INTEGER NOT NULL REFERENCES text, page INTEGER) STRICT;
CREATE INDEX focus_start ON focus(start);
CREATE INDEX detail_start ON detail(start);
```

The ids in memory start at 1 each time Countlet runs, so `Store` keeps a map from them to row ids. A program recorded again after Countlet restarts (same app and same `opened`) reuses its row.

- [ ] **Step 1: Write the failing tests**, each with its own folder below the temp folder.

| Test | Asserts |
|---|---|
| `writes_and_reads_a_timeline` | two runs, three periods: `since(0)` gives the right seconds and 3 visits; the same app again after `Away` adds none |
| `a_replaced_period_is_one_row` | same key as `Unfinished`, then `Switched`: one `focus` row |
| `a_restart_keeps_the_same_run` | open the store twice with the same app and `opened`: one `run` row, new `focus` rows added |
| `gaps_have_no_name` | a period with `run: None` adds no row to `app` |
| `forgetting_old_rows` | rows before the limit go; a run still used stays; unused names go |
| `forgetting_an_app` | its runs, periods, details in those periods and names go; others stay |
| `deleted_text_is_not_in_the_file` | after `forget_files`, the bytes of `usage.db` and `usage.db-wal` do not contain `secret-name.pdf` |
| `delete_all_while_someone_reads` | with a second read-only connection open: result `Ok`, reader sees 0 rows |
| `a_damaged_file_is_set_aside` | file with text `oops`: opens empty, old one is `usage.damaged.db` |
| `a_newer_database_is_left_alone` | `user_version = 99`: `Err`, file unchanged |
| `a_busy_database_gives_an_error_and_loses_nothing` | another connection holds a write lock: `Err`; after release the same `write` succeeds once |
| `text_is_never_run_as_sql` | an app named `x'); DROP TABLE app;--` reads back unchanged |

- [ ] **Step 2:** Run `cargo test -p countlet store`. Expected: does not compile.
- [ ] **Step 3: Implement.** Link with `#[link(name = "winsqlite3", kind = "raw-dylib")]` and `extern "system"`; in `build.rs` add the link arguments `/DELAYLOAD:winsqlite3.dll` and `delayimp.lib` (checked in a test program: loads only on first use, adds 15 to 19 KB). `write` is one transaction. After every kind of deleting run `PRAGMA wal_checkpoint(TRUNCATE)`. `delete_all` empties the tables, runs `VACUUM` and the checkpoint, then removes the files if nobody has them open.
- [ ] **Step 4:** Run again. Expected: 12 passed. `cargo clippy --all-targets -- -D warnings`: clean.
- [ ] **Step 5: Commit** `feat: usage database with Windows' own SQLite`.

### Task 4: Facts about programs

**Files:**
- Create: `crates/countlet/src/win/program.rs`, `src/win/audible.rs`
- Modify: `crates/countlet/Cargo.toml` (`Win32_Storage_FileSystem`, `Win32_UI_Accessibility`, `Win32_System_RemoteDesktop`)

**Interfaces:**
- Produces:

```rust
// win/program.rs
pub enum Seen { App(Program), Shell, Nothing }
pub struct Program { pub pid: u32, pub exe: String, pub name: String, pub opened: i64, handle: Option<OwnedHandle> }
pub fn behind(window: HWND) -> Seen;
impl Program { pub fn has_ended(&self) -> bool; pub fn handle(&self) -> Option<HANDLE>; }
// win/audible.rs, called on a helper thread because it takes up to a second
pub fn is_audible(exe: &str) -> bool;
```

Rules for `behind`: Store apps are found through the inner window of `ApplicationFrameHost.exe`; classes `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, `XamlExplorerHostIslandWindow`, `ForegroundStaging` and the programs `StartMenuExperienceHost.exe`, `SearchHost.exe`, `ShellExperienceHost.exe`, `LockApp.exe` are `Shell`; `Progman` and `WorkerW` are the app `Desktop`; other Explorer windows are `File Explorer`. The display name is the program's own description, or its file name without `.exe`. If the program cannot be opened, the name comes from the list of processes; failing that, it is `Unknown app`.

`is_audible` is true when a sound session of any process with that file name is active and its level is above zero in one of 10 looks over a second.

- [ ] **Step 1: Write the failing tests.**
  - `describes_this_test_program`: `behind` a window made by the test gives this file's name, a start time within the last 10 minutes, `has_ended() == false`.
  - `knows_when_a_program_ends`: start `ping -n 2 127.0.0.1` hidden; `has_ended` changes from false to true.
  - `no_window_is_nothing`: a null and an already destroyed window give `Nothing`.
  - `no_folder_in_names`: neither `exe` nor `name` contains `\` or `/`.
  - `silence_is_not_audible`: `is_audible("no-such-program.exe")` is false.
- [ ] **Step 2:** Run `cargo test -p countlet program audible`, once for each word. Expected: does not compile.
- [ ] **Step 3: Implement.** Open programs with `PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE`, then without the second right if refused.
- [ ] **Step 4:** Run again. Expected: pass. Print `behind` for the taskbar, Start, Alt+Tab, desktop, Explorer, Settings, Calculator and Task Manager on this computer, and correct the class list if one differs.
- [ ] **Step 5: Commit** `feat: name, start and end of the program in front`.

### Task 5: The usage thread

**Files:**
- Create: `crates/countlet/src/usage/watch.rs`
- Modify: `crates/countlet/src/usage/mod.rs`

**Interfaces:**
- Consumes: everything above.
- Produces:

```rust
pub enum Report { Today(Today), Apps(Vec<KnownApp>), Trouble(Option<&'static str>), Done(&'static str) }
pub enum Ask { Today, Apps, ForgetApp(String), ForgetFiles, DeleteAll }
impl Usage {
    pub fn new(path: PathBuf, tell: impl Fn(Report) + Send + Clone + 'static) -> Usage;
    pub fn set(&mut self, s: &UsageSettings, wall: i64);   // starts, stops or updates the thread
    pub fn ask(&self, a: Ask);     // with tracking off, a short-lived thread answers
    pub fn end(&mut self, why: Ended);                     // writes and waits, at most 2 seconds
}
```

What the thread does:

| News from Windows | Action |
|---|---|
| Front window changed (`EVENT_SYSTEM_FOREGROUND`) | `Tracker::front`; `Shell` and `Nothing` are ignored, unless the old window is gone, which ends the period as `Closed` |
| A recorded program ends (`RegisterWaitForSingleObject`) | set `closed`; end its period if it is in front |
| Title changed (`EVENT_OBJECT_NAMECHANGE`, front program only, installed only for apps with a file rule) | new `detail` |
| Lock and unlock (`WM_WTSSESSION_CHANGE`) | `stop(Locked)`; look at the front window again |
| Sleep and waking (`WM_POWERBROADCAST`) | `stop(Sleep)` and write at once; look again |
| Sign out or shut down (`WM_ENDSESSION`) | `stop(Quit)` and write at once |

Timers: one for the moment of being away, set again from the last input time; every 10 seconds while away; every 5 seconds for the SumatraPDF page; 60 seconds for writing, only while a period is open or unwritten. When the away moment comes, the thread first checks `is_audible` and, if true, looks again a minute later. Old rows are deleted at the start and at the first write of each day.

If writing fails, rows stay in memory and are tried again a minute later. Above 10,000 rows the oldest are dropped. `Trouble` carries "Usage could not be saved. Countlet will try again."

- [ ] **Step 1: Write the failing tests.** The decisions sit in a `Watcher` struct that receives news as values and a fake clock, so they need no real windows.
  - `shell_windows_do_not_interrupt`: A, taskbar, A: one period.
  - `the_last_window_closing_ends_the_period`: A gone and only the desktop's shell left: `Closed`.
  - `away_is_dated_back_and_ends_on_return`: no input for 5 minutes ends A at the last input; input starts a new period of A.
  - `sound_keeps_the_user_present`: audible at the away moment: period continues.
  - `locked_beats_the_front_window`: foreground news while locked is ignored.
  - `excepting_the_app_in_front_stops_it_now`: new settings with A excepted: A ends, then a period without a run.
  - `files_only_when_allowed`: `files: false` gives no detail; turning it off ends the open one.
  - `failed_writes_are_kept_and_limited`: a failing store, then a working one: nothing lost, and at most 10,000 rows kept.
  - `off_leaves_nothing_running`: `set` with `on: false` joins the thread; `on: true` starts one; twice `true` keeps the same one.
- [ ] **Step 2:** Run `cargo test -p countlet usage`. Expected: does not compile.
- [ ] **Step 3: Implement** `Watcher`, then the thread with its hidden top-level window `CountletUsage`.
- [ ] **Step 4:** Run again. Expected: pass; clippy clean.
- [ ] **Step 5: Commit** `feat: usage thread`.

### Task 6: The settings page and the quick panel

**Files:**
- Create: `crates/countlet/ui/usage.slint`
- Modify: `ui/settings.slint`, `ui/panel.slint`, `ui/live.slint`, `ui/controls.slint` (`Question` grows with its text), `src/app.rs`, `src/dialogs.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `Usage`, `Report`, `Ask`, `UsageSettings`.

The page, under a new sidebar heading `USAGE`:

```
Usage tracking
Record which app is in front, and for how long. Stays on this computer.

Usage tracking                                            ( off )
Recorded today: 3 h 12 min, 48 visits

Pause                                 [For an hour] [Until tomorrow]
Stop recording for a while

Count as away after                                   [ -  5 min + ]
No mouse or keyboard, and no sound from the app in front

File names and pages                                      ( off )
The open file, and the page in SumatraPDF

Apps not recorded                                       [Choose apps]
None

Keep data for                                 [ 1 ] [Years     v]
Older data is deleted automatically

Your data                              [Open folder] [Delete all data]
Not encrypted. Programs you run could read it.
```

Exact wording of the questions:

| When | Question | Buttons |
|---|---|---|
| Turning on File names and pages | **Save file names?** File names can reveal work, clients and personal matters. | Cancel, Save file names |
| Turning it off, if any are saved | **Delete the saved file names too?** Countlet has stopped saving them. | Cancel, Keep, Delete |
| Excepting an app that has data | **Delete what was recorded for {app}?** It will not be recorded any more. | Cancel, Keep, Delete |
| A shorter keeping time | **Delete older data now?** Everything older than {time} will be deleted. | Cancel, Delete |
| Delete all data | **Delete all usage data?** This cannot be undone. | Cancel, Delete |

In the first and last two, Cancel changes nothing. In the other two, Cancel also undoes the switch.

**Choose apps** opens a list, on top of the page, of the apps recorded so far and those open now, each with a switch. While tracking is on, the tray tooltip is `Countlet, recording usage`; while paused, `Countlet, usage paused`. The quick panel gets one row, `Usage tracking`, with a switch, below Alert sound, and loses the shortcut rows.

- [ ] **Step 1: Make a picture** of the page, the list, one question and the quick panel, in light and dark, and compare it with the approved pictures and walkthrough. Approved by the user on 2026-12-23.
- [ ] **Step 2: Write the failing tests** for the wording helpers in `countlet-core`: `recorded_text(11_520, 48)` is `Recorded today: 3 h 12 min, 48 visits`; `(59, 1)` is `Recorded today: under a minute, 1 visit`; `keep_text` gives `1 year`, `2 years`, `forever`; `is_shorter(For(1, Years), For(11, Months))` is true, `is_shorter(Forever, For(999, Years))` is true, and equal times give false.
- [ ] **Step 3:** Run `cargo test -p countlet-core`. Expected: does not compile. Implement, run again, all pass.
- [ ] **Step 4: Build the interface.** `App` owns `Usage`; `changed()` calls `usage.set`. `News::Surroundings` and one timer end a pause. `run()` in `main.rs` and `News::Ending` call `usage.end(Quit)`. All rows except the first and Your data are grey while tracking is off, and keep their values.
- [ ] **Step 5:** Run all tests and clippy. Expected: pass, clean. Take pictures of every page at 100%, 125% and 150%, and compare them with the approved picture.
- [ ] **Step 6: Commit** `feat: usage tracking page and quick panel switch`.

### Task 7: Checks with the real program

**Files:**
- Create: live check scripts in the scratchpad (not committed)
- Modify: the design's section 9 with the measured numbers

- [ ] **Step 1: Real use.** A script opens Notepad and SumatraPDF with made-up files, switches between them with known waits, turns pages, minimises, closes, and compares the database with what it did. Expected: every period within 0.3 seconds, right reasons, right file and pages (each page shown for at least 6 seconds).
- [ ] **Step 2: Privacy.** Search the database, its `-wal` file, the settings file and Countlet's folder for the Windows user name, the made-up folder name, and a word typed into Notepad. Expected: none found. With Notepad excepted, `notepad` is in the settings file only.
- [ ] **Step 3: Off means off.** With tracking off: thread count equal to today's build, `winsqlite3.dll` not loaded, no `usage.db` made.
- [ ] **Step 4: Hard cases**, run separately: killed while recording; lock (`LockWorkStation`, with the user's agreement first, because it interrupts them); database held by another program; read-only folder; 200 switches in 20 seconds; Countlet closed and opened again within a minute. Expected: Countlet stays open, and at most one minute is missing.
- [ ] **Step 5: Cost.** Compare on and off for 60 seconds each while the timer runs: processor, private memory, frame times, disk writes. Expected: tracker under 0.1% of one core during normal switching, under 4 MB extra memory, no difference in frame times.
- [ ] **Step 6: Everything else again.** All existing tests and live checks from Part 1.
- [ ] **Step 7:** Build the release file, replace `dist\Countlet.exe` when the user's copy is closed, scan it with Defender, write the numbers into the design, **commit** `docs: measured cost of usage tracking`.

Sleep is not tested by a script, because it would put the user's computer to sleep. The user is asked to try it once.
