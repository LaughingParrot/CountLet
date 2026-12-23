# Health: design proposal

Status: proposal, not approved, nothing built. Video: `design-preview/27-health-walkthrough.mp4`.

## Goal
Help the user notice long screen time and late nights, without interrupting them. Low footprint. No feature without a use or without evidence.

## Reminders page
| Setting | At first | Behaviour |
|---|---|---|
| Health reminders | Off | Turns on usage tracking, after telling the user |
| Break reminder | Off, 50 min | Counts use without a break. 5 minutes away starts it over. "Start break" runs a 5-minute Countlet timer, unless a timer is running already; "In 10 minutes" repeats it |
| Regular reminder | Off, 30 min | Each time this much is spent in one app or website today. "Not today" silences that app until midnight. An allow list uses the exclusion rule editor |
| Time limits | None | Per app or website and day. One notice at the limit, "15 more minutes" gives another. Never closes or blocks |
| Do not disturb | Full screen and calls on | Also: for 1 hour, until tomorrow, quiet apps (rules) |

When a notice is due: wait for an app switch or 5 seconds without input, at most 3 minutes. While do not disturb applies, hold it. Afterwards show at most one, the most important that is still true (limit, bedtime, break, regular). Never two within 5 minutes. Excluded apps are never counted and never named. Private windows get no website limits.

A call means that an app uses the microphone. Windows keeps that in the registry for its own privacy page. It is read only when a notice is due.

## Sleep page
- Sleep schedule: bedtime and wake time. A hint below 7 hours.
- Notify during sleep time: at bedtime, then every 30 minutes of further use. "Not tonight" ends it until the next bedtime.
- Remind before bedtime: 30 minutes earlier, optional.
- Report of the last 7 nights: estimated sleep (longest time without use between 3 hours before bedtime and 4 hours after waking), use in sleep time, average, difference between bedtimes. Any night can be corrected.
- Always called an estimate. No score, no advice about illness.

## Data
Two tables in the usage database: `nights` (date, from, to, use in sleep time, corrected) and `notices` (time, kind). They follow "Keep data for" and "Delete all data". AI access to them is a separate switch, off at first. Sleep data is about health, so PRIVACY.md must name it before release.

## Notifications
Rule: what is still useful later goes to the Windows notification center, what matters only now is shown by Countlet.
- Windows: limits, reminders, bedtime, a finished timer that was missed in full screen, a failed component, a crash report. Silent.
- Countlet: timer finished, full-screen question, short confirmations, questions before deleting.
Needs a Start menu entry with an app ID, which the installer can make. Without it (portable use), the present card is used.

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
- Blocking apps, points, streaks, a sleep score: pressure without good evidence.
- Color filter: Windows has Night light.
- Camera or posture tracking: privacy and processor cost.
