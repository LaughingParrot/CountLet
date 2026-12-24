# How much CountLet uses

Measured with version 1.0.0 on a Windows 11 PC with 16 logical processors. Each state was watched for five seconds.
Your figures will differ a little.

| CountLet is doing this | Processor, whole PC | Memory only it uses | Memory in use |
| --- | --- | --- | --- |
| Waiting, timer ready or paused | 0.00 % | 3 MB | 20 MB |
| Running a timer, pill | 0.13 % | 3 MB | 20 MB |
| Running a timer, disc | under 0.01 % | 3 MB | 19 MB |
| Running a stopwatch | 0.14 % | 3 MB | 20 MB |
| Showing the alert when time is up | 0.33 % | 3 MB | 20 MB |
| Waiting, usage tracking on | 0.00 % | 3 MB | 21 MB |
| Waiting, usage tracking and health reminders on | 0.00 % | 4 MB | 22 MB |
| Waiting, title bar placement, moving out of the way and all usage tracking on | 0.01 % | 4 MB | 22 MB |
| Running a timer with the same features on | 0.14 % | 4 MB | 22 MB |

- **Memory in use** includes parts of Windows that CountLet shares with other programs.
- The widget is on screen about 0.1 seconds after the start. The very first start of the measurement took 0.5 seconds.
- With the timer ready or paused, CountLet sleeps: it did not wake up once in the five seconds. Title bar placement
  and moving out of the way wake it about three times a second, to see where windows and the mouse are.

## What was not measured

Battery use, slower PCs, and Windows 10. The usage tracking figures are for the app alone, without the browser extension.
