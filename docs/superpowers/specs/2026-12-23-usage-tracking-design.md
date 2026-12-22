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
| App name | The program's name only. Never its folder, which can contain the Windows user name |
| Opened and closed | Only for apps that came to the front at least once. Background programs are never recorded |
| Each time in front | From, until, and why it ended: switched, closed, away, locked, sleep, paused |
| Away time | No mouse or keyboard for 5 minutes (can be changed), counted from the last input |

Switches, returns and the time between them are worked out from this, not saved twice.

### Optional details

Each has its own switch. All are off at first, and turning one on shows its warning, which the user must accept.

| Option | Saves | Warning |
|---|---|---|
| Clicks | The number of clicks in each app. Never where | "Countlet will receive all mouse input to count clicks. Some antivirus programs may object." |
| Websites | The site, such as `youtube.com`. Never the full address, which can contain searches and private links | "The sites you visit can reveal health, money, beliefs and relationships." |
| Private windows | That a private browser window was in front, and for how long. **Never its site**, even when Websites is on | "This records that you used private browsing, and when." |
| File names | The name of the open file, when the app shows it in its title. Never the folder or contents | "File names can reveal work, clients and personal matters." |
| Window titles | The title as shown | "Titles can contain email subjects, names of people in chats and page titles. This is the most revealing option." |

Rules:
- If Countlet cannot tell whether a browser window is private, it treats it as private.
- Turning an option off stops it at once and offers to delete what it saved.
- Never saved, with no option for it: typing, passwords, clipboard, screen pictures, the contents of pages, files or messages.

### Exceptions

- The user can except apps, and sites when Websites is on.
- An excepted app or site is never written down. The timeline shows a gap marked "not recorded", with no name.
- Adding one offers to delete its earlier data.

## 4. Data

- SQLite, one file in `%LOCALAPPDATA%\Countlet`, using the copy included in Windows (`winsqlite3.dll`), so nothing is added to the program.
- Kept in memory and written about once a minute, and at pause, lock, sleep and quit. A crash loses at most the last minute.
- **Keep data for:** the user types any number of days, months or years, or chooses forever. One year at first. Older rows are deleted automatically. A shorter time asks first, because it deletes data at once.
- **Delete all data** removes the file. Deleted rows are overwritten, not only marked as free.
- Not encrypted. Any program running as the same Windows user could read it, and could usually also get the key. The page says this plainly.

| Table | Columns |
|---|---|
| `app` | id, name |
| `run` | id, app, opened, closed |
| `focus` | start, stop, run (empty for "not recorded"), ended, clicks |
| `text` | id, kind (site, private, file, title), text. Each name is saved once |
| `detail` | start, stop, text. One row for each page or file, as these change while the app stays in front |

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

## 7. How it works

- Windows reports when the front window changes, when a program ends and when the computer is locked. Nothing checks repeatedly, except one look a minute at the last input time, for away time.
- Clicks need raw mouse input. Measured: about 1% of one processor core while the mouse moves nonstop, nothing otherwise.
- Websites need a look at the browser's address bar when the browser is in front and its title changes, in the background and with a time limit. If it fails, only the browser's name is saved.
- File names come from window titles, with a rule for each known app. For other apps nothing is saved.

## 8. To test before building

1. Can the address and a private window be recognised reliably in Chrome, Edge, Brave and Firefox, and what does each look cost?
2. Does Defender accept the program with click counting on?
3. The real memory of the tracker and of `--mcp`.
4. Whether reading the address makes the browser itself slower or larger. Browsers can switch on extra accessibility work when another program reads them.

If a private window cannot be recognised in a browser, Websites is not offered for that browser.

## 9. Order

1. Main switch, timeline, exceptions, database, deleting and keeping time.
2. Usage page.
3. AI access.
4. Optional details, one at a time: clicks, websites and private windows, file names, window titles.

## 10. Approaches considered

- **Totals only per hour:** 0.9 MB a year and less revealing, but the user wants opening, closing and returning. Not chosen.
- **Full timeline, private details optional:** chosen.
- **A browser extension for websites:** more exact, but one more thing to install in each browser. Kept as a fallback if the address bar cannot be read reliably.
