<p align="center">
  <img src="docs/images/hero.png" alt="Countlet: a small timer that stays in view, and an honest look at your screen time" width="100%">
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download for Windows 11</b></a> &nbsp;·&nbsp;
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="PRIVACY.md">Privacy</a> &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

Countlet is a floating timer and stopwatch for Windows 11. It stays above your other windows, sits in the empty part of a title bar if you like, and moves aside when you need the space. If you turn it on, it also shows where your screen time goes and helps you keep to your own limits.

**Everything stays on your computer.** There is no account, no advertising, and Countlet doesn't connect to the internet.

## Features

### A timer you can always see

<img src="docs/images/widget.png" alt="The pill shows the time, the disc shows a ring. Both in dark, light and paused" width="100%">

- **Timer or stopwatch**, as a pill with the time or a disc with a ring
- **Snaps to title bars and the taskbar**, and follows the window you switch to
- **Steps aside** when it covers your work or you watch something in full screen
- **Global shortcuts and click actions** that you can change

<img src="docs/images/settings.png" alt="General settings in the dark theme and shortcuts in the light theme" width="100%">

### See where your time went

<img src="docs/images/usage.png" alt="Usage report by app and by website" width="100%">

Off until you turn it on. Countlet notes which app is in front and for how long. It never records window titles, file names, what you type or what is on your screen. With the browser extension it can also show time by website: the name only, never the address.

You can exclude apps and websites, pause tracking, choose how long data is kept, or delete all of it.

### Breaks, limits and sleep

<img src="docs/images/health.png" alt="Reminders and the sleep report" width="100%">

- **Break and regular reminders** that wait for a good moment and stay quiet during calls and in full screen
- **Daily limits** for an app or a website
- **Sleep schedule** with a reminder at bedtime and an estimate of your last seven nights

### A pause screen that respects you

<img src="docs/images/pause.png" alt="The pause screen over an app and over a website" width="100%">

When a limit is reached, Countlet can notify you or cover that app or website, and make only that one quiet. Nothing is closed. Take 15 more minutes, or lift the limit for today if it is urgent.

### Ask your own AI app

If you allow it, an AI app on your computer that supports MCP can read your usage data and answer questions about it. It can't change anything. This is off until you turn it on, and websites need a separate permission.

## Install

1. Download `Countlet-Setup.exe` from the [latest release](../../releases/latest).
2. Open it. Countlet installs for your user account only and needs no administrator rights.

To remove it, open **Settings > Apps > Installed apps** in Windows, find Countlet and choose **Uninstall**.

You need Windows 11 on a 64-bit Intel or AMD computer. To check your download, compare its SHA-256 with `SHA256SUMS.txt` in the release:

```powershell
Get-FileHash .\Countlet-Setup.exe
```

**Browser extension (optional).** In Countlet, open **Usage tracking**, turn on **Websites** and follow the steps shown there. It is tested with Chrome and Edge, and made for other browsers based on Chromium too. Firefox is experimental.

## Controls

| | Running | Paused | Ready |
|---|---|---|---|
| Click | Restart | Resume | Start |
| Shift + Click | Pause | Restart | No action |
| Ctrl + Click | Stop | Stop | No action |
| Ctrl + Shift + Click | Quick panel | Quick panel | Quick panel |

| Shortcut, in any app | |
|---|---|
| Ctrl + Alt + Shift + Space | Start, pause or resume |
| Ctrl + Alt + Shift + Backspace | Stop |
| Ctrl + Alt + Shift + B | Restart |
| Ctrl + Alt + Shift + P | Switch between pill and disc |
| Ctrl + Alt + Shift + F | Follow active window |

Drag Countlet to move it. Click its icon next to the clock for the quick panel, or right-click it for all settings.

## Light on your computer

Written in Rust with [Slint](https://slint.dev). One program file of about 15 MB, with no browser engine inside. [How much it uses](docs/PERFORMANCE.md) is measured on every release.

## Questions

**An app stays silent after I used the pause screen.** If an app at its limit doesn't react to Pause, Countlet mutes it and turns its sound on again afterwards. If that app closed by itself while it was muted, Windows remembers the mute. Open the app while Countlet is running, or right-click the speaker icon next to the clock, open the volume mixer and unmute the app there.

**Can a website still play behind the pause screen?** The extension mutes its tabs, and other tabs play on. The video itself isn't paused.

**Where are my files?** Settings are in `%APPDATA%\Countlet`. Usage data and the diagnostic log are in `%LOCALAPPDATA%\Countlet`. The uninstaller asks whether to delete them.

## For developers

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to build and test Countlet, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) how it works and how it keeps your data safe. Please report security problems as described in [SECURITY.md](SECURITY.md).

## Code signing policy

[How releases are built, approved and signed](docs/CODE_SIGNING.md). Countlet will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. See also the [privacy policy](PRIVACY.md).

## License

Copyright 2026 Rushil Dharwal. Countlet's own code, icon, pictures and documents are licensed under the [Apache License 2.0](LICENSE).

The finished program contains [Slint](https://slint.dev), used under the GNU General Public License 3.0, so the program as a whole is distributed under [that license](LICENSE-GPL). The other libraries keep their own licenses: see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
