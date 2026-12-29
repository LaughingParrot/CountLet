# Usage tracking: design

Status: approved by the user on 2026-12-23.

Changed on 24 December 2026 for 1.1.0, see [section 12](#12-changes-for-110-24-december-2026). Where they differ, section 12 is right.

## 1. Purpose

CountLet can show how time on the computer is spent: which app was in front, for how long, and how many times the user came to it. If the user wants, an AI app on the same computer can read this and suggest better screen habits.

**Goals:** an exact timeline, almost no cost while running, and every kind of private detail left to the user's choice.

**Not goals:** watching other people, reading what is inside windows, sending anything anywhere by itself, medical advice.

## 2. The main switch

- **Usage tracking** is the first switch on its own settings page, and is also in the quick panel. It is **off** at first.
- Off means off: no event listeners, timers, database or working memory. Data saved earlier stays until the user deletes it.
- While it is on, the tray icon's tooltip says so. **Pause** stops it for an hour or until tomorrow.
- Every other option on the page is greyed out while the main switch is off, and keeps its value.

## 3. What is saved

### Always, while tracking is on

| Fact | Notes |
|---|---|
| App name | The program's file name and its display name, such as `chrome.exe` and Google Chrome. Never its folder, which can contain the Windows user name |
| Opened and closed | The program's start and end, only for apps that came to the front at least once. Background programs are never recorded. An app that stays in the tray after its window is closed counts as open until it ends |
| Each time in front | From, until, and why it ended: switched, closed, away, locked, sleep, paused, tracking turned off, CountLet closed |
| Away time | No mouse or keyboard for 5 minutes (can be changed), counted from the last input. Not while the app in front plays sound, so watching a video is not away. The return is noticed within 10 seconds |
| Lock and sleep | When the computer was locked and unlocked, and when it went to sleep and woke up. No app gets time in between. If CountLet ended meanwhile, the end is not known |

**Visits** is how many times the user came to an app. Visits, returns and the time between them are worked out from this, not saved twice, and there is no option for them. Mouse clicks are never counted. Coming back to the same app after being away, locked or asleep, or after a pause, is not a new visit.

Moving between two windows of the same app is not a visit. The taskbar, the Start menu and the Alt+Tab view are ignored, or every switch would count twice. The desktop is recorded as "Desktop".

### Inside an app: only through extensions

Decided on 2026-12-23: CountLet itself records apps, not what is open in them. It never reads window titles or looks for documents. Files, pages and sites are the work of extensions made for one program each. The browser extension is the first. Others, such as one for a PDF reader, can follow.

### Optional details

Each has its own switch. All are off at first, and turning one on shows its warning, which the user must accept.

| Option | Saves | Warning |
|---|---|---|
| Websites | The site, such as `youtube.com`, and when it was in front. Never the full address, which can contain searches and private links | "The sites you visit can reveal health, money, beliefs and relationships." |
| Private windows | That a private or unknown browser window was in front, and for how long. **Never its site**, even when Websites is on | "This records that you used private browsing, and when." |

Rules:
- If CountLet cannot tell whether a browser window is private, it saves it as "private or unknown", without a site. That is decided after the extension has not seen the window for 1 second, and counts from the moment the window came to the front.
- Turning an option off stops it at once and offers to delete what it saved.
- Never saved, with no option for it: mouse clicks, typing, passwords, clipboard, screen pictures, the contents of pages, files or messages.

### Exceptions

- The user can except apps, and sites when Websites is on.
- An excepted app or site is never written down. For an app, the timeline shows a gap marked "not recorded", with no name. For a site nothing is noted at all; the browser's own time stays.
- An excepted site covers everything below it: `bank.com` also covers `online.bank.com`.
- What is excepted vanishes from the rings, the report and AI access at once, even if its earlier data is kept.
- Time in excepted apps still counts as time at the computer for "longest without a break". A break is 5 minutes without use.
- Adding one offers to delete its earlier data.

## 4. Data

- SQLite, one file in `%LOCALAPPDATA%\CountLet`, using the copy included in Windows (`winsqlite3.dll`). Measured: this adds about 15 KB to the program, against 1.7 MB for building SQLite in, and it is loaded only when tracking is used.
- Kept in memory and written about once a minute, and at pause, lock, sleep and quit. A crash loses at most the last minute.
- **Keep data for:** the user types any number of days, months or years, or chooses forever. One year at first. Older rows are deleted automatically. A shorter time asks first, because it deletes data at once.
- **Delete all data** empties and removes the file. Deleted rows are overwritten in the file, not only marked as free. An SSD or a backup may still hold older copies.
- Names of excepted apps are kept in the settings file, because CountLet must recognise them. They are never in the database.
- Not encrypted. Any program running as the same Windows user could read it, and could usually also get the key. The page says this plainly.

| Table | Columns |
|---|---|
| `app` | id, file, name |
| `run` | id, app, opened, closed |
| `focus` | start, stop, run (empty for "not recorded"), ended |
| `text` | id, kind (site, private, or what a later extension reports), text. Each name is saved once |
| `break` | kind (locked, sleep), start, stop (empty if not known) |
| `detail` | start, stop, text, page (not used yet). Filled only by extensions. One row for each page or file, as these change while the app stays in front |

Measured with made-up data: 500 switches a day take 4 MB a year and 2,000 take 16 MB, without optional details.

## 5. AI access

- A separate switch, **off** at first, with this warning: "Most AI apps run in the cloud. What the AI reads leaves this computer."
- Works through MCP: the AI app starts `CountLet.exe --mcp`, which has no window, opens no network port, and ends with the AI app.
- The AI can read the full timeline and change nothing: the database is opened read-only.
- **Optional details are shared only if the user also ticks them for the AI**, one by one. Saving websites does not by itself show them to the AI.
- For screen-time guidance it also offers ready answers: time per app and per day, longest stretch without a break, use late at night, and number of visits per hour. These are facts from the timeline. Advice comes from the AI and is not medical advice.
- Text such as site names and titles comes from outside, so it is marked for the AI as data, not as instructions.
- The page shows when an AI last read the data. That time is a small file beside the database, because the reading program must change neither the database nor the settings.
- Switching anything off works at the next question, without restarting the AI app.
- Turning off the saving of a detail also turns off sharing it, so saving it again later does not share it silently.
- Two tools: `usage_summary` (up to 92 days) and `usage_timeline` (up to 31 days, in parts). A third, `health_summary` (up to 31 days), is offered only while **Sleep, breaks and limits** is shared.
- **Copy setup** gives the entry that AI apps with a settings file want.

## 6. Rings and Usage report

**Usage report**, a settings page: today and the last 7 days, with time and visits per app, a timeline of the day, and the longest stretch without a break. This works without any AI.

**Rings of today**, only while tracking is on:

- The quick panel has one ring, for time, in place of the shortcuts. Names and times are beside it.
- The General page has two rings, for time and for visits, with one list of names between them, beside the working widget.
- Slices go clockwise from the top, largest first: the top 5 apps, then a grey "Other", always last.
- An app has the same colour in both rings and in the report, whatever its place.
- Pointing at a slice, or at its name, shows the app's time, share and visits. For a browser with Websites on, it also shows the top 3 sites, never more than the browser's own time.
- A click anywhere in the ring area opens Usage report. The area can also be reached and opened with the keyboard.
- With tracking off the ring area is gone and the panel is shorter. While paused it stays, marked "Paused".

| Situation | What happens |
|---|---|
| No usage today | Empty ring, "Nothing yet today" |
| One app | One full ring |
| Long name | Shortened with "…" |
| Midnight | Today starts again. A period across midnight is split between the days |
| New data while pointing | Slices stay still until the mouse leaves |
| App excepted or its data deleted | Gone from the rings at once |
| Database damaged, locked or missing, disk full | "Usage can't be read". The timer is not affected |
| Slow reading | The panel opens at once and the ring fills in after |
| Small screen | The panel stays fully on the screen |

The rings are read on the usage thread and refreshed only while they are visible.

## 7. Websites: the browser extension

A small extension for Chrome, Edge, Brave and other Chromium browsers, and one for Firefox. The user installs it only if they want Websites.

- It tells CountLet the site of the tab in front, through the browser's own link to programs on the same computer (native messaging). It opens no network connection.
- **In:** the site's tab is the active tab of the browser window in front. **Out:** another site, another tab, leaving the browser, away, lock, sleep or closing. Tabs in the background are not counted.
- For each site this gives every in and out time, and from them the **total time** and the **number of visits** to it. Moving between pages of the same site is not a visit. Coming back from another site or app is.
- The browser shows its own permission question. It may say that the extension can read browsing history, because browsers have no smaller permission for knowing the site.
- The browser starts `CountLet.exe` once more as a link without a window. It hands the site to the running CountLet by a window message. If CountLet is not running, the link waits.
- CountLet asks the extension each time a browser window comes to the front, because browsers do not always report that. An earlier answer is never used for another window.
- Browsers can start CountLet only while Websites or Private windows is on. Otherwise its entry in the browser's part of the registry is removed.
- Only the site is passed on. The extension drops the rest of the address before sending anything.
- Browsers keep extensions out of private windows unless the user allows them. Without that, the time is saved as "private or unknown".
- Without the extension CountLet saves only the browser's name, as for any other app.
- Installing: for now loaded by hand from a folder that CountLet writes ("Load unpacked" in Chromium browsers). The browser stores review extensions, and Chrome asks a one-time developer fee. Firefox forgets an extension loaded by hand when it closes, until Mozilla has signed it.

## 8. How it works

- Windows reports when the front window changes, when a program ends and when the computer is locked. The tracker has its own thread, so it can never disturb the timer's movement. Nothing checks repeatedly, except: one timer for the moment the user would count as away, and a look every 10 seconds while away.

## 9. To test before building

1. The extension: what it costs, how quickly a site change arrives, and whether each browser keeps it alive.
2. The real memory of the tracker and of `--mcp`.

Measured on 2026-12-23 for step 1: tracking adds 0.3 MB of memory, no processor time that could be measured, and about 0.1 MB of disk writes in the first minute. 200 app changes in 15 seconds cost 0.11 seconds of processor time. The program grew by 0.5 MB.

Estimates until then: 5 to 10 MB per browser for the extension, 2 to 5 MB for each connected AI app.

## 10. Order

1. Main switch, timeline, exceptions, database, deleting and keeping time.
2. Rings and Usage report.
3. Websites and private windows, with the browser extension.
4. AI access.
5. Extensions for other programs, one at a time.

## 11. Approaches considered

- **Totals only per hour:** 0.9 MB a year and less revealing, but the user wants opening, closing and returning. Not chosen.
- **Full timeline, private details optional:** chosen.
- **Reading the browser's address bar:** nothing to install, but it can fail with any browser update and cannot reliably tell private windows. Not chosen.
- **A browser extension for websites:** exact in and out times, with the browser's own permission. Chosen.

## 12. Changes for 1.1.0 (24 December 2026)

- **Up to date:** ring, report and page ask again each second while they are in view, and not at all otherwise.
- **Private windows** are apps of their own, named as the browser names them: "Incognito (Chrome)", "InPrivate (Edge)", "Private Window (Firefox)". Windows itself shows those of Edge (title) and Firefox (taskbar group). Both are looked at and forgotten. Chrome and Brave need the extension. "Private or unknown" is gone: what is unknown counts as the browser. The extension belongs to the profile whose windows it has told of. Before the first one, all windows of the browser are looked at: if they are of one profile, that is it.
- **Report:** a browser opens to its websites. A click in the ring opens that app there. What is left of the browser's time is "New tab and other pages".
- **Parts of a website:** the user can name addresses such as `video.example/shorts`. The extension compares them itself and sends only the named part. They are saved, but never shown to AI apps.
- **View data:** every table and column as it is saved, 50 rows at a time, with a copy as CSV.
- **Pause** also for a time of the user's own.
- **Add to chat:** on claude.ai, chatgpt.com and gemini.google.com the small window of the extension shows the usage of today, the last 7 days or one day as text, and puts it into the message box. The site can read the inserted text before the user presses Send. It asks for no lasting access to those websites (`activeTab`), checks the draft locally to confirm insertion, and gets the same as an AI app under the same switches. An online relay for MCP was considered and dropped: nothing of CountLet goes online.

### Browsers, changed for 1.2.0

- **Private windows** are recognized by the extension, and only where the user has allowed it in private windows. CountLet no longer guesses from the title or from a window that the extension does not see. Firefox is the exception: it forgets the unsigned extension each time it closes, so its taskbar group still counts.
- **Report:** private time belongs to its browser. An opened browser shows **Websites**, **Browser pages**, **Private windows** and **Miscellaneous**, each only if there is time in it. A browser without the extension has only its total.
- **Browser pages:** the extension sends the first word of an address such as `chrome://downloads`. One list of words for all browsers (`countlet-core/src/pages.rs`) puts them into New tab, Settings, History, Downloads, Bookmarks and Extensions. Technical pages are Miscellaneous.
- **Unknown words:** the extension asks in its own small window, never CountLet. A number on its icon waits, and the question opens by itself once, after 10 seconds on that page. The word is saved as it is and sorted when it is read, so an answer also changes earlier days.
