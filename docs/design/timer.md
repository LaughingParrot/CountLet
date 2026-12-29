# CountLet: design

Date: 2026-12-22. Status: approved by the user on 2026-12-22.

**Since 1.1.0** the floating timer and stopwatch is called **TickLet**. Section 15 has everything that changed on 24 December 2026, and wins over the sections before it. "Widget" there means TickLet.

CountLet is a small floating timer and stopwatch for Windows. It stays above other windows as a **pill** (numbers) or a **disc** (ring), and can sit in the empty part of a title bar or the taskbar.

Pictures of the finished app are in `docs/images/`. Points marked **(my call)** were not discussed in detail and can be changed.

## 1. Purpose

- **Why:** to time yourself while working in other apps, without opening a clock app or losing sight of the time.
- **Success:** the time is visible at a glance, one click or shortcut controls it, movement is very smooth, and it never gets in the way.

**Goals**
- Start, pause, resume, restart and stop from the widget, from anywhere with shortcuts, or from the tray.
- Smooth animation and a professional look that is CountLet's own, not a copy of Windows Settings.
- Very little processor and memory use.

**Not included**
- Mac and Android. They are later ideas, so Windows code stays separate from the rest.
- Showing the time of day, several timers at once, history or statistics, accounts, or anything online. (Since 1.1.1, looking for updates is the one exception, and only after the user has agreed.)
- A show/hide button. The disc is the small form.
- See-through settings backgrounds (Mica), and guessing whether an app is "busy".

**It has failed if** it flickers, takes keyboard focus, hides something and will not move, jumps around often, or makes a game or video worse.

## 2. Approaches considered

| Approach | Trade-off |
|---|---|
| **Rust + Slint (chosen)** | Small and quick, no separate runtime to install, custom drawing suits the pill. Title bar and taskbar features need direct Windows calls. |
| C# with WPF | Mature on Windows, but needs .NET and usually uses more memory. |
| C# with WinUI 3 | Matches Windows 11, but small transparent always-on-top windows take more work, and it brings a larger runtime. |
| Tauri | Easy to style, but runs a web view, which is heavy for a tiny widget. |
| Flutter | Smooth, but transparent overlay windows on the desktop depend on add-ons, and the app is larger. |

The user asked for Rust + Slint, and it remains the best fit. Slint's free licence requires credit: a small "Made with Slint" About link goes on the Help and feedback page **(my call)**.

## 3. Shapes and time

- **Pill:** the time and a status dot.
- **Disc:** a ring for the time left, with the status dot in the centre. The moving end of the ring goes clockwise from 12, like a clock hand: a timer empties behind it and a stopwatch fills.
- **Icon:** a rounded square with the timer's ring at 65% left, which forms a C. The edge between its dark and white sides runs down from 12 and curves to the end of the ring, like an l: C and l for CountLet. Small sizes are drawn one by one.
- Shape in settings, a click action or a shortcut switches between them.

| Time | Shown as |
|---|---|
| 1 hour or more | `1:02:45` |
| 10 to 59 minutes | `24:18` |
| 1 to 9 minutes | `9:05` |
| Under a minute | `45 sec`, `7 sec` |

- Digits that change slide for about 0.32 s. The pill changes width smoothly.
- The right edge normally stays fixed. At the left end of the taskbar or the left edge of the screen, the left edge stays fixed instead.
- The ring turns red in the last 20% of a timer.
- Theme is System, Light or Dark.

**Colours:** green running, amber paused, grey ready, red time up.

**Hover icons:** the dot becomes the action a click would do, taking held keys into account. Restart is violet, pause amber, play blue, stop a red disc the same size as the dot, and settings a blue 12-tooth gear.

## 4. Modes

**Timer** counts down from a set duration, which starts at 25 minutes. Allowed range: 1 second to 99:59:59 **(my call)**.

**Stopwatch** counts up from `0 sec`. The user chooses how often it alerts, one minute at first. The ring fills once per interval; then the alert sound plays and the widget glows green for the alert duration, or until the next interval if that is sooner, while the stopwatch goes on. Missed intervals, for example during sleep, give one alert. A sound of None gives only the glow. Stop freezes the final time, and the next click starts from zero. The disc shows the final time in a small label below it.

Rules:
- Changing mode while running or paused asks first.
- In stopwatch mode, Duration becomes "Alert every". Both values are kept. The alert options apply to both modes. A new interval applies at once.
- A new duration set while running applies from the next start or restart **(my call)**.
- Time is measured against the real clock. If the computer sleeps past the end, the alert happens on waking **(my call)**.
- Quitting ends the current run. Settings and position are kept **(my call)**.

### Time is up

1. The chosen Windows sound plays and the widget pulses red for the alert duration (default 2 s, range 1 to 30 s). A shorter sound repeats and a longer one is cut **(my call)**.
2. The disc's ring breaks into waves: `((•))`.
3. The widget returns to Ready by itself, or, if the user has chosen **Restarts** on the TickLet page, a new run of the full length begins after the pulse. It stops by default. A break that the timer counts is never repeated. The banner then offers **Stop timer** instead of **Start again**. A click during the alert starts again. Stop, as a shortcut, a button or Ctrl + Click, ends the alert at once.

Alert sounds come from `C:\Windows\Media`. The default is Windows Notify Calendar, a soft chime that plays once in the default 2 s. There is a preview button, a Choose file button beside it, and a None option. The user can also choose any sound file (WAV, MP3, M4A, FLAC, WMA and others Windows can play). CountLet keeps its own copy of the first 30 seconds, so the original can be moved or deleted. If a sound is missing, the default plays instead.

## 5. Clicks

| | Running | Paused | Ready, stopped or time up |
|---|---|---|---|
| Click | Restart | Resume | Start |
| Shift + Click | Pause | Restart | "The timer isn't running" |
| Ctrl + Click | Stop | Stop | "The timer isn't running" |
| Ctrl + Shift + Click | Settings | Settings | Settings |

- "Settings" opens the quick panel (section 9).
- When there is nothing to do, the hover icon is grey. Clicking pulses the widget twice and shows the small message for about 2 s, below the widget, or above it at the bottom of the screen. If the user set another click to No Action, the message is "No action assigned" **(my call)**. Messages name the mode, for example "The stopwatch isn't running".
- Pressing and moving more than a few pixels is a drag, not a click.

**Customising**
- Every cell can be: Start, Resume, Pause, Restart, Stop, Switch Shape, Settings or No Action.
- "Click profile" is **Shared** or **Separate**, which has Timer and Stopwatch tabs.
- Switching to Separate copies the current profile. Going back asks which profile to keep if they differ.
- Changed cells have a green outline and each changed row has a reset arrow.
- Resets: "Reset Timer", "Reset Stopwatch" and "Reset both" when Separate, "Restore defaults" when Shared. Each offers Undo for a few seconds.
- The tray icon always opens the quick panel, so Settings can never be locked out.

## 6. Shortcuts

| Action | Default |
|---|---|
| Start / pause / resume | `Alt+1` |
| Restart | `Alt+2` |
| Stop | `Alt+3` |
| Switch Shape | `Alt+4` |
| Follow active window on/off | `Alt+5` |

Chosen by the user on 25 December 2026, for one hand and all five actions. In VS Code, Alt with a number opens a tab, which it no longer does while CountLet has these. Whoever never changed the defaults before gets the new ones.

- **Reset:** an arrow for each changed shortcut, and **Restore defaults** for all.
- **Clash:** the same shortcut twice is shown on both rows with a yellow warning and is not saved. So is one that another app has. It is saved as soon as nothing is in the way, so two actions can exchange theirs.
- **Leaving** the page or closing Settings then asks: change the shortcuts, or discard the edits.

Changed on 24 December 2026: before, all five were set and needed four keys each. The defaults avoid Ctrl+Alt, which types signs on many keyboard layouts, Alt with a letter, which opens menus, the number pad, and the Windows key, which belongs to Windows. They were checked against VS Code, Antigravity, their extensions and PowerToys. They work in any app and can be changed or cleared.

## 7. Position

**Since 1.4.2 there is one TickLet, and the user's own table decides where it is.** Where this differs from the text below, it counts:
- TickLet, its panel and its functions are always about the active app, wherever TickLet is.
- Floating by choice, or in the taskbar: the same place in every app.
- **Follow off:** it stays on its window. Covered: slide to free space there; none: the title bar of the window on top, on the same screen; if that has none, it floats. It returns when its place is visible, unless the user moved it. Window closed: it floats at the same place, or snaps if a title bar is near.
- **Follow on:** the title bar of the active app. Put on another window by hand, it stays there until another app is used. Without an active app it stays.
- **Full screen:** a visible title bar, else a visible taskbar if snapping there is on, else the corner farthest from the mouse at the start, faint. A corner chosen by dragging is kept for the app. Afterwards back to its place. A full screen on another screen changes nothing.
- **Floating because it must:** it stays exactly where it was in the title bar. Its older floating place counts only when snapping to title bars is turned off, or for By hand after No, because the spot was wrong then.
- **Settings:** whenever they come to the front, they hold TickLet: in their title bar if it was in one, else in the green header. Dragged out, it stays where it is dropped. When the user goes on, it returns to its place, or to the active app with Follow on.
- What covers it only for a moment, such as a menu, moves nothing.
- **By hand:** a dark see-through cover over the screens, without a picture. Only TickLet can be moved. A click or a key saves, Esc does not. Outside the title bar, nothing is saved. It does not start in full screen or during a call.

### Dragging
- It can be dragged from any point, and always stays fully on screen and on one monitor.
- It remembers its position. If a monitor or resolution changes, it moves to the nearest visible spot.
- It does not snap to plain screen edges.
- The very first position is the active window's title bar if it fits, otherwise the top right **(my call)**.

### Snap to title bar (default On)
To find free space in a window's title bar, CountLet:
1. looks at the pixels of the title bar for empty areas, and keeps nothing of the picture (changed on 2026-12-23: faster than UI Automation, works with more apps, and does not switch browsers into their slower accessibility mode);
2. asks Windows where the window buttons are;
3. finds the gaps, and uses the last spot chosen for that app or the nearest gap;
4. snaps only if it is sure. **Otherwise it stays where it is on the screen.**

Since 1.4.2, the height of a title bar is measured too, because Windows tells one that is too low for some apps. Dropping, staying and sliding use one measure, exact to the pixel: 8 px beside TickLet, or 2 px where there is little room. When something else takes its place, it slides to the nearest free one, then becomes a disc, and floats only if even that has no room. While it floats it goes on looking. A window that told before what is free and now has nothing is full; that is not the same as one that does not tell. Only the user turns an app to By hand: in the table, or with the check at "Fits here?". Each No there goes one step on and names the next: ask the window, positions, a picture, by hand, and then the first again.

An app such as Word may need seconds to answer after it was minimised. Nothing else is asked meanwhile, and what a slow app told last is used until it has answered again.

- Dragged near a title bar, TickLet itself is seen where it will land: in the free space nearest to the mouse, never over a search box or a button. A blue area around it marks that place. It slides along the bar, and pulling it down detaches it.
- In a low title bar it becomes a little smaller.
- In a narrow gap it becomes a disc, and returns to the chosen shape when there is room.
- It moves with its window.
- **Snapped look:** tinted and quiet, filling like a battery. Hover brings back the normal look. Time up is always fully visible.
- If the user pulls it off, it stays floating until it is dropped on a bar again **(my call)**.

### Follow active window (default On, needs Snap to title bar)
- **On:** it moves to each window the user switches to, after about 0.2 s of settling. Small pop-up dialogs are ignored.
- **No usable gap in the new window:** it stays at the same spot on the screen, even though that can be over the new window's title bar. It takes the floating look, no longer belongs to the old window, and the fading rules in section 8 apply. It snaps again at the next window with a suitable gap **(the details are my call; staying put is the user's decision)**.
- **Off:** it stays with its window, and stays visible if another window covers that one **(my call)**.
- If its window closes or is minimised and there is no other suitable window, it floats at the same spot of the screen.
- The shortcut shows "Following the active window" or "No longer following".

**Movement between windows:** it glides, in 0.2 to 0.38 s. If something in a title bar is in its way, it fades out beside that and fades in where the bar is free again. To another screen it slides up out of the old bar and down into the new one. It does not move if the spot is the same. It is instant if Windows animations are off.

### Snap to taskbar (default On)
- It finds free areas of the taskbar through UI Automation, becomes a disc in a narrow gap, and never covers icons, the tray or the clock.
- It stays there when the user switches windows, and hides together with an auto-hidden taskbar.
- When this is off, the widget stops just above the taskbar.
- **Flicker risk:** the taskbar may briefly cover it. First method: come back to the front when covered. If that flickers, second method: make the taskbar the owner of the widget's window. It is never placed inside the taskbar itself. If both fail, it sits just above the taskbar.

## 8. Staying out of the way

The main switch is **Avoid covering your work** (default On).

### When floating
- **Fade only (default):** it goes faint while the user works right beside it. Hover restores it.
- **Fade and move (optional, built last):** after several seconds of work right beside it, CountLet waits for a pause of about 2 s and then tries three ways in this order: free space in the title bar of the window (with Snap to title bar), the empty desktop beside the window, and the corner farthest from the mouse and the text cursor. Each can be turned off. It takes no picture for this. It fades out and in at the new spot. It does not move while the mouse is near, moves at most once per window, and a drag by the user always wins.

Both use only the positions of the mouse and text cursor. Keys typed are never read.

### In full screen
Only real full screen counts, such as a video, game or presentation. A maximised window does not.

With several monitors, these rules apply only when the full-screen app is on the same monitor as the widget. A full-screen video on another monitor changes nothing, and Follow active window does not pull the widget onto it **(my call)**.

- **Show faintly (default):** it fades after about 3 s, with no sliding digits or pop-ups, and never moves by itself.
  - The last 20% is red but still faint. Time up is fully visible with its sound.
  - Hover restores it, and shortcuts show it for about 1 s.
  - It remembers where it was dragged for each app. The first time, if it would be in the middle (the inner 80 % of the screen), it starts at the top right.
  - On leaving full screen, it returns to its snapped place.
- **Notify only (timer):** it hides until the end, then plays its sound and shows its own card: "Time is up: 25 min timer", with **Start again**. It is not a Windows notification (changed on 2026-12-23), because Windows 11 silences those in full screen. It is therefore not kept in the notification centre. A stopwatch stays faint instead.

**One-time message:** the first time a timer is running in full screen, CountLet asks "Only notify me when time is up?" with **Keep showing** and **Notify**. It closes after about 8 s if ignored, and is never shown again.

**Known limit:** some older games take over the screen completely, and CountLet cannot appear above them. It will not inject itself into games.

When Avoid covering your work is off, the widget stays fully visible everywhere, including full screen.

## 9. Tray, quick panel and settings

**Quick panel:** clicking the tray icon opens a small panel beside the tray. It has live status with pause, restart and stop, then Mode, Duration, Shape, Alert sound with preview, Snap to title bar, Follow active window, Usage tracking, today's usage ring while tracking is on, Advanced settings and Quit. Shortcuts are only on their settings page. It closes when the user clicks elsewhere **(my call)**.

**Right click:** a right click on the tray icon opens Advanced settings directly, or brings the open window to the front. There is no menu.

**Advanced settings:** a full window with a sidebar and solid background. Every page has the live status at the top, for example "24:18 left. Timer running, set to 40 minutes. Ends at 5:29 PM". It is green, amber, red or grey to match the state, and turns red near the end of a timer as the widget's ring does. The first sidebar heading is the current mode.

| Group | Page | Contents |
|---|---|---|
| Timer | General | Mode, Duration, Shape, Theme, Launch at startup (default Off) |
| Timer | Alerts | Alert sound, Alert duration |
| Widget | Position | Snap to title bar, Follow active window, Snap to taskbar, Avoid covering your work, When floating, In full screen |
| Controls | Shortcuts | A shortcut for each of the five actions |
| Controls | Click actions | The click table |
| Usage | Usage tracking, Usage report, AI access | See the usage tracking design |

- General and Alerts show the working widget: same time, clicks, hover icons and alert as on the desktop.
- While this window is open the widget on the desktop is hidden, because everything it shows is already there. It returns to exactly the same place when the window is closed, and also while it is minimised, so a running time is never out of sight.
- Changes apply at once; there is no Save button. Quit CountLet is at the bottom of the sidebar.
- Sub-options are greyed out when their main switch is off, and keep their values.
- Escape cancels every question and closes every list.

**App:** installed for the current user without administrator rights **(my call)**, listed in the Start menu, and only one copy runs. Opening it again pulses the existing widget, or brings the settings window to the front while that is open **(my call)**. Windows 11 is the supported version **(my call)**.

**Installer:** `CountLet-Setup.exe`, made with Inno Setup. Before replacing or removing the program it asks every running copy to save and end. Uninstalling takes back the entry for launch at startup and the entries for browsers, and asks whether to delete the settings and usage data too. No is the default, and a silent uninstall keeps them.

## 10. Structure

Three parts with clear borders:

1. **Timer core** (plain Rust): modes, states, time formats, click table and settings rules. It knows nothing about Windows or the screen, so it is fully covered by automatic tests.
2. **Interface** (Slint): pill, disc, quick panel and settings.
3. **Windows part:** window behaviour, shortcuts, tray, sounds, notifications, title bar and taskbar gaps, full-screen detection. The gap-finding calculation is kept separate so it can be tested with recorded layouts.

Rules:
- The widget never takes keyboard focus, and clicks on its transparent area go to the app below.
- Questions to other apps run in the background with a time limit, so a slow app cannot freeze CountLet.
- Settings are saved as one file in the user's app data folder. A damaged file is set aside and defaults are used **(my call)**.
- Per-app spots store only the program name and position. Nothing leaves the computer.

### Off means off
A feature that is switched off runs no checks, timers or Windows event listeners, and keeps no working memory. The Settings window's memory is released when it closes. Two things can remain: the feature's code in the program file, and shared Windows components already loaded, until CountLet restarts.

## 11. Limits to meet

These are targets, not measurements. **Smooth movement matters as much as low resource use.** Efficiency is improved as far as possible without making any animation less smooth.

| | Target |
|---|---|
| Animation and dragging | 60 frames per second, with no visible stutter |
| Response to a click or shortcut | under 50 ms |
| Processor, timer running | under 0.5% |
| Processor, ready | about 0% |
| Memory, Settings closed | under 60 MB |
| Installed size | 15 to 25 MB |

The screen is redrawn only when something visible changes. The quick panel and Settings are created when opened and released when closed.

**Drawing method:** the throwaway test compares Slint's graphics-card and processor drawing for smoothness, memory and processor use. Smoothness decides first; if both are equally smooth, the lighter one is used.

## 12. Checks

- Automatic tests for the timer core, time formats, click table, settings file and gap-finding.
- By hand: VS Code, Chrome, File Explorer, and SumatraPDF, which reports no title bar details and so must leave the widget where it is.
- Two monitors, different display scales, unplugging a monitor, an auto-hidden taskbar, restarting Explorer, sleep and wake.
- Full-screen video, a presentation and a borderless game.
- Each feature turned off, CountLet restarted, and its processor and memory use compared with the basic app.

Already checked on this computer: UI Automation read the taskbar in 98 ms and found free space, and read VS Code's title bar in 72 ms. Chrome had no wide gap in its title bar.

## 13. Build order

0. **Throwaway test:** install Rust, then try a see-through window, the tray panel, the widget above the taskbar, and both drawing methods. This settles the riskiest points first, and the test code is not kept.
1. Timer core, time formats, pill and disc.
2. Clicks, hover icons, messages and dragging.
3. Quick panel, settings, shortcuts, tray, sounds and themes.
4. Title bar snapping and Follow active window.
5. Taskbar snapping.
6. Fade, full screen and Notify only.
7. Installer and Start menu.
8. Fade and move.

If the test shows that a feature cannot work well, building stops there and the user decides what changes.

## 14. Left to the builder

Libraries, file layout, exact easing, pixel distances, fade strength, fallback sizes, installer tool, and the exact way each Windows check is made, as long as sections 10 and 11 hold.

## 15. Changes for 1.1.0 (24 December 2026)

Wished by the user, in a list of 31 points and one more. Details left open were settled by the builder.

### TickLet
- Has a switch. Off: nothing of it is on the screen, and no title bar is read. The timer still works from the quick panel, Settings and shortcuts, and its end is told by a sound and a card.
- While Settings is open, TickLet is in it (section 7). Its messages come out of it there. Dragged a little out of the green header, it is the floating one again. Before 1.4.2 there was a second one in the header.
- A new duration while a timer runs asks first: "Stop the current timer?". A new "Alert every" of the stopwatch acts at once.
- The button acts only near the dot. Each action has its own short animation.
- Clicks at first: click is Pause, Resume, Start. Shift is Restart. Ctrl is Stop. Ctrl + Shift opens the quick panel. Each column offers only actions that can do something there. Actions chosen earlier stay.
- "In full screen" does not depend on "Avoid covering your work". New choice: "Show normally". An app that keeps its title bar in full screen keeps TickLet in it.

### Alerts
Every alert goes through one gate. For each one, the user chooses:
- **Where:** in TickLet, as a small pill near the app, as a banner, or in the notification center of Windows. In TickLet: it grows to its free side for a moment, the time never moves, and afterwards it is exactly as before. Without room, or if TickLet is off or out of sight, the small pill is used.
- **Messages below TickLet:** what was told in TickLet also waits in a list, the newest first, at most five. The mouse on TickLet or on its text opens the list after 0.2 s, with the buttons of each message. It closes when the mouse leaves. A message waits 30 seconds at first, 5 seconds to 10 minutes, and never less than it is shown. An answer in one place counts for all. Not over a full-screen app.
- **Sound:** ten of CountLet's own, made by its own code (`tones.rs`), the sounds of Windows, a file, or none. Heard at once when chosen.
- How long it stays, and whether it may come during do not disturb. At first only "Time is up" may.

Do not disturb: for a time, in full screen, during calls, in games, and in apps of a list. A game is known by the folder that its shop has made, or because Windows reports a game in full screen. The list of the user always wins.

### Windows
- **General** is for the whole app: the rings of today, tiles for what CountLet does, theme, start with Windows, freeze.
- **Quick panel:** TickLet with its buttons, mode, duration, six tiles, today, and Settings, Shortcuts, Freeze.
- **Right click on the icon next to the clock:** a menu. This replaces the earlier decision against one.
- **Freeze** for a time: tracking, reminders, limits, focus and grayscale rest. A running timer goes on and is told. It survives a restart of CountLet.
- The switch of a whole page is a card at its top and looks different from other switches.
