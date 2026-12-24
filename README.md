<p align="center">
  <img src="docs/images/hero.png" alt="CountLet: a small timer that stays in view, and an honest look at your screen time" width="100%">
</p>

<h3 align="center">Know how long. Know where it went.</h3>

<p align="center">
  CountLet keeps a timer in view while you work, shows where your screen time goes,<br>
  and helps you stop when you meant to. Free, open source and entirely on your computer.
</p>

<p align="center">
  <a href="../../releases/latest"><img src="docs/images/download.png" alt="Download for Windows 11" width="310"></a>
</p>

<p align="center">
  <a href="#see-it-in-action">See it in action</a> &nbsp;·&nbsp;
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#questions">Questions</a> &nbsp;·&nbsp;
  <a href="PRIVACY.md">Privacy</a>
</p>

## See it in action

<img src="docs/images/demo.gif" alt="The pill counts down, is dragged into a title bar and out again, becomes a disc, is paused, and shows that time is up" width="100%">

<p align="center">
  <a href="docs/images/walkthrough.mp4"><img src="docs/images/walkthrough.png" alt="Watch the walkthrough of every page, 74 seconds, without sound" width="70%"></a><br>
  <sub>Every page in 74 seconds, without sound</sub>
</p>

## Why CountLet

| | |
|---|---|
| **Always in view, never in the way** | A small pill or disc that fits into the empty part of a title bar. It fades when it would cover your work or a film. |
| **Honest about your time** | Time by app and by website, limits that you set, and an estimate of your sleep. No scores and no streaks. |
| **Private by design** | No account, no advertising, no analytics. CountLet doesn't connect to the internet, and tracking is off until you turn it on. |
| **Small** | One program of about 15 MB, with no browser engine inside. It installs without administrator rights. |

## Features

### A timer you can always see

<img src="docs/images/widget.png" alt="The pill shows the time, the disc shows a ring. Both in dark, light and paused" width="100%">

- **Timer or stopwatch**, as a pill with the time or a disc with a ring
- **Snaps to title bars and the taskbar**, and follows the window you switch to
- **Steps aside** when it covers your work or you watch something in full screen
- **Global shortcuts, click actions and alert sounds** that you can change

<img src="docs/images/settings.png" alt="General settings in the dark theme and shortcuts in the light theme" width="100%">

### See where your time went

<img src="docs/images/usage.png" alt="Usage report by app and by website" width="100%">

- **By app:** which one was in front, for how long, and how often you came back to it
- **By website**, with the optional browser extension: the name only, never the address
- **Never recorded:** window titles, file names, what you type or what is on your screen
- **Yours to control:** exclude apps and websites, pause tracking, choose how long data is kept, or delete all of it

### Breaks, limits and sleep

<img src="docs/images/health.png" alt="Reminders and the sleep report" width="100%">

- **Break and regular reminders** that wait for a good moment and stay quiet during calls and in full screen
- **Daily limits** for an app or a website
- **Sleep schedule** with a reminder at bedtime and an estimate of your last seven nights

### A pause screen that respects you

<img src="docs/images/pause.png" alt="The pause screen over an app and over a website" width="100%">

When a limit is reached, CountLet can notify you or cover that app or website, and make only that one quiet. Nothing is closed unless you choose it. Take 15 more minutes, or lift the limit for today if it is urgent.

### Ask your own AI app

"Where did my afternoon go?" If you allow it, an AI app on your computer that supports MCP can read your usage data and answer. It can't change anything. This is off until you turn it on, and websites need a separate permission. Many AI apps work in the cloud, so what yours reads can leave your computer.

## Install

1. Download `CountLet-Setup.exe` from the [latest release](../../releases/latest).
2. Open it. CountLet installs for your user account only.

You need Windows 11 on a 64-bit Intel or AMD computer. To remove CountLet, open **Settings > Apps > Installed apps** in Windows and choose **Uninstall**.

**Windows shows a warning?** Releases aren't [signed](docs/CODE_SIGNING.md) yet, so Windows may say that the publisher is unknown. Before you continue, check that your download is the real one. Its SHA-256 must match `SHA256SUMS.txt` in the release:

```powershell
Get-FileHash .\CountLet-Setup.exe
```

**Browser extension (optional).** In CountLet, open **Usage tracking**, turn on **Websites** and follow the steps shown there. It is tested with Chrome and Edge, and made for other browsers based on Chromium too. Firefox is experimental, and forgets the extension when it closes. CountLet brings the extension with it. It is also a separate download in the [latest release](../../releases/latest): unpack `CountLet-Extension-Chrome.zip` or `CountLet-Extension-Firefox.zip` and load that folder instead. It isn't in the browsers' stores yet.

## Controls

| | Running | Paused | Ready |
|---|---|---|---|
| Click | Restart | Resume | Start |
| Shift + Click | Pause | Restart | No action |
| Ctrl + Click | Stop | Stop | No action |
| Ctrl + Shift + Click | Quick panel | Quick panel | Quick panel |

| Shortcut, in any app | |
|---|---|
| <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd> | Start, pause or resume |
| <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>Backspace</kbd> | Stop |

You can change or clear both on the **Shortcuts** page, and add your own for Restart, Switch shape and Follow active window.

Drag CountLet to move it. Click its icon next to the clock for the quick panel, or right-click it for all settings.

## Questions

<details>
<summary><b>What does it cost?</b></summary>
<br>
Nothing. CountLet is free and open source, with no paid version and no advertising.
</details>

<details>
<summary><b>Can anyone else see my usage?</b></summary>
<br>
CountLet sends it to nobody. It is stored on your computer without encryption, so other programs that run under your Windows account could read it. The <a href="PRIVACY.md">privacy policy</a> lists everything that is stored.
</details>

<details>
<summary><b>An app stays silent after I used the pause screen</b></summary>
<br>
If an app at its limit doesn't react to Pause, CountLet mutes it and turns its sound on again afterwards. If that app closed by itself while it was muted, Windows remembers the mute. Open the app while CountLet is running, or right-click the speaker icon next to the clock, open the volume mixer and unmute the app there.
</details>

<details>
<summary><b>Can a website still play behind the pause screen?</b></summary>
<br>
The extension mutes its tabs, and other tabs play on. The video itself isn't paused.
</details>

<details>
<summary><b>Where are my files?</b></summary>
<br>
Settings are in <code>%APPDATA%\CountLet</code>. Usage data and the diagnostic log are in <code>%LOCALAPPDATA%\CountLet</code>. The uninstaller asks whether to delete them.
</details>

## For developers

Written in Rust with [Slint](https://slint.dev). [How much it uses](docs/PERFORMANCE.md) is measured on every release. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build and test CountLet, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) how it works and how it keeps your data safe. Please report security problems as described in [SECURITY.md](SECURITY.md).

## Code signing policy

[How releases are built, approved and signed](docs/CODE_SIGNING.md). CountLet will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. See also the [privacy policy](PRIVACY.md).

## License

Copyright 2026 Rushil Dharwal. CountLet's own code, icon, pictures and documents are licensed under the [Apache License 2.0](LICENSE).

The finished program contains [Slint](https://slint.dev), used under the GNU General Public License 3.0, so the program as a whole is distributed under [that license](LICENSE-GPL). The other libraries keep their own licenses: see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Windows is a trademark of Microsoft. Other product names belong to their owners. CountLet is an independent project and is not connected with them. The pictures show made-up data.
