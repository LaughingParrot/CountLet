# Countlet

A small floating timer and stopwatch for Windows 11. It stays above other windows as a **pill** that shows the time, or a **disc** that shows a ring.

## Run it

You need [Rust](https://rustup.rs) and the Visual Studio Build Tools with the Windows 11 SDK. [docs/INSTALLED-TOOLS.md](docs/INSTALLED-TOOLS.md) lists what was installed and how to remove it.

```
cargo run --release
```

The finished program is `target\release\countlet.exe`. It is one file and needs nothing else.

## Clicks

| | Running | Paused | Ready |
|---|---|---|---|
| Click | Restart | Resume | Start |
| Shift + Click | Pause | Restart | No Action |
| Ctrl + Click | Stop | Stop | No Action |
| Ctrl + Shift + Click | Quick panel | Quick panel | Quick panel |

Drag it to move it. A left click on the tray icon opens the quick panel. A right click opens the full **Advanced settings** window. The widget is hidden while that window is open and returns to the same place afterwards.

## Shortcuts

They work in any app.

| Action | Shortcut |
|---|---|
| Start, pause or resume | Ctrl + Alt + Shift + Space |
| Stop | Ctrl + Alt + Shift + Backspace |
| Restart | Ctrl + Alt + Shift + B |
| Switch between pill and disc | Ctrl + Alt + Shift + P |

Shortcuts can be changed in the quick panel or in Advanced settings, and clicks in Advanced settings.

## Settings file

`%APPDATA%\Countlet\settings.json`. Nothing leaves your computer.

## Code

- `crates/countlet-core`: timer, clicks, shortcuts and settings rules, without any Windows code
- `crates/countlet`: the interface (`ui`) and the Windows parts (`src/win`)

Run the tests with `cargo test --workspace`. The design and plan are in `docs/superpowers`.
