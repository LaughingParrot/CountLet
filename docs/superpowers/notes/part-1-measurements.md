# Part 1 measurements

Release build, 2026-12-22, on the user's computer: Windows 11, one 1920 x 1080 screen at 144 Hz and 125% scale, 16 logical processors.

| | Limit | Measured |
|---|---|---|
| Processor, ready | about 0% | 0.00% |
| Processor, timer running, pill | under 0.5% | 0.14% (2.3% of one core) |
| Processor, timer running, disc | under 0.5% | 0.06% (0.9% of one core) |
| Private memory, settings closed | under 60 MB | 2.9 MB at start, 4.8 MB after using settings |
| Working memory, settings closed | under 60 MB | 19 MB at start, 25 MB after using settings |
| Memory with settings open | no limit set | 8.6 MB private, 29 MB working |
| Shortcut to first visible change | under 50 ms | 4 to 12 ms |
| Time between frames while digits slide | under 16.7 ms | median 13.9 ms, 95% within 14.8 ms, worst 25.7 ms |
| Dragging | no visible stutter | follows the mouse within 2 px (worst 6 px), 5% of one core |
| Program file | 15 to 25 MB installed | 11.5 MB |

Notes:

- Processor figures were taken over 5 to 20 seconds per state, not 60.
- Frames were counted by copying the screen once per refresh. The copying itself takes part of a refresh, so the app may draw more often than this shows.
- Opening and closing the quick panel 30 times left private memory between 3.7 and 4.8 MB.

Not tested: two monitors, display scales other than 125%, restarting Explorer, a real sleep and wake, and listening to the alert sound.
