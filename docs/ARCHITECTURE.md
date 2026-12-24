# Architecture

Lumotake is a [Tauri 2](https://tauri.app) app. The interface is React. Everything about recordings happens in Rust.

```
src/                 interface: library, console, editor, settings
src-tauri/src/core   recordings, takes, steps, zooms, layout, sound. No Windows, no Tauri
src-tauri/src/store  project folders on disk
src-tauri/src/db     settings, saved styles and the list of projects (SQLite)
src-tauri/src/platform   capture, sound, camera, encoding, drawing, text recognition. Windows only
src-tauri/src/commands   what the interface may ask for
```

## Main ideas

- **One clock.** Frames, sound and pointer events are stamped with the performance counter and placed on one recording clock that knows about pauses.
- **Safe while recording.** Video goes to fragmented MP4, sound to WAV, events to `events.jsonl`. A marker file tells the next start that a recording was cut off.
- **The pointer is not in the video.** It is recorded apart and drawn later, so it can be smooth, larger or hidden.
- **One render model.** `core/scene.rs` works out what a moment looks like, and `platform/gpu.rs` draws it with Direct3D 11. Preview, export, thumbnails and guide pictures use the same two.
- **Takes.** A project is one recording or several joined ones. `core/takes.rs` places each take's picture, sound and pointer log on one time line, so replacing a step moves everything after it by the right amount.
- **Reading the screen.** Step names and the privacy check use the text recognition in Windows. What it reads is compared and thrown away. Only a masked hint such as `mi...@...` is stored for a cover.
- **Fast preview.** Finished frames go to the page through a WebView2 shared buffer.

## A project on disk

```
library/<id>/
  project.json       edits, steps, covers, style
  screen.mp4         the recording
  mic.wav system.wav webcam.mp4   when they were on
  events.jsonl       pointer, clicks, shortcuts, and when typing happened
  take-<id>/         a replaced part, with the same files
```

## Other systems

`core`, `db`, `error` and `store` build and are tested everywhere. `src-tauri/src/lib.rs` leaves out the rest on systems other than Windows, and the program then only says that it is not ready. A real port needs:

| Part | Windows today | Linux | macOS |
|---|---|---|---|
| Screen capture without the pointer | Windows Graphics Capture | PipeWire through the desktop portal | ScreenCaptureKit |
| Pointer, clicks, shortcuts | Raw Input | No common way on Wayland | Event taps, with the user's permission |
| Computer sound | WASAPI loopback | PipeWire | ScreenCaptureKit |
| H.264 encoding and decoding | Media Foundation | VA-API or GStreamer | VideoToolbox |
| Drawing | Direct3D 11 and HLSL | wgpu | wgpu or Metal |
| Text recognition | Windows.Media.Ocr | Tesseract | Vision |
| Preview | WebView2 shared buffer | Another path to the page | Another path to the page |
