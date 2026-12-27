# Health

Status: approved on 23 December 2026 with a changed regular reminder, and built. The changes are worked in below.

Changed on 24 December 2026 for 1.1.0, see [the last section](#changes-for-110). Where they differ, the last section is right.

## Goal
Help the user notice long screen time and late nights, without interrupting them. Low footprint. No feature without a use or without evidence.

## Reminders page
| Setting | At first | Behaviour |
|---|---|---|
| Health reminders | Off | Turns on usage tracking, after telling the user |
| Break reminder | Off, 50 min | Counts use without a break. 5 minutes away starts it over. "Start break" runs a 5-minute CountLet timer, unless a timer is running already; "In 10 minutes" repeats it, with minutes that the user chooses, and "Skip" starts the whole count again |
| Regular reminder | Off, 30 min | 5 seconds to 12 hours. Each time this much is spent in one app today, a pill like the widget opens in the middle near the top of that app, says "Spent 20 minutes", then "Spent 40 minutes", and leaves after about 3 seconds. It names no app, makes no sound and lets clicks through. A browser counts as one app. The allow list uses the exclusion rule editor |
| Time limits | None | Per app or website and day. One notice at the limit, "15 more minutes" gives another, "Unlimited for today" lifts it until midnight. Or a pause screen instead, see below. Never closes anything by itself |
| Do not disturb | Full screen and calls on | Also: for 1 hour, until tomorrow, quiet apps (rules) |

When a notice is due: wait for an app switch or 5 seconds without input, at most 3 minutes. While do not disturb applies, hold it. Afterwards show at most one, the most important that is still true (limit, bedtime, break). Never two within 5 minutes. The pill does not wait and is not kept: during do not disturb it is left out. Excluded apps are never counted and never named. Private windows get no website limits.

A call means that an app uses the microphone or a camera, or that an app or website you call with can be heard. The sound system of Windows tells whether a microphone is running, and its sensor activity monitor tells which programs get pictures from a camera. Windows' own services, such as signing in with the face, do not count. The registry is not used for it, because Windows 11 build 26300 no longer keeps that up to date. Windows announces every change, so nothing is asked in between.

### Pause screen
Approved and built on 24 December 2026. Picture: `docs/images/pause.png`. Chosen for each limit, "Notify me" is the usual one.
- Covers the window of the app below its title bar, or the page of a website below the tabs. Lies directly above that window: other apps, dialogs of the app and CountLet's own windows stay free. It is there only while the app or website is in front, and moves with it.
- "15 more minutes" of use, then it comes back. "Close app" asks the app to close as its own button does. "Unlimited for today" is saved in the settings, so it also holds after a restart; "Restore limit" on the page takes it back.
- The first time it waits for a pause like a notice, at most 3 minutes. After that it is there at once.
- Do not disturb holds it back, and lifts it within a minute when a call begins.
- It takes no keyboard. The app goes on below: keys reach it, and its time counts.
- What the covered app plays is paused, and nothing else. Windows tells which app plays. It is looked at every 2 seconds while the pause screen is up.
- An app that plays on is muted. It stays muted while the user is in another app, and gets its sound back when it may be used again, when it is closed with "Close app", when CountLet closes, and after a crash at the next start. An app closed in another way while muted is unmuted the next time it is used with CountLet open. What the user has muted stays muted.
- Websites are controlled only through the browser extension (1.1.0), never through Windows (decided 24 December 2026). It mutes the tabs of that website that make sound, at once. Pausing them would need permission to change the page.
- Paused media stays paused until the user plays it.
- A browser related to Chrome tells where its page is. For others a usual height of tabs is assumed.

## Sleep page
- Sleep schedule: bedtime and wake time. A hint below 7 hours.
- Notify during sleep time: at bedtime, then every 30 minutes of further use. "Not tonight" ends it until the next bedtime.
- Remind before bedtime: 30 minutes earlier, optional.
- Report of the last 7 nights: estimated sleep (longest time without use between 3 hours before bedtime and 4 hours after waking), use in sleep time, average, difference between bedtimes. Any night can be corrected.
- Always called an estimate. No score, no advice about illness.

## Data
One table in the usage database, `night`, with only the nights that the user corrected. Estimates are worked out when they are looked at and never saved, and notices are not recorded. The table follows "Keep data for" and "Delete all data", and turning the schedule off offers to delete it. AI apps cannot read sleep times. PRIVACY.md names all of this.

Turning usage tracking off turns reminders and the sleep schedule off too.

## Notifications
Rule: what is still useful later goes to the Windows notification center, what matters only now is shown by CountLet.
- Windows: limits, reminders, bedtime, a finished timer that was missed in full screen, a failed component, a crash report. Silent. Windows keeps them for up to 12 hours, and CountLet removes them when it closes.
- CountLet: the regular reminder, timer finished, full-screen question, short confirmations, questions before deleting.
Needs an app ID in the registry of the user, which the installer makes. Without it (portable use), the present card is used.

## Footprint
No polling. The usage tracker already knows every app change; one timer waits for the earliest due notice. Goal: no measurable change in processor use while waiting, less than 0.5 MB of memory. To be measured before release.

## Evidence
| Feature | Evidence | Strength |
|---|---|---|
| Breaks | Up to 10 minutes: more vigour (d = 0.36), less fatigue (d = 0.35), no clear gain in performance. 22 samples, 2,335 people. [Albulescu 2022](https://pmc.ncbi.nlm.nih.gov/articles/PMC9432722/) | Good, small effect |
| Limits | Fell gradually with limits; tracking alone did nothing; no immediate gain in wellbeing. 112 students. [Zimmermann and Sobolev 2020](https://www.alphaxiv.org/abs/psyarxiv:nmgdz) | Limited, preprint |
| Waiting for a pause | Less frustration. [Iqbal and Bailey 2008](https://doi.org/10.1145/1357054.1357070) | Moderate |
| Regular sleep | Regularity predicted mortality better than duration. 60,977 people. [Windred 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC10782501) | Strong, but not proof of cause |
| 7 hours | [American Academy of Sleep Medicine](https://pmc.ncbi.nlm.nih.gov/articles/PMC8494094/) | Expert consensus |
| Estimated nights | About half an hour off on average, much more for some. [JMIR 2023](https://www.jmir.org/2023/1/e38066) | Limited, hence "correct" |
| Regular reminder | Requested by the user. No good study of exactly this found | Open |

## Left out
- 20-20-20 eye reminders: [one small study](https://pubmed.ncbi.nlm.nih.gov/35963776/) found a benefit that was gone after a week, a later trial found none.
- Blocking apps for good, points, streaks, a sleep score: pressure without good evidence.
- Color filter: Windows has Night light.
- Camera or posture tracking: privacy and processor cost.

## Changes for 1.1.0
Wished by the user on 24 December 2026.

- **Break reminder:** any time from 1 minute to 12 hours. It counts use from before CountLet was opened. Ignored, it comes again in under 2 minutes, then after the set time. "In 10 minutes" and the X are answers.
- **Break that covers the screens** (on at first, can be turned off): on every monitor, with the time left, "In N minutes" with the chosen minutes and "Skip break". Esc skips. It keeps the keyboard: a hook lets through only Esc, the keys for its buttons and the volume, and exists only during the break. Whatever else comes to the front is covered again twice a second. Ctrl+Alt+Del always works. It has its own count, so the timer of the user goes on. What plays is paused, the rest is muted. At the end, what CountLet paused plays again and the sound is back, also after a crash at the next start. Windows cannot pause a game: it is covered and muted, never frozen. During a call nothing is covered or muted.
- **Start breaks automatically** (off at first): a card counts down, 20 seconds at first and up to 5 minutes, and can say no.
- **Target** (called Focus until 1.2.0): a list with a name, a duration, a time after which to remind, and up to 30 apps and websites. Several lists. Less than 30 seconds back is only a look. Nobody at the computer: no reminder. It ends with "42 of 60 minutes". Nothing of it is saved.
- **Limits:** for an app from the list or found by browsing, and for a typed address. `site.example` covers what is below it, `site.example/part` only that part. A website keeps to its own limit and to that of the browser, whichever comes first.
- **Pause screen:** one for each window at its limit. It stays when another app comes to the front.
- **Regular reminder:** smaller, says "Spent 1 h 8 min". It can be dragged, and keeps that place for this app until CountLet closes. Six places to choose from, or inside TickLet.
- **Grayscale at bedtime** (off at first): with the Magnification API of Windows, never by changing the color filter setting of the user. If such a filter is on, nothing is done. It ends with CountLet, also after a crash. "Not tonight" lifts it for that night.
- Color filter was left out before. The user wished for this one.
