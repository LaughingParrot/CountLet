# Contributing to CountLet

Thank you for helping. For anything larger than a small fix, please open an issue first, so we can agree on the design before you spend time on it.

## Build

You need Windows 11 and:

- [Rust](https://rustup.rs), with the MSVC toolchain
- Visual Studio Build Tools with **Desktop development with C++** and the Windows 11 SDK

```
cargo run --release
```

The program is `target\release\countlet.exe`. Quit any installed CountLet first: only one can run at a time.

## Test

```
cargo test --workspace
cargo clippy --workspace --all-targets
```

This takes a few seconds and needs no mouse, no keyboard and no waiting. There are three kinds of tests:

- **Rules**, beside the code they test, mostly in `countlet-core`.
- **Scenarios** in `crates/countlet/src/scenarios`. Each one runs the whole app in a process of its own, with made-up time, screens and input, and with its own folders and registry. A week with the computer asleep takes less than a second. `desk.rs` has everything a scenario can do.
- **The real program** in `crates/countlet/tests/real.rs`: how it starts and ends, and what browsers and AI apps start. These are left out while your own CountLet is open.

A new feature or a fix gets a scenario if a user would notice it. In code that talks to Windows, `pretend!` gives the answer of the pretended Windows. It is not part of the finished program.

The interface can be drawn without opening a window. The pictures go to `target/pictures`:

```
cargo test -p countlet pictures -- --ignored
cargo test -p countlet gallery -- --ignored
python docs/images/make.py
python docs/images/film.py
```

The third command needs Python with Pillow and makes the pictures of the README. The fourth also needs NumPy and PyAV, and makes the moving picture and the video.

## Make a release

This also needs [Inno Setup 6](https://jrsoftware.org/isinfo.php), Python and Git Bash.

```
sh installer/build.sh
```

It writes `CountLet.exe`, `CountLet-Setup.exe` and `SHA256SUMS.txt` to `dist`. To sign the program, the installer and the uninstaller, tell it how `signtool` finds your certificate:

```
COUNTLET_SIGN="/sha1 <thumbprint>" sh installer/build.sh
```

Releases are built and signed on GitHub instead, as the [code signing policy](docs/CODE_SIGNING.md) says: push a tag such as `v1.0.0`, approve the signing requests, then check and publish the draft release.

After a library was added or updated, run `python installer/notices.py`, so its license is included.

## Principles

- **Private.** No connection to the internet, except the look for updates that the user has allowed (`src/win/update.rs`). Nothing is recorded unless the user turned it on. Window titles, file names and page addresses are never saved.
- **Light.** CountLet waits for events instead of asking again and again. A timer that runs all the time needs a good reason.
- **Honest.** A failure is shown in plain words. Estimates are called estimates.
- **Tested.** Rules belong in `countlet-core`, where they can be tested without Windows. A fix comes with a test that failed before.

By contributing, you agree that your work is licensed under the [GNU Affero General Public License 3.0](LICENSE), with the terms in [NOTICE](NOTICE), like the rest of CountLet.
