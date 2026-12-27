# How much CountLet uses

Measured with version 1.1.0 on a Windows 11 PC with 16 logical processors. Each state was watched for five seconds.
Your figures will differ a little.

| CountLet is doing this | Processor, whole PC | Memory only it uses | Memory in use |
| --- | --- | --- | --- |
| Waiting, timer ready or paused | 0.00 % | 3 MB | 22 MB |
| Running a timer, pill | 0.22 % | 4 MB | 22 MB |
| Running a timer, disc | under 0.01 % | 3 MB | 21 MB |
| Running a stopwatch | 0.21 % | 4 MB | 22 MB |
| Showing the alert when time is up | 0.54 % | 3 MB | 22 MB |
| Waiting, usage tracking on | 0.00 % to 0.10 % | 4 MB | 23 to 30 MB |
| Waiting, usage tracking and health reminders on | 0.00 % | 4 to 5 MB | 24 to 31 MB |
| Waiting, title bar placement, moving out of the way and all usage tracking on | 0.01 % | 5 MB | 31 MB |
| Running a timer with the same features on | 0.27 % | 5 MB | 31 MB |

- **Memory in use** includes parts of Windows that CountLet shares with other programs.
- TickLet is on screen about 0.15 seconds after the start. The very first start of the measurement took 0.8 seconds.
- With the timer ready or paused, CountLet sleeps: it did not wake up once in the five seconds.
- The processor figures are higher than those of 1.0.0 on this page before. Version 1.0.1, measured again on the same
  evening, used the same as 1.1.0: 0.21 % with a running timer.

## Version 1.4.0

Measured on 28 December 2026 on the same PC, twice for 8 to 12 seconds each. The figures are the means.

| CountLet is doing this | Processor, whole PC | Memory only it uses | Memory in use |
| --- | --- | --- | --- |
| Waiting, settings closed | about 0.01 % | 3 MB | 24 MB |
| Waiting, tracking and all snapping on | under 0.01 % | 4 MB | 26 MB |
| Waiting, settings open | 0.01 % | 8 MB | 33 MB |
| Running a timer, settings open | 0.15 % | 8 MB | 34 MB |
| Running a timer, settings closed again | 0.15 % | 4 MB | 30 MB |
| Dragging TickLet about in the settings | 0.7 % | 8 MB | 34 MB |

- The program is 24.3 MB and the installer 9.3 MB. Version 1.3.0 had 22.3 MB and 9.0 MB.
- Little happened on the PC during the test with tracking and snapping. It costs more while you change between apps.

## With and without the plants

Both built the same way from the same 1.4.0 and measured one after the other on 28 December 2026, twice. The figures are the means.

| | Without | With | More |
| --- | --- | --- | --- |
| Program | 24.34 MB | 24.57 MB | 0.23 MB |
| Installer | 9.29 MB | 9.36 MB | 0.07 MB |
| Memory only it uses, settings closed | 2.9 MB | 2.9 MB | 0 |
| The same, settings open | 7.9 MB | 11.1 MB | 3.2 MB |
| The same while TickLet is dragged | 8.2 MB | 13.1 MB | 4.9 MB |
| Processor, settings closed | 0.01 % | 0.01 % | 0 |
| Processor, settings open, timer ready | 0.01 % | 0.22 % | 0.21 % |
| Processor, settings open, timer running | 0.15 % | 0.37 % | 0.22 % |
| Processor while TickLet is dragged | 0.66 % | 3.04 % | 2.4 % |
| Processor in the first 5 seconds of a pause, autumn | 0.01 % | 0.94 % | 0.9 % |

## Finding free space, version 1.3.0

Measured once on the same PC, with the windows that were open. This runs beside the timer, so TickLet never waits for it.

| Way | Time |
| --- | --- |
| Asking a browser or a similar app about its whole title bar | 12 to 19 ms |
| Checking that a known place is still free | 0.2 to 0.7 ms |
| Positions in the taskbar | 44 ms |
| Positions in an app of Windows itself | up to 286 ms, looked at seldom |

## Version 1.3.0 with much of it on

Measured once on the same PC for 10 to 12 seconds each, with tracking, reminders, sleep schedule, moving out of the way and snapping
to title bars and the taskbar on. Websites were off. Other programs were open and in use.

| | Processor, whole PC | Memory only it uses | Memory in use |
| --- | --- | --- | --- |
| Timer ready | 0.25 % | 4 MB | 40 MB |
| Running a timer | 0.51 % | 4 MB | 41 MB |
| The same with the Settings window open | 0.39 % | 10 MB | 52 MB |

- Most of the processor time comes from **Snap to taskbar**: 5 to 10 % of one core in short tests. Version 1.1.1 needed 5 to 15 %
  there. In a title bar it was under 2 %, and with snapping and moving out of the way off, nothing could be measured.
- The program is 22 MB, and the installer 9 MB.
- The rest of the table at the top was not measured again for 1.3.0.

## The designs of the ring

Only the drawing, for 36 seconds of a running timer each at 150 % scale, as a part of the whole processor (16 threads). Measured on
28 December 2026 with `looks::what_each_ring_costs`. While nothing moves, for example with animations off in Windows, all of them
are below 0.001 %. The colors of the stages cost nothing.

| Design | Processor | Design | Processor |
| --- | --- | --- | --- |
| Default | 0.21 % | Seconds | 0.23 % |
| Comet | 0.23 % | Aurora | 0.23 % |
| Ticks | 0.26 % | Slice | 0.15 % |
| Water | 0.16 % | Ripple | 0.26 % |
| Orbit | 0.20 % | Rainbow | 0.24 % |

## What was not measured

Battery use, slower PCs, and Windows 10. The usage tracking figures are for the app alone, without the browser extension.
Targets, break screens, the tour and its examples, and grayscale were not measured either.
