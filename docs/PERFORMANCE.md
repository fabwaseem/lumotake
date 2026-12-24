# Speed

Measured on 2026-12-24 with `node e2e/perf.mjs` in the **release build**, on the builder's PC with an NVIDIA graphics card. Other builds kept the processor at **100%** the whole time, so a quiet PC should do better. That was not measured.

The long project is 30.1 minutes at 1080p30: 395 MB of video, 226 zooms and 97,519 pointer events, made by repeating the sample.

| | Budget | Measured | |
|---|---|---|---|
| Start until the window can be used | 2 s | 0.9 to 1.6 s, five starts | met |
| Very first start, with an empty web view folder | 3 s | 1.2 s and 2.6 s | met |
| Making the sample on the first run | 5 s | 4.9 s and 9.5 s | missed once |
| Opening the 30 minute project | 2 s | 1.5 s | met |
| Moving the playhead, key press to next painted frame | 100 ms | middle 11 ms, worst 17 ms | met |
| Split, undo in the 30 minute project | 100 ms | 37 ms, 32 ms | met |
| Scrolling its zoomed timeline, time per frame | 17 ms | middle 23.5 ms, worst 48 ms | **missed** under load |
| Finding and naming the steps in 30 minutes | 2 min | 1 min 21 s | met |
| Privacy check of 30 minutes | 10 min | 10 min 35 s | **missed** under load |
| Memory at rest | 400 MB | 8 MB for the app, 323 to 339 MB with the web view | met |
| Memory after the whole privacy check | 1 GB | 362 MB, 925 MB with the web view | met |

Playhead times cover the interface. The picture is drawn just after, and was not timed in this run. In a debug build the preview shows 53 to 60 pictures a second under load, see `parity.spec`.

- Finding steps, the privacy check, Tidy, exports and guides run in the background with progress and a cancel button.
- The privacy check is slowest when the picture never stands still, as here. Frames that did not change are not read again.
- 500 steps are kept at most. The long project reaches that.
