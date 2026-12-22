# Usage tracking: design

Status: draft for review. Nothing here is built.

## 1. Purpose

Countlet can show how time on the computer is spent: which app was in front, for how long, and how often the user switched. If the user wants, an AI app on the same computer can read this and suggest better screen habits.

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
| Each time in front | From, until, and why it ended: switched, closed, away, locked, sleep, paused, tracking turned off, Countlet closed |
| Away time | No mouse or keyboard for 5 minutes (can be changed), counted from the last input. Not while the app in front plays sound, so watching a video is not away. The return is noticed within 10 seconds |

Switches, returns and the time between them are worked out from this, not saved twice.

Moving between two windows of the same app is not a switch. The taskbar, the Start menu and the Alt+Tab view are ignored, or every switch would count twice. The desktop is recorded as "Desktop".

### Optional details

Each has its own switch. All are off at first, and turning one on shows its warning, which the user must accept.

| Option | Saves | Warning |
|---|---|---|
| Clicks | The number of clicks in each app. Never where | "Countlet will receive all mouse input to count clicks. Some antivirus programs may object." |
| Websites | The site, such as `youtube.com`, and when it was in front. Never the full address, which can contain searches and private links | "The sites you visit can reveal health, money, beliefs and relationships." |
| Private windows | That a private or unknown browser window was in front, and for how long. **Never its site**, even when Websites is on | "This records that you used private browsing, and when." |
| File names and pages | The name of the open file, when the app shows it in its title, and the page number in SumatraPDF. Never the folder or contents | "File names can reveal work, clients and personal matters." |
| Window titles | The title as shown | "Titles can contain email subjects, names of people in chats and page titles. This is the most revealing option." |

Rules:
- If Countlet cannot tell whether a browser window is private, it saves it as "private or unknown", without a site.
- Turning an option off stops it at once and offers to delete what it saved.
- Never saved, with no option for it: typing, passwords, clipboard, screen pictures, the contents of pages, files or messages.

### Exceptions

- The user can except apps, and sites when Websites is on.
- An excepted app or site is never written down. The timeline shows a gap marked "not recorded", with no name.
- Adding one offers to delete its earlier data.

## 4. Data

- SQLite, one file in `%LOCALAPPDATA%\Countlet`, using the copy included in Windows (`winsqlite3.dll`). Measured: this adds about 15 KB to the program, against 1.7 MB for building SQLite in, and it is loaded only when tracking is used.
- Kept in memory and written about once a minute, and at pause, lock, sleep and quit. A crash loses at most the last minute.
- **Keep data for:** the user types any number of days, months or years, or chooses forever. One year at first. Older rows are deleted automatically. A shorter time asks first, because it deletes data at once.
- **Delete all data** empties and removes the file. Deleted rows are overwritten in the file, not only marked as free. An SSD or a backup may still hold older copies.
- Names of excepted apps are kept in the settings file, because Countlet must recognise them. They are never in the database.
- Not encrypted. Any program running as the same Windows user could read it, and could usually also get the key. The page says this plainly.

| Table | Columns |
|---|---|
| `app` | id, file, name |
| `run` | id, app, opened, closed |
| `focus` | start, stop, run (empty for "not recorded"), ended. Clicks are added with that option |
| `text` | id, kind (site, private, file, title), text. Each name is saved once |
| `detail` | start, stop, text, page. One row for each page or file, as these change while the app stays in front |

Measured with made-up data: 500 switches a day take 4 MB a year and 2,000 take 16 MB, without optional details.

## 5. AI access

- A separate switch, **off** at first, with this warning: "Most AI apps run in the cloud. What the AI reads leaves this computer."
- Works through MCP: the AI app starts `Countlet.exe --mcp`, which has no window, opens no network port, and ends with the AI app.
- The AI can read the full timeline and change nothing: the database is opened read-only.
- **Optional details are shared only if the user also ticks them for the AI**, one by one. Saving websites does not by itself show them to the AI.
- For screen-time guidance it also offers ready answers: time per app and per day, longest stretch without a break, use late at night, and number of switches per hour. These are facts from the timeline. Advice comes from the AI and is not medical advice.
- Text such as site names and titles comes from outside, so it is marked for the AI as data, not as instructions.
- The page shows when an AI last read the data.

## 6. Usage page

Today and the last 7 days: time per app, a timeline of the day, switches, and the longest stretch without a break. This works without any AI.

## 7. Websites: the browser extension

A small extension for Chrome, Edge, Brave and other Chromium browsers, and one for Firefox. The user installs it only if they want Websites.

- It tells Countlet the site of the tab in front, through the browser's own link to programs on the same computer (native messaging). It opens no network connection.
- **In:** the site's tab is the active tab of the browser window in front. **Out:** another site, another tab, leaving the browser, away, lock, sleep or closing. Tabs in the background are not counted.
- For each site this gives every in and out time, and from them the **total time** and the **number of switches** to it. Moving between pages of the same site is not a switch. Coming back from another site or app is.
- The browser shows its own permission question. It may say that the extension can read browsing history, because browsers have no smaller permission for knowing the site.
- Only the site is passed on. The extension drops the rest of the address before sending anything.
- Browsers keep extensions out of private windows unless the user allows them. Without that, the time is saved as "private or unknown".
- Without the extension Countlet saves only the browser's name, as for any other app.
- Installing: loaded by hand at no cost, or through the browser stores, which review it. Chrome asks a one-time developer fee.

## 8. How it works

- Windows reports when the front window changes, when a program ends and when the computer is locked. The tracker has its own thread, so it can never disturb the timer's movement. Nothing checks repeatedly, except: one timer for the moment the user would count as away, a look every 10 seconds while away, and a look at the page every 5 seconds while SumatraPDF is in front and that option is on. A page shown for less than 5 seconds can be missed.
- Clicks need raw mouse input. Measured: about 1% of one processor core while the mouse moves nonstop, nothing otherwise.
- File names come from window titles, with a rule for each known app. Only apps whose real titles were checked get a rule. For other apps nothing is saved. Tested with SumatraPDF: its title gives the file name, and its page box gives the page and the number of pages.

## 9. To test before building

1. The extension: what it costs, how quickly a site change arrives, and whether each browser keeps it alive.
2. Does Defender accept the program with click counting on?
3. The real memory of the tracker and of `--mcp`.

Estimates until then: 5 to 10 MB per browser for the extension, 2 to 5 MB for each connected AI app.

## 10. Order

1. Main switch, timeline, exceptions, database, deleting and keeping time, file names and pages.
2. Websites and private windows, with the browser extension.
3. Usage page.
4. AI access.
5. Clicks, then window titles.

## 11. Approaches considered

- **Totals only per hour:** 0.9 MB a year and less revealing, but the user wants opening, closing and returning. Not chosen.
- **Full timeline, private details optional:** chosen.
- **Reading the browser's address bar:** nothing to install, but it can fail with any browser update and cannot reliably tell private windows. Not chosen.
- **A browser extension for websites:** exact in and out times, with the browser's own permission. Chosen.
