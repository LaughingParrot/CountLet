# Changelog

## 1.4.3

- What TickLet says and TickLet itself are one piece again, with the same ground and no edge between them. In the taskbar the message no longer covers the time
- If the free space in a title bar changes while TickLet says something, the message changes with it and covers nothing beside it
- "The timer isn't running" no longer covers a message of TickLet
- During **Do not disturb**, "Browser not connected" is no longer lost, and the result of an update waits. Both come afterwards
- The time limit for **Private browsing** is set in one place only

## 1.4.2

**One TickLet**
- There is only one TickLet now. While the settings are open it is in them: in their title bar if it was in one before, otherwise at its place in the green header. Drag it out if you want it elsewhere. When you go on to another app, it returns to where it was, or with **Follow active window** to the title bar of that app
- With **Follow active window** off, TickLet stays with its window. If its place gets covered, it slides to a free one in the same title bar, then goes to the window on top, and returns as soon as its own place is visible again
- **In full screen**, TickLet goes into the title bar if one is visible, else into the taskbar if that is visible, else into the corner farthest from the mouse, where it goes faint. Afterwards it returns to its place
- **By hand** in the list of apps now lets you do it: the settings step aside, the app comes to the front, the screen goes darker, and only TickLet can be moved. Click anywhere or press a key to save, or Esc to change nothing. If the app is not open, this starts when you next use it
- When there is no free space where you drop TickLet, it floats and says so

**Browsers and private windows**
- All browsers on this computer are in the lists by themselves, for time limits and for private browsing. Where private windows need the browser extension, it says "not connected" until you have connected it

**How TickLet moves**
- It glides to its new place instead of jumping there
- It never passes over a search box or a button in a title bar. By itself it fades out beside it and fades in on the other side. In your hand it stays in the free space nearest to the mouse, and the blue area around it shows where it lands when you let go
- When it has to float, it stays where it is. It no longer goes to its older floating place, whether the next app has no room for it or its window is minimised or closed
- Dropping it on a title bar without room no longer turns off **Follow active window**
- It is back in Word at once after you minimise and open it. It used to take up to four seconds. Windows Search no longer moves it away
- **Fits here?** goes one step further with each No and names the next one: ask the window, the positions of its buttons, a picture, by hand, and then from the beginning. It works while TickLet floats over a title bar too
- When the settings come to the front, TickLet goes into them, also if they were open already

**Snapping**
- TickLet sits in the middle of higher title bars too, such as those of Word and the Microsoft Store. It was too high and too small there, also where you had put it by hand
- **Ask the window** works in Word, Excel, PowerPoint and the Microsoft Store as well. They can't be asked like other apps, so they give the positions of their buttons instead
- A place that you choose **by hand** is always kept, even if **Remember my places** is off
- When a screen is connected again, TickLet returns to its place there
- A tool that lays a large, mostly invisible window over the screen no longer keeps TickLet out of the title bars under it. Only the part of it that can be seen counts now. The control bar of ChatGPT is one such tool

**Also**
- After a start, a break that was due could say for a moment that it waits for the end of a call, although there was none
- **Esc** closes the panel around TickLet. The panel leaves the keyboard to the app you use, so the key used to go to that app instead
- With **Scroll to change the time**, the duration in the settings and in the quick panel follows the wheel while a timer runs too, and the next run has that length. The length of a break stays as it was
- TickLet in the taskbar no longer flickers when a screenshot tool closes. Windows lifts the taskbar over it at that moment, and TickLet is now back before the next picture is drawn
- **Add a time limit**: the field for a website address has a line of its own and no longer covers the Private browsing tab
- **Private browsing** can have a time limit for each browser, or one for all browsers together. The list of limits names which it is
- **Fade and move** shows the three ways it moves, in their order: into the title bar, beside the window, into the far corner. Turn each of them on or off on the Position page
- **Snapping when tabs come and go**: TickLet slides to the nearest free place and floats only if there is no room at all. In a narrow gap it first gets a little smaller, then becomes a disc, then a smaller disc. With more room it is as large as before. It no longer stays on top of a new tab, and it snaps again as soon as there is room
- A small gap that is just large enough can be used too. Before, TickLet could stay in one but could not be dropped there
- **Fits here?** in the panel around TickLet is also there while it floats over a title bar. The check puts it right there
- Dropping TickLet no longer changes an app to **By hand**. Only you choose that
- **Snapping in each app**: no app is listed twice any more, and another way counts at once
- **In a call** in the quick panel now counts until you turn it off, also on a computer whose sound can't be read. It used to end after 10 minutes there
- A media player that hangs no longer keeps other apps muted when a call begins during a break
- When CountLet is opened again during a call on a website, the browser extension tells it about the call again
- Turning tracking or alerts on for a part of a website, such as online.bank.example, no longer removes your rule for the whole website
- **Remember my places** and **Forget** now also count for places over full screen apps, and the list of apps shows those too
- The blue area no longer stays on the screen when a call begins while you place TickLet by hand
- Dropped quickly on a title bar, TickLet waits until it knows it, instead of saying at once that there is no room
- Closing the quick panel no longer empties the table of saved data in the settings
- **Add to chat** keeps working after a date that was typed only in part, and opening the extension on a website with a one-word name no longer stops its time
- Changing the time at the very moment the timer ends no longer swallows the alert
- Lines of the diagnostic log are deleted after 14 days also while CountLet stays open
- Screen readers can press buttons such as **Save** and **Add limit**, and know the names of all switches

## 1.4.0

**TickLet**
- While TickLet runs, it pulses softly like a light bulb: the digits or the ring turn green, grow a little and shine. It keeps still when Windows shows no animations. Only the filled part of the ring and of the Battery pill shines, so the empty part stays easy to see
- Choose the **Background** of TickLet and its messages: six pairs of colors, each with one for the dark and one for the light theme, or like the theme, which it is at first. For a color of your own, a window shows both themes side by side, and you choose for each of them
- TickLet can count down to the **next reminder** or the **next break** instead of a timer. Choose it under Mode, on the TickLet page or in the quick panel. A timer that you start for a break goes before it
- Messages are easier to read: stronger colors and a filled sign
- TickLet stays visible in the taskbar while Start or Search is open. Windows lifts the taskbar above every other window then, and TickLet now goes with it
- The **Minimal** look is only the time and the dot in title bars too, without a background. No look has one there any more
- Messages that wait below TickLet are small cards, each with its own buttons and a cross to close it
- The regular reminder always has its sign and its words. Before, in a crowded title bar only a time like "1h 20m" stood in the place of the timer. Now the message comes below TickLet there
- TickLet and the settings window never cover each other: TickLet moves beside it and stays clear to see. When the settings are maximised it goes to the taskbar at once, snapped if that is allowed and as it is otherwise. Afterwards it returns to its place
- Click actions offer **Quick panel** and **Settings**. What was called Settings opened the quick panel, and still does under its right name
- TickLet in the title bar of the settings window has the **Minimal** look too if that is chosen

**The ring**
- Ten designs for the ring, among them a comet, rising water, an orbit, a second ring for the seconds, and a rainbow. Each tile moves and says how much of the processor it needs
- **Colors of the stages**: the ring can change its color as the time runs out, with ready sets or your own colors and limits
- The light of a running ring stays at the ring, and the disc behind it stays calm

**Snapping, app by app**
- A table shows every app with the way in which TickLet finds its place there. Change it for one app, for some or for all together, on the Position page
- When you say that TickLet doesn't fit, it shows which step it takes next, and tries further by itself if that would give the same place

**Breaks and time**
- A break offers **Start**, **In 10 minutes** and **Skip**. You choose the minutes, and Skip starts the whole count again
- When you change how often breaks come, the count starts again. No break appears because of the change
- Every list of durations also takes a number that you type, in seconds, minutes, hours, days, months or years where that makes sense
- If you turn it on, the mouse wheel over TickLet changes the time, also while it runs

**Calls**
- An app that uses the camera counts as a call too, also when the microphone is off. CountLet only asks Windows which app it is. It never opens the camera and never gets a picture

**Installing, updating and removing**
- The installer, the update and the removal have CountLet's own windows. While it installs, short moving examples show what CountLet can do, the browser extension among them, and the version, the size and the publisher are always in sight
- When you remove CountLet, you can say why if you like. That opens a page in your browser, and nothing is sent by itself

**Help and feedback**
- The page answers 24 common questions in four groups, most of them with a moving example and a button that leads to the right setting
- If you like CountLet, a small star beside its name in the settings opens it on GitHub

**Settings and usage**
- The usage report shows the icons of apps, which CountLet reads from the programs on your computer. Websites have their first letter, and nothing is downloaded. A switch turns the icons off
- The small **i** explains each way with a moving picture and an example
- Private windows are one of the choices of **Add a time limit**
- The settings window can be much narrower

**Fixed**
- **Hide in screenshots** also works while TickLet sits in the taskbar, and TickLet no longer comes to the front over the picture of a screenshot tool or over a break, also when its time gets shorter or longer meanwhile
- The quick panel closes wherever you click next, also if you were in the taskbar in between
- CountLet starts in the N editions of Windows too, which have no media library
- TickLet grows and shrinks without cracks, missing edges or empty moments
- The **Position** and **AI access** pages scroll to their end
- The panel around TickLet is rounded and follows its shape
- The button with a countdown in a banner has the same corners as the others
- The icon beside the clock opens CountLet's own menu even if the computer is busy when CountLet starts, and it comes back by itself if Windows loses it
- TickLet is no longer cut to a thin strip after a change of its size
- A rare crash is gone. It could happen when a part of Windows was unloaded while CountLet still used it
- The menu of the icon and the quick panel close on a click elsewhere even if Windows gave them no keyboard
- When you choose that TickLet shall float, it goes back to where it floated last, not to the spot that was wrong
- A click anywhere on a design of the ring chooses it

**License**
- The packed browser extension contains the license and the notice as well
- CountLet is now under the GNU Affero General Public License 3.0. Whoever lets others use a changed version over a network must offer them its source code too. Versions up to 1.3.0 keep the license they came with

## 1.3.0

**Welcome, tour and examples**
- CountLet welcomes you the first time it opens, and shows in eleven short moving examples what it can do. Skip it whenever you like
- After an update the settings show once what is new
- A play button beside a setting shows how it behaves, in a small moving example with made-up apps
- **Help and feedback** opens the tour and what's new again

**Calls**
- A break or a time limit never covers a call, cuts its sound or takes your keyboard, whatever the settings say. A short silent note says what waits, and it comes after the call
- When a call begins during a break or under a pause screen, both open at once and everything can be heard again
- Every alert is silent during a call. You only see it
- CountLet notices a call by the microphone, and by sound in apps and websites you call with. The best known ones are listed. Change the list with **Call apps** on the Alerts page. Websites need the browser extension
- If Windows gives no answer about sound, **Component status** under Help and feedback says so
- Muting yourself doesn't end the call. It ends two minutes after its last sign
- **In a call** in the quick panel shows what CountLet noticed, and lets you correct it

**Names and signs**
- Focus is called **Target** now, and has a sign of its own. Your saved lists, the shortcut and the settings stay
- The app icon has no grey line around it any more, and a larger ring

**Freeze, Do not disturb and tracking**
- **Freeze** stops everything now, also a running timer. It goes on by itself when the freeze ends
- Freeze and Do not disturb last 15 minutes, 1 hour, as long as you say, or until CountLet starts again
- **Do not disturb** has a switch for all of it: off, in apps and games, or everywhere for a time. If you like, it turns off tracking too, and both come back together
- While usage tracking is off, Reminders, Sleep and Target are grey and say what they need. Turn it on again, and they are as you left them
- The status bar and the tray icon say when tracking is off, when TickLet is hidden, and when CountLet is frozen
- The Pause of usage tracking is gone. Turn tracking off and on instead

**Browser extension**
- Its window shows your day: total time, the website in front, its limit and what waits. From there you can set a limit, start a target or stop tracking a website
- It has a settings page of its own, with its look, private windows, browser pages and AI chats
- When CountLet doesn't know a page of the browser, a small pill beside TickLet asks where its time should count. It goes by itself, and **Ask about new pages** turns it off
- All private windows together can have one time limit. CountLet still knows only that a private window is in use
- **Add to chat** also works with AI websites that you add yourself, and brings small bars of your most used apps
- The extension asks for one more permission, to keep its own settings in your browser

**Snapping without pictures**
- TickLet no longer looks at a picture of the title bar to find free space. It asks the window which points are empty. In apps where that isn't enough it uses the places of their buttons, never their text
- **Find free space** on the Position page chooses how: ask and use positions, only ask, only by hand, or look at a small picture too. Pictures are off, and are used only after you read what that means. A picture stays in memory for a moment, is erased at once and is never saved
- If TickLet covers something, click the cross under it. It tries the next way for this app. The tick remembers the way and the place
- In an app that tells nothing, drag TickLet to a place in the title bar yourself. It stays there
- **Remembered apps** lists what is known about each app, and lets you remove one or all. Only the app and a distance are saved
- When TickLet covers your work and may move, it goes up into the title bar if there is room, otherwise beside the window or into a far corner. It doesn't look at your screen for this any more
- In a title bar with a colour or a picture TickLet has a thin body of its own, so that its time can be read

**Privacy notes**
- An **i** beside a setting tells what CountLet gets for it, what it never does, and what to expect. You find it with snapping, tracking, websites, private windows, AI access and calls

**On a shared screen**
- **Hide in screenshots** on the General page: screenshots, recordings and shared screens don't show CountLet's windows. Off at first
- **Hide names in reminders**: they say "this app" or "this website" instead of a name. Off at first

**AI access**
- **Sleep, breaks and limits** can be shared with an AI app that you connect, with a switch of its own. Off at first, and read-only as everything there. Websites need their own consent here too

**Size and look of TickLet**
- TickLet can be larger or smaller while it floats, from 75% to 200%. Hold Ctrl and turn the mouse wheel over it, or set **Size** on the TickLet page
- In a title bar or in the taskbar the pill can be **Minimal**: only the time and a dot. Choose it with **Snapped pill** on the TickLet page

**The panel around TickLet**
- A right click on TickLet opens a small panel around it. One row is for everything: shape, target, Do not disturb and TickLet itself
- The other row is for the app in front, or for the website if the browser extension is connected: tracking, its own alerts, a daily limit, snapping, and whether you call with it. Green is on, grey is off
- An app or website without tracking has no limit and no alerts of its own. Both come back with tracking. Breaks and sleep belong to the whole computer and always come
- Messages that wait lie beside the panel, and show their buttons when you point at them

**Messages**
- A small message has two lines at most, and shows its buttons when you point at it. You no longer have to open a list for them
- Messages come one after the other instead of over each other. A break, a time limit and the end of the timer go first
- A message you missed waits silently in the notification center for up to an hour, or in the panel around TickLet. Nothing stays on the screen
- For every alert you set how long it stays at least and at most, from 2 seconds to 10 minutes, and apart from that how long its sound rings
- Try it shows the alert exactly as it will come, with its buttons

**Typing a time**
- A time that you type counts as soon as you press anything else, and that press also does what it is meant for. Nothing stays marked
- Esc brings the old time back, and an empty field keeps it. A click anywhere in the field starts typing

**Before a break or a pause**
- A break that starts by itself, and an app or website that is about to be paused, count down first. The button that says no runs out of colour with the time, and one click is enough
- **Warn before pausing** on the Reminders page sets how long you are warned before a limit pauses something. Without an answer it pauses, as before
- **Countdown appears** in the settings of both alerts puts the countdown in TickLet, in a small pill or in a banner
- If your alerts go to Windows, its note says when the break starts, and the last ten seconds count down where you can see them
- A countdown stops when you lock the computer, when it sleeps, when a call begins, and when you turn breaks off

**Buttons of the alerts**
- Every button was checked in every way an alert can appear. An old button in the notification center can't touch a newer timer, target or limit any more
- **Not tonight** is there 30 minutes before bedtime too, and **Back to target** only if there is a window to go back to
- A click on a notification beside its buttons shows the question again instead of closing it

**Settings count at once**
- Volume, sound, the length of a countdown and of a break change also what is ringing, counting or running at that moment
- The example of an alert has the buttons of the real one

**Opening CountLet**
- Opening CountLet while it runs opens its settings. It only shook TickLet before

**TickLet**
- A click counts anywhere on TickLet, no longer only on its dot
- Its digits change at once instead of sliding
- The ring of the disc reaches its edge, with room for clearer symbols
- The pill has a soft shadow, and a fine line that no longer eats into it
- TickLet stays faint while you write under it, until your text cursor has left

## 1.2.0

**Browsers in the usage report**
- A browser opens to **Websites**, **Browser pages**, **Private windows** and **Miscellaneous**. "New tab and other pages" is gone
- The browser's own pages have names: New tab, Settings, History, Downloads, Bookmarks and Extensions. This works in Chrome, Edge, Brave, Opera, Vivaldi and Firefox
- If CountLet doesn't know such a page, the browser extension asks you once where its time should count. You can change every answer under **Browser pages** on the Usage tracking page, also for earlier days
- Private windows are recognized by the extension, no longer guessed. **Set up** shows for each browser whether you have allowed it, how to do that, and a button to check. Their time now belongs to the browser instead of an app of its own
- Update the extension once: restart the browser, or press the reload button on its extensions page

**Usage tracking**
- Time in CountLet's own window counts for CountLet. It counted for the app before
- A break that covers the screens counts for no app

**TickLet**
- Messages of TickLet open with a right click instead of when the mouse passes over it, in a compact list with their buttons
- A message that finds no room beside TickLet gets a smaller form or another place. If you prefer, TickLet grows in place instead
- A changed look of a message or of TickLet is there at once, not only at the next one
- A message without an action no longer shows an empty button

**The app**
- The settings window can be sized and maximized, and opens as large as you left it
- Point at the tray icon to see your day: the time so far, the next break, and the end of a focus
- The diagnostic log tells what each component does and checks them once an hour. **Detailed log** also notes what you do with CountLet. It is off at first
- **Join in** on the Help page opens the guide for contributors
- CountLet has a motto: Count what matters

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
