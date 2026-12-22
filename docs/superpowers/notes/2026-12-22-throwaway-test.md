# Throwaway test results

2026-12-22, Windows 11, one 144 Hz monitor at 125% scale, Slint 1.19.1, release build. The test program is not kept.

## Drawing method

The pill changed width every second while its digits slid.

| Method | Animation steps per second | Slowest 1% | Over 20 ms | Processor (one core) | Private memory |
|---|---|---|---|---|---|
| Graphics card, femtovg (4 s) | 144 | 9.0 ms | 0 | 28.9% | 114 MB |
| Graphics card, Skia (4 s) | 144 | 7.9 ms | 0 | 24.6% | 208 MB |
| Processor, Skia (4 s) | 158 | 6.9 ms | 0 | 6.3% | 4.3 MB |
| **Processor, Slint (30 s)** | **158** | **6.9 ms** | **0** | **4.8%** | **3.6 MB** |

Slint's processor drawing over 30 s: ready 0.00% and 3.3 MB; one change per second 0.05% of one core and 3.3 MB. The working set, which includes shared Windows files, was 21 MB. The program was 11.5 MB before size settings.

Screenshots over a striped background showed the same smooth edges and see-through glow with every method. "Animation steps" counts Slint's updates, not frames confirmed by the monitor.

**Decision: `RENDERER = software`.** It is just as smooth, and both graphics-card methods miss the 60 MB limit.

## Clicks beside the pill

| | On the pill | Beside it | In its rounded corner |
|---|---|---|---|
| See-through window alone | pill | blocked | blocked |
| With a window region | pill | app below | app below |

**Decision: `CLICK_THROUGH = window region`**, 1 px larger than the shape so edges stay smooth. It must grow while the red glow shows.

## Taskbar

Start opened and closed 10 times and the taskbar activated 20 times, checking the screen about every 7 ms.

| Method | Times hidden | Longest |
|---|---|---|
| Nothing | 1 | until the end |
| Return to the front, checked every 100 ms | 11 | 352 ms |
| Return to the front on Windows events | 10 | 314 ms |
| **Taskbar owns the widget's window** | **0** | **0 ms** |

**Decision: `TASKBAR = method 2`**, the taskbar as owner. Method 1 flickers.

## Not tested here

- Focus while clicking, tested in Task 8.
- The tray icon after Explorer restarts. This closes open folder windows, so it is left for the user's trial.
