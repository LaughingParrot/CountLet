# How Countlet works

Countlet is one program file. `crates/countlet-core` holds the rules and no Windows code, so all of it can be tested quickly. `crates/countlet` holds the interface (`ui`) and everything that talks to Windows (`src/win`).

| Where | What it does | What it may use |
|---|---|---|
| `countlet-core` | Decides: time, clicks, settings, reminders, positions | Nothing of Windows or the interface |
| `src/win` | Talks to Windows, one topic for each file | The rules |
| `src/usage` | Records usage and keeps the database | The rules, `win` |
| `src/parts` | One window or one job each, such as the pause screen, the settings file or dragging | The rules, `win`, but never `App`. A test checks this |
| `src/*_page.rs` | One page of the settings window each. `PAGES` in `dialogs.rs` lists them | `App` |
| `src/app.rs`, `snap.rs`, `away.rs` | `App` connects all of these | Everything |

```mermaid
flowchart LR
  subgraph App["Countlet.exe"]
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
  Browser["Browser extension"] <--> Relay["Countlet.exe<br>as a relay"] <--> Usage
  AI["AI app"] <--> MCP["Countlet.exe --mcp"] -- read only --> DB
```

- **Interface thread.** Draws only what has changed. A running timer wakes once a second, and not at all while it waits.
- **Usage thread.** Exists only while usage tracking is on. Windows tells it when another window comes to the front. It writes about once a minute.
- **Quiet thread.** Starts with the first pause screen over an app. It pauses that app through Windows, and mutes it if it plays on.
- **Relay.** The browser starts it for the extension. It passes on the name of the website, and which website to mute.
- **MCP.** An AI app starts it. It ends with that app.

## How data is kept safe

Usage data is in a SQLite database, using the copy of SQLite that is part of Windows. Each change is a transaction with the four ACID properties:

| | How |
|---|---|
| **Atomic** | Everything that belongs together is written in one transaction. After an error it is rolled back and tried again later. |
| **Consistent** | Rows can't point to something that doesn't exist (`foreign_keys = ON`). The links are checked during every change, deletions included. The file is checked when it is opened, and a damaged one is set aside, not overwritten. |
| **Isolated** | One thread writes. Others, such as the MCP process, read one finished moment, even if something is written meanwhile (`journal_mode = WAL`, one transaction for each answer). |
| **Durable** | A finished transaction is on the disk before Countlet goes on, also if the power fails (`synchronous = FULL`). |

Usage that is newer than the last write, about a minute, is lost if Countlet or Windows crashes.

Settings and other small files are replaced as a whole. The new version is written beside the old one, flushed to the disk, and then takes its place. After a crash there is the old file or the new one, never half of one. A damaged settings file is kept under another name.

Deleted data is overwritten (`secure_delete = ON`), so it can't be found in the file afterwards.

## When something fails

Each component reports whether it works. A failure is written to the diagnostic log with a number, shown under **Help and feedback**, and announced once. If Countlet crashes, it writes a short note, ends completely, and offers a report at the next start. Personal details are replaced in every report, and the user sees the text first.

## Design notes

[Timer and widget](design/timer.md) · [Usage tracking](design/usage-tracking.md) · [Health](design/health.md) · [Support and exclusion rules](design/support-and-exclusions.md)
