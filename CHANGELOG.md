# Changelog

## 1.1.1

- CountLet can look for new versions. It asks you once, and without a yes it stays offline. It then asks GitHub when it opens and once a day, and tells you about a new version
- **Install updates automatically** on the General page installs it while no timer, break or focus runs and no window of CountLet is open. The download is checked first, and CountLet opens again by itself
- **Check now** looks at once, also if everything else is off
- TickLet has its usual size in the title bars of the Microsoft Store, File Explorer, PowerPoint and other apps with a tall bar. It was too small there and stuck to the top
- TickLet can be dragged while Task Manager or another app with administrator rights is in front. It stopped halfway there
- **Connect browsers** says that several can be connected together, and shows Firefox its own steps, with buttons for the right file. Its button led to the files for Chrome, which Firefox refuses
- Pages of Settings that are longer than the window show it
- Choose what the timer does when time is up: it stops, as before, or starts again by itself. You find it on the TickLet page
- New default shortcuts: Alt with 1 to start or pause, 2 to restart, 3 to stop, 4 to switch shape and 5 to follow the active window. You get them if you never changed yours
- Each shortcut can be reset by itself, and all of them together
- The same shortcut for two actions is shown with a yellow warning until you change one of them. CountLet asks before it discards one that is not saved
- Click actions show their keys in full
- An incognito window of Chrome or Brave is recognized from the start, also when no other window was used before
- "No website" in the usage report is now "New tab and other pages", which is what it is
- Texts no longer run under the buttons beside them
- A break that covers the screens now keeps the keyboard too. Alt+Tab, the Windows key and Alt+F4 do nothing until it is over, and then the app you used before has the keyboard again. Esc still skips the break
- A break that starts automatically is announced where you chose on the Alerts page, for example in TickLet, not always on a card
- The countdown before a break that starts automatically is yours to set, from 5 seconds to 5 minutes
- Point at TickLet to see the messages it has shown lately in a list below it, with their buttons. **Keep messages in TickLet** on the Alerts page sets for how long, from 5 seconds to 10 minutes
- What TickLet says is larger, glows softly when it appears, and stays easy to read when TickLet sits in a title bar
- CountLet is now licensed under the GNU General Public License 3.0. Earlier versions keep the Apache License 2.0

## 1.1.0

**TickLet**
- The floating timer and stopwatch now has a name, TickLet, and pages of its own. You can turn it off and use the rest of CountLet
- It stays on the desktop while Settings is open. Settings shows a second, working one, which can be dragged into the title bar of Settings
- The pill and disc change at once, also in a title bar
- Changing the duration of a running timer asks first
- New first click actions: a click pauses, Shift + Click restarts. Actions you chose yourself stay
- Its button reacts only near the dot, and each action has its own animation
- **In full screen** is an option of its own, with **Show normally** as a new choice. It also stays in the title bar of apps that keep one in full screen

**Alerts**
- One page for every alert: how it appears, how it sounds, how long it stays, and whether it may disturb you
- Ten new sounds. A sound is played as soon as you choose it
- Do not disturb for games, for the apps you list, and for a time of your own

**Usage**
- The report is up to date while you look at it, and opens to the websites of each browser
- Click an app in the ring to see it in the report
- Private windows are listed as apps, such as "Incognito (Chrome)". Firefox and Edge need no extension for that. Time saved earlier as "private or unknown" is shown as private
- Count a part of a website by itself, such as `video.example/shorts`
- See the saved data row by row, and save a copy as CSV
- Pause tracking for a time of your own

**Health**
- Focus: name what you want to use, and be reminded when you drift away
- Breaks can cover every screen, pause what plays, and start by themselves. Their length and the time between them are yours to set
- A break reminder that you ignore comes again
- Limits for any app you browse to and any website you type, also for a part of one. A website keeps to its own limit and to that of the browser
- The pause screen stays on its window when you use another app
- The message about the time spent is smaller and can be moved, or appear inside TickLet
- Grayscale at bedtime

**Everywhere**
- New General page and quick panel, and a menu on the icon next to the clock
- Freeze CountLet for a while
- The browser extension can add your usage to a chat on claude.ai, ChatGPT or Gemini. You see the text first and send it yourself

## 1.0.1

- Do not disturb now also notices calls on newer versions of Windows 11
- The list of websites is up to date right after you delete saved websites
- The browser extension is also a download of its own, for Chrome, Edge and other browsers based on Chromium, and for Firefox

## 1.0.0

The first release.

- Timer and stopwatch as a floating pill or disc, with your own shortcuts, click actions and alert sound
- Snaps to title bars and the taskbar, follows the active window and steps aside
- Usage tracking by app, and by website with the browser extension, with exclusion rules
- Break reminders, regular reminders, daily limits, pause screen and sleep schedule
- Read-only access for AI apps that support MCP
- Component status, diagnostic log and reports that you check before you share them
