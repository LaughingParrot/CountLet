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
| Shift + Click | Pause | Restart | No action |
| Ctrl + Click | Stop | Stop | No action |
| Ctrl + Shift + Click | Quick panel | Quick panel | Quick panel |

Drag it to move it. A left click on the tray icon opens the quick panel. A right click opens the full **Advanced settings** window. The widget is hidden while that window is open and returns to the same place afterwards.

## Shortcuts

Shortcuts work in any app.

| Action | Shortcut |
|---|---|
| Start, pause or resume | Ctrl + Alt + Shift + Space |
| Stop | Ctrl + Alt + Shift + Backspace |
| Restart | Ctrl + Alt + Shift + B |
| Switch between pill and disc | Ctrl + Alt + Shift + P |
| Follow active window | Ctrl + Alt + Shift + F |

Shortcuts can be changed in the quick panel or in Advanced settings, and clicks in Advanced settings.

## Your data

Settings are in `%APPDATA%\Countlet`. Usage data and the diagnostic log are in `%LOCALAPPDATA%\Countlet`. Countlet sends nothing by itself. [PRIVACY.md](PRIVACY.md) explains what is stored and what you can choose to share.

## Code

- `crates/countlet-core`: timer, clicks, shortcuts and settings rules, without any Windows code
- `crates/countlet`: the interface (`ui`) and the Windows parts (`src/win`)

Run the tests with `cargo test --workspace`. The design and plan are in `docs/superpowers`.

## License

Countlet, including its code, is licensed under [Creative Commons Attribution 4.0 International](LICENSE) (CC BY 4.0). Copyright 2026 Rushil Dharwal. You may use, change and share it, also commercially, as long as you:

- credit "Countlet by Rushil Dharwal"
- link to the license: https://creativecommons.org/licenses/by/4.0/
- say what you changed, if anything

The libraries inside keep their own licenses: see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
