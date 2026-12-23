# Tools installed to build Countlet

Installed on 2026-12-22. They are needed only to **build** Countlet. The finished app runs without them.

| Tool | Where it is | Size | How to remove it |
|---|---|---|---|
| Rust 1.100.1 (rustup, cargo) | `C:\Users\Rushil\.rustup` and `C:\Users\Rushil\.cargo` | about 0.6 GB, and it grows as libraries are downloaded | Run `rustup self uninstall`. This also removes `C:\Users\Rushil\.cargo\bin` from PATH. If "Rustup" is still listed in Settings > Apps > Installed apps, uninstall it there too. |
| Microsoft C++ Build Tools 2022 | `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` | about 1.8 GB | Settings > Apps > Installed apps > "Visual Studio Build Tools 2022" > Uninstall. |
| Windows 11 SDK (10.0.26100) | `C:\Program Files (x86)\Windows Kits\10` | about 1.7 GB | Settings > Apps > Installed apps > "Windows Software Development Kit" > Uninstall, if it remains after the Build Tools are removed. |
| Inno Setup 6.7.3 (makes the installer), added 2026-12-23 | `C:\Users\Rushil\AppData\Local\Programs\Inno Setup 6` | about 33 MB | Settings > Apps > Installed apps > "Inno Setup" > Uninstall. |
| cargo-audit 0.23.0 (checks the libraries for known security holes), added 2026-12-23 | `C:\Users\Rushil\.cargo\bin\cargo-audit.exe`, with its list in `C:\Users\Rushil\.cargo\advisory-db` | small | Run `cargo uninstall cargo-audit`, then delete the `advisory-db` folder. |
| Microsoft installer files | `C:\ProgramData\Package Cache` and `C:\ProgramData\Microsoft\VisualStudio` | up to about 0.9 GB | Removed by the uninstallers above. **Do not delete `Package Cache` by hand:** other programs use it too. |

Build output is not an install. It is in the project's `target` folder and can be deleted at any time.
