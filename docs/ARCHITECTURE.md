# How CountLet works

CountLet is one program file. `crates/countlet-core` holds the rules and no Windows code, so all of it can be tested quickly. `crates/countlet` holds the interface (`ui`) and everything that talks to Windows (`src/win`).

| Where | What it does | What it may use |
|---|---|---|
| `countlet-core` | Decides: time, clicks, settings, reminders, positions | Nothing of Windows or the interface |
| `src/win` | Talks to Windows, one topic for each file | The rules |
| `src/usage` | Records usage (`watch`, one file each for browsers, health, saving and answers) and keeps the database (`store`) | The rules, `win` |
| `src/parts` | One window or one job each, such as the message, the settings file or a pause screen | The rules, `win` |
| `src/timing.rs` | The running timer or stopwatch and its alert | `parts` |
| `src/widget` | TickLet in layers: how it looks, moving, sitting in a bar, staying out of the way, the mouse | `parts`, `timing` |
| `src/announcer.rs` | The one gate for every alert: whether it may be told now, where, and with which sound | `widget` |
| `src/tracking.rs`, `reminders.rs`, `glance.rs` | Usage tracking as the interface sees it, what reminders show, and the text of the tray icon | All above |
| `src/rest.rs`, `gray.rs`, `browsers.rs`, `updates.rs`, `vitals.rs` | The break that covers the screens, the screens without colors, whether the browsers are connected, new versions, and the hourly check of all components | All above |
| `src/pages` | One page of the windows each | All above |
| `src/face.rs` | The windows of the installer and the uninstaller. CountLet shows them in a process of its own that ends with them, and Inno Setup does the work | `win`, the rules |
| `src/app.rs` | Makes the parts, connects them, and passes on news from Windows | Everything |

Each row uses only the rows above it. A test in `app.rs` checks this. A part that has something to tell to a row below sends a `Signal`, without knowing who listens.

How this follows the SOLID principles:

- **Single responsibility.** Each type has one job and owns its own state.
- **Open for extension.** A new page implements `Page` and is added to one list in `app.rs`. A new question brings its texts and its answer with it.
- **Substitution.** `Dialogs` treats all pages alike and asks none of them what it is.
- **Small interfaces.** A page that only has something to say gets a `Speaker`, not the widget.
- **Dependency inversion.** Parts get what they use when they are made, and reach upwards only through `Signal` and traits.

```mermaid
flowchart LR
  subgraph App["CountLet.exe"]
    UI["Interface thread<br>widget, panel, settings"]
    Usage["Usage thread<br>what is in front, reminders"]
    Quiet["Quiet thread<br>sound of a covered app"]
  end
  Windows["Windows events"] --> UI & Usage
  UI -- orders --> Usage
  Usage -- reports --> UI
  Usage --> Quiet
  Usage --> DB[("usage.db")]
  UI --> Settings[("settings.json")]
  UI --> Calm["Calm thread<br>sound during a break"]
  UI --> Steady["Steady thread<br>TickLet in the taskbar"]
  Browser["Browser extension"] <--> Relay["CountLet.exe<br>as a relay"] <--> Usage
  AI["AI app"] <--> MCP["CountLet.exe --mcp"] -- read only --> DB
```

- **Interface thread.** Draws only what has changed. A running timer wakes once a second, and not at all while it waits.
- **Usage thread.** Exists only while usage tracking is on. Windows tells it when another window comes to the front. It writes about once a minute.
- **Quiet thread.** Starts with the first pause screen over an app. It pauses that app through Windows, and mutes it if it plays on.
- **Steady thread.** Exists only while TickLet sits in the taskbar. It sleeps until a screenshot tool closes, and then keeps TickLet above the taskbar, which Windows lifts at that moment.
- **Calm thread.** Exists only during a break that covers the screens. It pauses and mutes what plays, and brings it back.
- **Update thread.** Exists only while CountLet asks GitHub or loads an installer. The installer ends CountLet, replaces it and opens it again.
- **Relay.** The browser starts it for the extension. It passes on the name of the website, the first word of a page of the browser itself, whether a private window is in use, and which website to mute. When the user wants to add usage to a chat, it reads the database itself, like an AI app does and under the same switches, and gives the extension the text.
- **MCP.** An AI app starts it. It ends with that app.

## How data is kept safe

Usage data is in a SQLite database, using the copy of SQLite that is part of Windows. Each change is a transaction with the four ACID properties:

| | How |
|---|---|
| **Atomic** | Everything that belongs together is written in one transaction. After an error it is rolled back and tried again later. |
| **Consistent** | Rows can't point to something that doesn't exist (`foreign_keys = ON`). The links are checked during every change, deletions included. The file is checked when it is opened, and a damaged one is set aside, not overwritten. |
| **Isolated** | One thread writes. Others, such as the MCP process, read one finished moment, even if something is written meanwhile (`journal_mode = WAL`, one transaction for each answer). |
| **Durable** | A finished transaction is on the disk before CountLet goes on, also if the power fails (`synchronous = FULL`). |

Usage that is newer than the last write, about a minute, is lost if CountLet or Windows crashes.

Settings and other small files are replaced as a whole. The new version is written beside the old one, flushed to the disk, and then takes its place. After a crash there is the old file or the new one, never half of one. A damaged settings file is kept under another name.

Deleted data is overwritten (`secure_delete = ON`), so it can't be found in the file afterwards.

## When something fails

Each component reports whether it works. A failure is written to the diagnostic log with a number, shown under **Help and feedback**, and announced once. If CountLet crashes, it writes a short note, ends completely, and offers a report at the next start. Personal details are replaced in every report, and the user sees the text first.

## How it is tested

| Tests | What they check |
|---|---|
| In `countlet-core` | Every rule with its limits, damaged files and random input |
| `src/scenarios` | The whole app, from a click to what is on the screen, with a pretended Windows and a clock that jumps. Hours take milliseconds, and no window opens |
| Beside the code in `src/win` and `src/usage` | The database, files, sounds and the parts that only ask Windows |
| `tests/real.rs` | The finished program: start, end, crash, and what browsers and AI apps start |
| `tests/extension.rs` | The scripts of the browser extension, in Edge without a window |

Tests that need files share `crates/scratch.rs`, which keeps them in one folder and clears it. `cargo test --workspace` runs all of them. The tests that draw pictures are left out unless you ask for them.

## Design notes

[TickLet, windows and alerts](design/timer.md) · [Usage tracking](design/usage-tracking.md) · [Health](design/health.md) · [Support and exclusion rules](design/support-and-exclusions.md)
