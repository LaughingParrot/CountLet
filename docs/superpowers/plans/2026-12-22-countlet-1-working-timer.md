# Countlet Part 1: Working Timer - Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Countlet that can be used every day: floating pill and disc, timer and stopwatch, clicks, dragging, shortcuts, sounds, tray, quick panel and settings.

**Architecture:** A Cargo workspace with two crates. `countlet-core` is plain Rust holding every rule, and is tested without a screen. `countlet` holds the Slint interface and the Windows code. The app passes the current time into the core and draws what the core returns.

**Tech Stack:** Rust (stable, MSVC), Slint 1.19.1, `windows` 0.101, `serde` and `serde_json` 1.

**Spec:** `docs/superpowers/specs/2026-12-22-countlet-design.md`. Pictures are in `design-preview/`; the spec wins where they differ.

## The three parts

| Part | Spec build steps | Result |
|---|---|---|
| **1. This plan** | 0 to 3 | A complete floating timer with settings and tray |
| 2. Snapping | 4 and 5 | Title bar snapping, Follow active window, taskbar snapping |
| 3. Staying out of the way | 6 to 8 | Fading, full screen, Notify only, installer, Fade and move |

Parts 2 and 3 get their own plans, because their details depend on what Task 1 measures. Until then their controls are **left out**, not shown as switches that do nothing: the Position page, the snap rows in the quick panel, and the Follow shortcut.

## Global Constraints

- Windows 11 only. No Windows code in `countlet-core`.
- `slint = "=1.19.1"`, `windows = "0.101"`. No other direct dependency without a reason in the commit message.
- Limits: 60 frames per second with no visible stutter; response under 50 ms; processor under 0.5% while running and about 0% when ready; memory under 60 MB with Settings closed.
- Smoothness decides first; among equally smooth choices, use the lighter one.
- Redraw only when something visible changes. No repeating timer may run while the widget is ready and the mouse is away.
- The widget never takes keyboard focus. Never read typed keys; only the state of Ctrl, Shift and Alt, and only while the mouse is over the widget.
- The quick panel and Settings are created when opened and dropped when closed.
- Nothing leaves the computer.
- Colours: green running, amber paused, grey ready, red time up; hover icons violet restart, amber pause, blue play, red stop disc, blue 12-tooth gear.
- Use the exact interface wording in the spec and pictures.
- Work on branch `part-1-working-timer`. Never commit the screen recording.

## Review Focus

1. The computer sleeps past the end of a timer: the alert happens on waking (Task 3).
2. A duration of zero, or one cleared while typing: it becomes 1 second and never causes an instant or endless alert (Task 5).
3. A saved position on a monitor that is gone, or at another display scale: the widget appears at the nearest visible spot (Task 6).
4. A shortcut already used by another app: a warning appears and the old shortcut keeps working (Task 11).
5. A pause arriving in the same instant the timer ends: the alert still happens, never a pause at zero (Task 3).

## File Structure

```
Cargo.toml                     workspace, release settings
crates/countlet-core/src/
  format.rs    time to text            engine.rs    modes, states, ticking
  clicks.rs    click table, messages   settings.rs  settings, load, save
  geometry.rs  positions on screens    status.rs    live status wording
  hotkey.rs    shortcut text and rules
crates/countlet/
  build.rs                      compiles ui/app.slint, embeds the icon
  ui/theme.slint                colours, sizes, light and dark
  ui/widget.slint               pill, disc, hover icons
  ui/message.slint              small message
  ui/controls.slint             toggle, drop-down, number box, buttons
  ui/status.slint               live status banner
  ui/panel.slint                quick panel
  ui/settings.slint             settings window and pages
  ui/app.slint                  exports everything
  src/main.rs                   start-up, single instance
  src/app.rs                    joins core, interface and Windows code
  src/win/{clock,window,sound,hotkeys,single,startup,theme}.rs
docs/superpowers/notes/         measurements
```

---

### Task 1: Tools and throwaway test

**Files:**
- Create: `docs/superpowers/notes/2026-12-22-throwaway-test.md`
- The test program lives outside the repository and is not kept.

**Interfaces:**
- Produces: the decisions `RENDERER` (`femtovg`, `skia` or `software`), `CLICK_THROUGH` (method A or B below) and `TASKBAR` (method 1, method 2 or "above the taskbar"), used by Tasks 7, 8 and Part 2.

- [ ] **Step 1: Install the tools.** Visual Studio Build Tools with the C++ x64 tools and the Windows 11 SDK, then Rust through rustup. Neither is on this computer. Run `rustc --version` and `cargo --version`; both must print a version.
- [ ] **Step 2: Build the test program** with a see-through, frameless, topmost pill whose width and digits animate without stopping, a `SystemTrayIcon` whose click opens a small panel, and a key to switch behaviour.
- [ ] **Step 3: Compare the renderers** in release builds: `femtovg`, `skia` and `software`. For each, record 30 s of frame times while animating (average, slowest 1%, frames over 20 ms), private memory after 60 s idle, processor use idle and with one change per second, and program size.
- [ ] **Step 4: Compare click-through methods.** A: `SetWindowRgn` with a rounded region 1 px larger than the shape. B: `WS_EX_LAYERED` with per-pixel transparency. Record whether clicks beside the pill reach the app below, whether edges are smooth, and whether the red alert glow is cut off.
- [ ] **Step 5: Test the taskbar.** Place the pill over the taskbar, then click the taskbar, open Start, and switch apps, 20 times each. Record visible flicker with method 1 (return to the front when covered), and with method 2 (taskbar as owner) only if method 1 flickers.
- [ ] **Step 6: Check the remaining risks:** the pill never takes focus from Notepad while clicked; the tray icon returns after Explorer restarts.
- [ ] **Step 7: Write the note** with the tables, the three decisions and the reason for each. Smoothness decides first. **If any design feature cannot work well, or no renderer is both smooth and under 60 MB, stop and ask the user.**
- [ ] **Step 8: Commit** the spec, plans, note and a `.gitignore` containing `/target` and `/Screen Recording*.mp4`. Message: `docs: add design, plan and throwaway test results`.

---

### Task 2: Workspace and time text

**Files:** Create `Cargo.toml`, `crates/countlet-core/Cargo.toml`, `src/lib.rs`, `src/format.rs` (tests inside the module, as for all core files).

**Interfaces:**
- Produces: `pub struct TimeText { pub digits: String, pub unit: &'static str }`, `pub fn time_text(secs: u64) -> TimeText`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn shows_only_what_is_needed() {
    for (secs, digits, unit) in [
        (3765, "1:02:45", ""), (3600, "1:00:00", ""), (3599, "59:59", ""),
        (1458, "24:18", ""), (545, "9:05", ""), (60, "1:00", ""),
        (59, "59", "sec"), (7, "7", "sec"), (0, "0", "sec"),
        (359_999, "99:59:59", ""), (360_000, "100:00:00", ""),
    ] {
        let t = time_text(secs);
        assert_eq!((t.digits.as_str(), t.unit), (digits, unit), "{secs}");
    }
}
```

- [ ] **Step 2: Run** `cargo test -p countlet-core`. Expected: fails to compile, `time_text` not found.
- [ ] **Step 3: Implement** `time_text`. Release profile: `opt-level = 3`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
- [ ] **Step 4: Run** the same command. Expected: 1 passed.
- [ ] **Step 5: Commit** `feat: add time text`.

---

### Task 3: Timer engine

**Files:** Create `crates/countlet-core/src/engine.rs`.

**Interfaces:**
- Consumes: nothing. `now` is always a `Duration` from a clock that only goes forward and includes sleep.
- Produces:

```rust
pub enum Mode { Timer, Stopwatch }
pub enum State { Ready, Running, Paused, TimeUp }
pub enum Action { Start, Resume, Pause, Restart, Stop }
pub enum Event { TimeUp, AlertOver }
pub enum Refused { NothingToPause, AlreadyStopped, NothingToResume, AlreadyRunning }
pub struct View { pub secs: u64, pub fraction: f32, pub state: State, pub low: bool, pub final_time: Option<u64> }

impl Engine {
    pub fn new(mode: Mode, duration: Duration, alert: Duration) -> Self;
    pub fn apply(&mut self, a: Action, now: Duration) -> Result<Option<Event>, Refused>;
    pub fn start_or_pause(&mut self, now: Duration) -> Result<Option<Event>, Refused>;
    pub fn tick(&mut self, now: Duration) -> Option<Event>;
    pub fn view(&self, now: Duration) -> View;
    pub fn next_change(&self, now: Duration) -> Option<Duration>; // wait time; None = nothing will change
    pub fn set_duration(&mut self, d: Duration);  // applies from the next start or restart
    pub fn set_alert(&mut self, d: Duration);
    pub fn set_mode(&mut self, m: Mode);          // stops the current run
    pub fn mode(&self) -> Mode;
}
```

- [ ] **Step 1: Write the failing tests**, with `s(n)` meaning `Duration::from_secs_f64(n)`:

| Test | Assertions |
|---|---|
| `counts_down_rounding_up` | 25 min timer started at 100 s: `secs` is 1500 at 100.0, 1500 at 100.5, 1499 at 101.0; `fraction` is 1.0, then 0.5 at 850 s |
| `pause_keeps_time` | 60 s timer paused at 10 s: `secs` 50 at 500 s; resumed at 500, `secs` 49 at 501 |
| `restart_begins_again` | 60 s timer, Restart at 30: `secs` 60, Running; Restart from Paused does the same |
| `time_up_then_ready` | 5 s timer, 2 s alert: tick at 5.0 gives `TimeUp`; view is `TimeUp` with 0; tick at 6.9 gives None; tick at 7.0 gives `AlertOver`; view is Ready with 5 |
| `sleep_past_the_end` | 5 s timer, next tick at 9000 gives `TimeUp`, and the alert ends at 9002, not at once |
| `pause_at_the_end_still_alerts` | 5 s timer, `apply(Pause, 5.0)` before any tick gives `Ok(Some(TimeUp))`; state is `TimeUp` |
| `low_in_last_fifth` | 100 s timer: `low` false at 79.9, true at 80 |
| `refusals` | Ready: Pause gives `NothingToPause`, Stop gives `AlreadyStopped`, Resume gives `NothingToResume`; Running: Start and Resume give `AlreadyRunning`; Paused: Pause gives `NothingToPause` |
| `start_during_alert` | Start in `TimeUp` gives Running with the full time |
| `new_duration_waits` | `set_duration(60)` while a 10 s timer runs: still ends at 10; the next start uses 60 |
| `stopwatch` | `secs` 0 at start, 61 at 61.9; `fraction` 0.5 at 30 and at 90; `low` always false; Stop at 75 gives Ready with `final_time` Some(75); Start then shows 0 and `final_time` None |
| `sleeps_between_changes` | Ready and Paused give `next_change` None; Running at 100.25 after starting at 100 gives 0.75 s |

- [ ] **Step 2: Run** `cargo test -p countlet-core engine`. Expected: fails to compile.
- [ ] **Step 3: Implement** the engine. Store the start time and time already used, never a running count. `apply` calls `tick` first, and if the timer has just ended it returns that event instead of performing Pause or Stop. The alert starts at the time of the tick that noticed the end.
- [ ] **Step 4: Run** again. Expected: 12 passed.
- [ ] **Step 5: Commit** `feat: add timer and stopwatch engine`.

---

### Task 4: Clicks

**Files:** Create `crates/countlet-core/src/clicks.rs`.

**Interfaces:**
- Consumes: `State`, `Mode`, `Action`, `Refused`
- Produces:

```rust
pub enum Click { Plain, Shift, Ctrl, CtrlShift }
pub enum Column { Running, Paused, Ready }              // TimeUp uses Ready
pub enum ClickAction { Start, Resume, Pause, Restart, Stop, SwitchShape, Settings, NoAction }
pub struct ClickTable { /* 4 x 3 cells */ }             // Default is the spec table
pub struct ClickSetup { pub per_mode: bool, pub all: ClickTable, pub timer: ClickTable, pub stopwatch: ClickTable }
pub enum Keep { Timer, Stopwatch }
pub enum HoverIcon { Play, Pause, Restart, Stop, Gear, Shape, GreyPause, GreyStop, GreyDot }

impl Click { pub fn from_keys(ctrl: bool, shift: bool) -> Self; }
impl ClickTable {
    pub fn get(&self, c: Click, s: State) -> ClickAction;
    pub fn set(&mut self, c: Click, col: Column, a: ClickAction);
    pub fn is_changed(&self, c: Click, col: Column) -> bool;
    pub fn reset_row(&mut self, c: Click);
}
impl ClickSetup {
    pub fn table(&self, m: Mode) -> &ClickTable;
    pub fn use_per_mode(&mut self);                     // copies `all` to both
    pub fn needs_choice(&self) -> bool;                 // the two mode tables differ
    pub fn use_all_modes(&mut self, keep: Keep);
}
pub fn hover_icon(a: ClickAction, c: Click, s: State) -> HoverIcon;
pub fn no_action_message(c: Click, was_changed: bool) -> &'static str;
pub fn refused_message(r: Refused) -> &'static str;
```

- [ ] **Step 1: Write the failing tests**

| Test | Assertions |
|---|---|
| `defaults` | all 12 cells equal the spec table in section 5, with `NoAction` for Shift and Ctrl in Ready; `TimeUp` reads the Ready column |
| `messages` | Shift unchanged: "Nothing to pause"; Ctrl unchanged: "Already stopped"; any cell the user set to `NoAction`: "No action set"; refusals: "Nothing to pause", "Already stopped", "Nothing to resume", "Already running" |
| `icons` | default Shift in Ready gives `GreyPause`; default Ctrl in Ready gives `GreyStop`; Start and Resume give `Play` |
| `row_reset` | change one cell, `is_changed` is true, `reset_row` makes it false and leaves other rows alone |
| `per_mode_copies` | change `all`, `use_per_mode`: both tables equal `all`; `needs_choice` false until one differs; `use_all_modes(Stopwatch)` puts the stopwatch table in `all` |

- [ ] **Step 2: Run** `cargo test -p countlet-core clicks`. Expected: fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** again. Expected: 5 passed.
- [ ] **Step 5: Commit** `feat: add click table`.

---

### Task 5: Settings and shortcut text

**Files:** Create `crates/countlet-core/src/hotkey.rs` and `settings.rs`.

**Interfaces:**
- Consumes: `Mode`, `ClickSetup`
- Produces:

```rust
pub struct Hotkey { pub ctrl: bool, pub alt: bool, pub shift: bool, pub win: bool, pub key: u16 } // Windows key code
impl Hotkey { pub fn labels(&self) -> Vec<String>; pub fn is_allowed(&self) -> bool; }
pub enum Command { StartPause, Stop, Restart, SwitchShape }
pub enum Shape { Pill, Disc }
pub enum Theme { System, Light, Dark }
pub struct Settings {
    pub mode: Mode, pub duration_secs: u32, pub shape: Shape, pub theme: Theme, pub launch_at_startup: bool,
    pub alert_sound: Option<String>, pub alert_secs: u8,
    pub shortcuts: BTreeMap<Command, Option<Hotkey>>, pub clicks: ClickSetup, pub position: Option<(i32, i32)>,
}
impl Settings {
    pub fn load(path: &Path) -> (Settings, bool);       // true = damaged file set aside
    pub fn save(&self, path: &Path) -> io::Result<()>;
    pub fn same_shortcut(&self, h: Hotkey, except: Command) -> Option<Command>;
}
pub fn duration_from_parts(h: u32, m: u32, s: u32) -> u32;
```

- [ ] **Step 1: Write the failing tests**

| Test | Assertions |
|---|---|
| `defaults` | Timer, 1500 s, Pill, System, startup false, `Some("Alarm01.wav")`, 2 s, shortcuts Ctrl+Alt+Space / S / R / M, position None |
| `round_trip` | save then load gives an equal value |
| `missing_and_old_files` | a missing file gives defaults and false; `{"duration_secs":60}` gives 60 with defaults elsewhere |
| `damaged_file` | `{oops` gives defaults and true, and the file is now `settings.damaged.json` |
| `limits` | loading 0 s gives 1; 400000 gives 359999; alert 0 gives 1; alert 99 gives 30 |
| `parts` | (0,0,0) gives 1; (0,25,0) gives 1500; (99,59,59) gives 359999; (0,90,0) gives 5400 |
| `hotkeys` | labels are `["Ctrl","Alt","Space"]`; a key without Ctrl, Alt or Win is not allowed; `same_shortcut` finds a duplicate |

- [ ] **Step 2: Run** `cargo test -p countlet-core settings hotkey` as two commands. Expected: fail to compile.
- [ ] **Step 3: Implement** with `#[serde(default)]`. `save` writes a temporary file in the same folder, then renames it, so a crash cannot leave half a file.
- [ ] **Step 4: Run** again. Expected: 7 passed.
- [ ] **Step 5: Commit** `feat: add settings and shortcut rules`.

---

### Task 6: Positions

**Files:** Create `crates/countlet-core/src/geometry.rs`.

**Interfaces:**
- Produces, in physical pixels:

```rust
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
pub enum Anchor { Right, Left }
pub fn keep_visible(widget: Rect, work_areas: &[Rect]) -> Rect;   // fully inside the nearest one
pub fn first_position(size: (i32, i32), primary: Rect, margin: i32) -> Rect;   // top right
pub fn anchor_for(widget: Rect, area: Rect) -> Anchor;            // Left within 8 px of the left edge
pub fn resize(widget: Rect, new_w: i32, a: Anchor) -> Rect;
pub fn message_spot(widget: Rect, msg: (i32, i32), area: Rect, gap: i32) -> Rect;
pub fn panel_spot(size: (i32, i32), area: Rect, margin: i32) -> Rect;          // bottom right
```

- [ ] **Step 1: Write the failing tests** with area A = (0,0,1920,1032) and area B = (1920,0,2560,1392):

| Test | Assertions |
|---|---|
| `stays_inside` | widget (1900,1020,120,44) in A becomes (1800,988,120,44); a widget already inside does not move |
| `one_screen_only` | (1880,100,120,44) with A and B lands wholly in B, at x 1920, because its centre is there |
| `lost_monitor` | (3000,1300,120,44) with only A becomes (1800,988,120,44) |
| `negative_monitor` | with only area (-1280,0,1280,984), (50,50,120,44) becomes (-120,50,120,44) |
| `anchors` | `resize` from 120 to 90 with Right keeps the right edge; with Left keeps x; `anchor_for` is Left at x 5 and Right at x 500 |
| `message_side` | below the widget normally; above it when there is no room; always inside the area |
| `panel` | size (384,476), margin 12 in A gives (1524,544) |

- [ ] **Step 2: Run** `cargo test -p countlet-core geometry`. Expected: fails to compile.
- [ ] **Step 3: Implement.** Nearest means the area containing the widget's centre, otherwise the smallest distance from the centre.
- [ ] **Step 4: Run** again. Expected: 7 passed.
- [ ] **Step 5: Commit** `feat: add screen positions`.

---

### Task 7: The pill and disc on screen

**Files:** Create `crates/countlet/` with `Cargo.toml`, `build.rs`, `ui/theme.slint`, `ui/widget.slint`, `ui/app.slint`, `src/main.rs`, `src/app.rs`, `src/win/clock.rs`, `src/win/theme.rs`.

**Interfaces:**
- Consumes: `Engine`, `View`, `time_text`, `Settings`, and `RENDERER` from Task 1
- Produces: Slint `WidgetWindow` with `in` properties `digits: [string]`, `unit`, `fraction: float`, `state: WidgetState`, `low: bool`, `disc: bool`, `final-text`, `icon: IconKind`, `dark: bool`, and `out` property `shape-width: length`; Rust `App::refresh(&self)` and `App::schedule(&self)`; `win::clock::now() -> Duration`; `win::theme::is_dark(Theme) -> bool`

- [ ] **Step 1: Set up the crate.** Slint features: `std`, `backend-winit`, the chosen renderer, `system-tray`, `unstable-winit-030`, `raw-window-handle-06`, `compat-1-2`, with default features off. Start with `#![windows_subsystem = "windows"]`.
- [ ] **Step 2: Draw the widget** to match `7-time-formats.png` and `9-light-and-dark.png`: pill height 44 px; each digit in its own clipped cell, where the old digit slides out and the new one in over 320 ms; width animates over the same time; the ring is a `Path` arc from the top; the stopwatch's final time is a small label below the disc.
- [ ] **Step 3: Connect the engine.** `now()` uses `QueryInterruptTime`, which includes sleep. `schedule` sets one single-shot timer from `next_change`; when that is None, no timer runs.
- [ ] **Step 4: Check.** Run `cargo run --release -p countlet -- --demo 65`. `--demo` is a hidden switch that starts a timer of that many seconds; remove it in Task 15. Compare screenshots at 65, 59 and 9 s, in both shapes and both themes, with the pictures. The digits must slide without jumping and the pill must narrow smoothly at 59 s.
- [ ] **Step 5: Commit** `feat: draw the pill and disc`.

---

### Task 8: Window behaviour and dragging

**Files:** Create `src/win/window.rs`. Modify `src/app.rs`.

**Interfaces:**
- Consumes: `geometry::*`, `CLICK_THROUGH` from Task 1
- Produces: `WidgetHost::{attach(&slint::Window) -> Self, set_shape(Rect, radius: i32), move_to(x: i32, y: i32), rect(&self) -> Rect}`, `win::window::work_areas() -> Vec<Rect>`

- [ ] **Step 1: Set the window up:** `WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_TOPMOST`, no frame. The window has one fixed size that fits the widest pill plus the alert glow; only the shape inside it changes, so narrowing never resizes the window.
- [ ] **Step 2: Add dragging.** A press that moves more than 4 px (scaled) is a drag; anything less is a click. Follow the global mouse position, pass every position through `keep_visible`, and save the position on release. No Slint animation during a drag.
- [ ] **Step 3: React to changes** of monitor, resolution or scale (`WM_DISPLAYCHANGE`, `WM_DPICHANGED`): convert the position and call `keep_visible`.
- [ ] **Step 4: Check by hand** and list each result in the commit message: typing in Notepad continues while the pill is clicked; a click just outside the pill's rounded corner reaches the app below; it cannot be dragged off any edge or over the taskbar; the position returns after restarting; at 100%, 125% and 150% scale it is sharp and stays visible. This computer has one monitor, so record two-monitor behaviour as **not tested** unless a second one is connected.
- [ ] **Step 5: Commit** `feat: add floating window and dragging`.

---

### Task 9: Clicks, hover icons and the small message

**Files:** Create `ui/message.slint`. Modify `ui/widget.slint`, `src/app.rs`, `src/win/window.rs`.

**Interfaces:**
- Consumes: `ClickSetup`, `hover_icon`, `no_action_message`, `refused_message`, `message_spot`
- Produces: `App::run(&self, a: ClickAction, c: Click)`, `App::show_message(&self, text: &str)`, `App::open_panel(&self)` (empty until Task 12), `win::window::keys() -> (bool, bool)` for Ctrl and Shift

- [ ] **Step 1: Draw the hover icons** to match `6-click-and-hover-dark.png` and `-light.png`. Stop is a red disc the size of the dot. `Shape` is a small pill outline.
- [ ] **Step 2: Follow the held keys.** While the mouse is over the widget, read Ctrl and Shift every 50 ms; stop as soon as it leaves.
- [ ] **Step 3: Perform clicks** through the click table. For no action or a refusal, pulse the widget twice and show the message for 2 s in its own window that never takes focus and ignores the mouse, as in `10-nothing-to-pause-message.mp4`.
- [ ] **Step 4: Check** all 16 picture cells (4 clicks in Running, Paused, Ready and Time up) for icon and result, in pill and disc.
- [ ] **Step 5: Commit** `feat: add clicks and hover icons`.

---

### Task 10: Time is up

**Files:** Create `src/win/sound.rs`. Modify `ui/widget.slint`, `src/app.rs`.

**Interfaces:**
- Consumes: `Event`
- Produces: `sound::{list() -> Vec<(String, String)>, play_for(file: &str, d: Duration), preview(file: &str), stop()}`; `list` returns file name and label, such as `("Alarm01.wav", "Alarm 1")`

- [ ] **Step 1: Write the failing tests** in `sound.rs`: `label("Alarm01.wav")` is "Alarm 1", `label("Ring10.wav")` is "Ring 10", `label("Windows Notify.wav")` is "Windows Notify".
- [ ] **Step 2: Run** `cargo test -p countlet`. Expected: fails to compile.
- [ ] **Step 3: Implement** with `PlaySoundW` and `SND_ASYNC | SND_LOOP | SND_FILENAME | SND_NODEFAULT`, stopped after the duration, so short sounds repeat and long ones are cut. A missing file is silent and the red alert still shows.
- [ ] **Step 4: Draw the alert:** red pulse for the pill and the `((•))` waves for the disc, returning to Ready by itself.
- [ ] **Step 5: Check:** tests pass; a 5 s timer alerts for 2 s then shows Ready; clicking during the alert restarts it and stops the sound; None is silent.
- [ ] **Step 6: Commit** `feat: add time up alert`.

---

### Task 11: Shortcuts

**Files:** Create `src/win/hotkeys.rs`. Modify `src/app.rs`.

**Interfaces:**
- Consumes: `Hotkey`, `Command`, `Settings::shortcuts`
- Produces: `Hotkeys::{new(on_press: impl Fn(Command) + 'static) -> Self, set(&mut self, c: Command, h: Option<Hotkey>) -> Result<(), Taken>, pause(&mut self), resume(&mut self)}`

- [ ] **Step 1: Write the failing test** `taken_shortcut_keeps_the_old_one`: the test registers Ctrl+Alt+Shift+F11 itself on another thread; `set(Stop, F12 version)` succeeds; `set(Stop, F11 version)` returns `Err(Taken)`; the F12 version is still registered, shown by a second registration attempt failing.
- [ ] **Step 2: Run** `cargo test -p countlet hotkeys`. Expected: fails to compile.
- [ ] **Step 3: Implement** with `RegisterHotKey` and `MOD_NOREPEAT` on a hidden message window. Register the new one before removing the old one.
- [ ] **Step 4: Connect** the four commands. A shortcut that has nothing to do shows the same message as a click.
- [ ] **Step 5: Check:** the test passes, and each shortcut works while another app is active.
- [ ] **Step 6: Commit** `feat: add global shortcuts`.

---

### Task 12: Tray, live status and quick panel

**Files:** Create `crates/countlet-core/src/status.rs`, `ui/controls.slint`, `ui/status.slint`, `ui/panel.slint`, `src/win/single.rs`, `assets/countlet.ico`. Modify `src/main.rs`, `src/app.rs`.

**Interfaces:**
- Consumes: `View`, `Settings`, `panel_spot`, `sound`
- Produces: `pub struct Status { pub title: String, pub detail: String, pub short_detail: String }`; `pub fn status(v: &View, mode: Mode, duration_secs: u32, local_secs_of_day: u32) -> Status`; Slint `StatusBanner`, `Toggle`, `DropDown`, `NumberBox`, `IconButton`; `App::open_panel`; `App::set_mode(Mode)`; `single::claim() -> bool`

- [ ] **Step 1: Write the failing tests** for `status`:

| Case | title | detail | short_detail |
|---|---|---|---|
| Timer running, 1458 s left of 2400, at 17:05:02 | `24:18 left` | `Timer running, set to 40 minutes. Ends at 5:29 PM` | `Ends at 5:29 PM` |
| Timer paused, same | `24:18 left` | `Timer paused, set to 40 minutes` | `Paused` |
| Ready, 1500 | `Ready to start` | `Timer set to 25 minutes` | `Set to 25 minutes` |
| Ready, 30 | `Ready to start` | `Timer set to 30 seconds` | `Set to 30 seconds` |
| Ready, 5445 | `Ready to start` | `Timer set to 1:30:45` | `Set to 1:30:45` |
| Time up, 1500 | `Time is up` | `25 minutes finished` | `25 minutes finished` |
| Stopwatch running, 75 | `1:15` | `Stopwatch running` | `Stopwatch running` |
| Stopwatch stopped, 75 | `1:15` | `Stopwatch stopped` | `Stopwatch stopped` |

Also: one minute is "1 minute", and an end after midnight wraps to the right time.

- [ ] **Step 2: Run** `cargo test -p countlet-core status`. Expected: fails to compile. Implement, run again. Expected: all pass.
- [ ] **Step 3: Add the tray icon** with Slint's `SystemTrayIcon`. Clicking it opens the panel, or closes it if open. The tooltip is "Countlet".
- [ ] **Step 4: Build the quick panel** to match `19-quick-panel.png` without the two snap rows: banner with pause, restart and stop, then Mode, Duration, Shape, Alert sound with preview, Advanced settings, Quit. It sits beside the tray through `panel_spot` and closes on losing focus or Escape. Duration and Alert sound are greyed out in stopwatch mode.
- [ ] **Step 5: Ask before changing mode** while running or paused: "Stop the current timer?" (or "stopwatch"), with **Stop and switch** and **Cancel**, shown inside the panel.
- [ ] **Step 6: Allow one copy only** with a named mutex. A second start sends a message to the first, which pulses the widget, then exits.
- [ ] **Step 7: Check:** the banner matches the widget each second and changes colour in all four states; Ctrl+Shift+click opens the panel; memory returns to within 2 MB of its earlier value after opening and closing the panel 20 times.
- [ ] **Step 8: Commit** `feat: add tray icon and quick panel`.

---

### Task 13: Settings window, General and Alerts

**Files:** Create `ui/settings.slint`, `src/win/startup.rs`. Modify `src/app.rs`.

**Interfaces:**
- Consumes: the controls and banner from Task 12
- Produces: `App::open_settings(page: Page)`, `pub enum Page { General, Alerts, Shortcuts, Clicks }`, `startup::set(on: bool) -> io::Result<()>`, `startup::is_on() -> bool`

- [ ] **Step 1: Build the window** to match `16-settings-dark.png` and `17-settings-light.png`: sidebar groups, solid background, the banner on every page, Quit Countlet at the bottom. The Position page is left out until Part 2, and empty groups are not shown.
- [ ] **Step 2: Build General:** live preview, Mode, Duration, Shape, Theme, Launch at startup, and a small "Made with Slint" link that shows Slint's `AboutSlint`.
- [ ] **Step 3: Build Alerts:** live preview, Alert sound with preview button and None, Alert duration from 1 to 30 s. Greyed out in stopwatch mode.
- [ ] **Step 4: Add launch at startup** through the current user's `Run` registry key, off by default. The switch shows the real registry state.
- [ ] **Step 5: Apply and save** each change at once, with saving delayed 500 ms to group quick changes, and saved on quitting.
- [ ] **Step 6: Check:** each setting changes the widget at once and survives a restart; System theme follows Windows while running; opening Settings twice shows the same window; memory with Settings closed again is under 60 MB.
- [ ] **Step 7: Commit** `feat: add settings window`.

---

### Task 14: Shortcuts and Click actions pages

**Files:** Modify `ui/settings.slint`, `ui/controls.slint`, `src/app.rs`.

**Interfaces:**
- Consumes: `Hotkeys`, `ClickSetup`, `Settings::same_shortcut`

- [ ] **Step 1: Build Shortcuts** with the four rows. Selecting one shows "Press a shortcut"; Escape cancels and Backspace clears it. Global shortcuts pause while recording. Keys are read only by this field while it has focus.
- [ ] **Step 2: Show warnings** under the row and keep the old shortcut: "Used by another app", "Already used for Stop" (with the right name), or "Add Ctrl, Alt or Win".
- [ ] **Step 3: Build Click actions** to match `14-click-actions.png`: Apply to, the table, green outlines, per-row reset arrows, and Timer and Stopwatch tabs in Per mode.
- [ ] **Step 4: Add the resets** named in the spec, each with **Undo** for 5 s. Going back to All modes asks which setup to keep only when `needs_choice` is true.
- [ ] **Step 5: Check:** every row of spec sections 5 and 6 works; the hover icon follows a changed action at once; with every click set to No action, the tray still opens the panel.
- [ ] **Step 6: Commit** `feat: add shortcut and click settings`.

---

### Task 15: Measure and finish Part 1

**Files:** Create `docs/superpowers/notes/part-1-measurements.md`. Modify `README.md` (create).

- [ ] **Step 1: Remove `--demo`, then run** `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`. Expected: all pass, no warnings.
- [ ] **Step 2: Measure the release build** for 60 s each, pill and disc: ready, timer running, and with Settings opened then closed. Record private memory, processor use, program size, and frame times during digit slides and a drag.
- [ ] **Step 3: Compare** with the Global Constraints. If a limit is missed, find the cause and fix it before finishing, or stop and tell the user.
- [ ] **Step 4: Repeat the Review Focus list** in the real app, including a real sleep and wake with a timer that ends while asleep.
- [ ] **Step 5: Restart Explorer** and check the tray icon returns and the widget stays on top.
- [ ] **Step 6: Write the README:** what Countlet is, how to build and run it, and the default clicks and shortcuts.
- [ ] **Step 7: Commit** `docs: add measurements and readme`, then hand the app to the user to try before Part 2 is planned.
