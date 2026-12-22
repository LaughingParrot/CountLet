# Focus module: design

Status: replaced by `2026-12-23-usage-tracking-design.md`. Kept only as a record; do not build from it.

## 1. What it is for

Countlet can record which app is in front and for how long, so the user can see where their time goes. If the user wants, an AI on the laptop can read that record and suggest healthier screen habits.

**Goals:** a complete timeline for each app; nothing about what is inside an app; the user decides what is recorded and what an AI may read; no cost that can be noticed.

**Not goals:** reading content, watching other people, blocking apps, sending data anywhere by itself, medical advice.

## 2. What is recorded

- **App opened and closed.** Only apps that come to the front are recorded. The opening time is when the program started.
- **Each time in front:** from, until, and why it ended: switched, closed, away, locked or paused.
- **Came back:** worked out from the timeline, with the time since the app was last in front.
- **Clicks per time in front:** a separate option, off by default.
- **Away:** no mouse or keyboard use for 5 minutes, a locked screen, or sleep. Away time is not counted for any app **(my call)**.

**Never recorded:** window titles, file names, web addresses, typing, screen contents, click positions, and program folders, which can contain the Windows user name.

All websites therefore count as the browser. Private browsing cannot be told apart from normal browsing.

## 3. What the user controls

A new Settings group, **Focus**:

| Setting | Default |
|---|---|
| Record app usage | Off |
| Count clicks | Off |
| Exceptions | Empty |
| Keep data for: 1 month, 3 months, 1 year, always | 1 year **(my call)** |
| AI access | Off |
| Pause recording, Delete all data | Buttons |

**Exceptions:** the user picks from recent apps or chooses a program file. An excepted app is never written to the database. Its time is a gap marked "not recorded", without a name. Adding an app offers to delete its past data.

**Usage page:** time per app for today and other days, switches, and the longest stretch without a break.

## 4. AI access

It is the user's choice, in three levels:

| Level | What the AI can read |
|---|---|
| Off | Nothing |
| Totals | Time, switches and clicks per app and day |
| Full timeline | Everything in the database |

- Choosing Totals or Full timeline shows one plain notice first: most AI apps run in the cloud, so what the AI reads leaves the PC, and a full timeline shows a daily routine.
- **Screen-time guidance:** a separate switch, off by default. With it on, the AI also gets a ready summary: time per day, longest stretch without a break, number of breaks, late-evening use, switches per hour, and the change from the week before. The AI uses it for suggestions when the user asks. Countlet itself gives no health advice, and suggestions are not medical advice.
- The AI can only read. It cannot change or delete data, or see excepted apps, which are not there.
- Turning access off applies from the next request, also for an AI that is already connected.
- The page shows when an AI last read data **(my call)**.

**How it connects:** through MCP. The AI app starts `Countlet.exe --mcp`, which has no window, opens no network port, and ends with the AI app. It works even when the widget is not running.

## 5. How it is built

- **Database:** one SQLite file in `%APPDATA%\Countlet`, using the SQLite that is part of Windows.
- **Tables:** apps (name), runs (opened, closed), times in front (from, until, reason, clicks).
- **Switches and closing:** Windows reports both. Nothing is checked in a loop.
- **Clicks:** need a mouse listener for all apps, which exists only while Count clicks is on.
- **Saving:** in batches about once a minute, and at quit, sign-out, lock and sleep. A crash loses at most the last minute.
- **Off means off:** with recording off there are no listeners, timers or open files.
- **A damaged database** is set aside and a new one started, as with the settings file.
- **Clock changes:** lengths use a steady clock, so a changed system time cannot give wrong or negative times.

### Approaches considered

| Approach | For | Against |
|---|---|---|
| **SQLite in Windows (chosen)** | Adds almost nothing to the app; quick questions over a year; safe with two programs reading | Depends on a Windows file |
| SQLite inside Countlet | Always the same version | Makes the app file larger |
| Plain text files | Simple | Slow over long periods; harder to delete one app |

| Approach | For | Against |
|---|---|---|
| **MCP in the same program (chosen)** | One file to install; runs only when needed | A second copy runs while an AI is connected |
| MCP inside the running widget | One process | Needs an open port; stops when the widget quits |

## 6. Footprint

| | Value |
|---|---|
| Processor, following switches | Too small to measure (test program, 8 s) |
| Processor, click counting with the mouse moving without pause | About 1% of one core (test program) |
| Memory for recording | Under 0.5 MB (estimate) |
| Memory for each connected AI | 2 to 5 MB (estimate) |
| Database, 500 switches a day | 4 MB a year (measured with made-up data) |
| Database, 2,000 switches a day | 16 MB a year (measured with made-up data) |
| App file | Under 1 MB more (estimate) |

The estimates are measured again on the finished module.

## 7. Known limits

- Any program running under the same Windows account could open the database file. Encryption would help little, because such a program could usually get the key too.
- An antivirus may be wary of an app that watches clicks. Click counting is optional for that reason too.

## 8. Order of work

1. Timeline rules, tested without Windows: switching, away, exceptions, clock changes.
2. Recording and the database.
3. The Focus settings and the usage page.
4. Click counting.
5. AI access through MCP, then screen-time guidance.
6. Tests: crash, sign-out, sleep, damaged file, exceptions never written, off means off, and footprint.
