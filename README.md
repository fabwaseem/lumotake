<p align="center"><img src="assets/logo.svg" width="96" height="96" alt=""></p>

<h1 align="center">Lumotake</h1>

<p align="center">A Windows screen recorder for product demos that you can keep up to date, one step at a time.</p>

<p align="center">
<a href="https://github.com/fabwaseem/lumotake/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/lumotake/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/fabwaseem/lumotake/releases"><img src="https://img.shields.io/github/v/release/fabwaseem/lumotake?include_prereleases&label=release" alt="Release"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-AGPL--3.0-blue" alt="Licence: AGPL-3.0"></a>
</p>

![The recording screen, with a window, microphone and camera chosen](docs/screenshots/record.png)

## Why it exists

A product demo is out of date as soon as a button moves. Usually that means recording everything again, voice included. Lumotake splits a recording into steps, names each one after what was clicked, and lets you record a single step again. The new picture is fitted under the voice you already have, and everything after it stays in place.

## What it does

- **Steps by themselves.** Clicks, typing and shortcuts become steps such as *Click "Save"*. Their names can be shown in the video.
- **Record one step again.** The old voice, the length and all other steps stay as they were.
- **Camera work.** It zooms in where you click and type, smooths the pointer, and draws the zoom as a curve you can drag.
- **Private information.** It looks through the recording for email addresses, phone and card numbers, keys and your own words, and covers them.
- **Written guide.** The same recording becomes a web page and Markdown with one picture per step.
- **Editing.** Trim, split, change speed, cut pauses, add a camera picture, and choose a background and shape.
- **Export.** MP4 up to 4K at 60 frames a second, or GIF.

It has no captions made from speech, and no text or arrow callouts. See the [roadmap](ROADMAP.md).

![The timeline: named steps, the recording, the zoom curve and the sound](docs/screenshots/timeline.png)

| One step, its name, and "Record this step" | Private places found or drawn, and covered |
|---|---|
| ![The panel for one selected step](docs/screenshots/step.png) | ![The private information panel with two covered places](docs/screenshots/private.png) |

All pictures show generated test sources or the invented sample that comes with the app.

## Download

| System | File |
|---|---|
| Windows 10 (2004) or 11, x64 | `Lumotake_<version>_x64-setup.exe` from [Releases](https://github.com/fabwaseem/lumotake/releases) |
| Linux | Not supported yet, contributions are welcome |
| macOS | Not supported yet, contributions are welcome |

The installer is not signed, so Windows shows a warning. [How to install and check it](docs/INSTALL.md).

## First steps

1. Open Lumotake and choose **Open the sample** to look around without recording anything.
2. Go back to **Recordings**, choose a screen, a window or an area, and press **Record**. `Ctrl+Shift+F9` stops from anywhere.
3. Look through the steps and the zooms. Drag what you want to change.
4. Open **Private**, check the recording, and look through what was found.
5. Press **Export**.

The [user guide](docs/USER_GUIDE.md) covers the rest.

## Platforms

| | Windows | Linux | macOS |
|---|---|---|---|
| Recording, editing, export | Yes | Planned | Planned |
| Shared core: steps, zooms, takes, timeline, project files | Yes | Builds and passes its tests, not usable as an app | Type-checked only, not usable as an app |
| Tried by a person | Not yet, only automated tests | No | No |

Capture, encoding, drawing and text recognition use Windows itself. There is no Linux or macOS app until they have a real equivalent there. The [architecture](docs/ARCHITECTURE.md) shows what is missing.

This is version 0.1.0, and nobody outside the project has tried it. Automated tests use generated windows, sound, camera and pointer. Physical microphones and cameras, recording a whole screen or an area, and AMD and Intel video encoders have not been tried.

## Privacy

Recordings stay on your PC. Lumotake has no account, no analytics and no upload, and makes no network connection. Links in About open your browser when you click them. Plain typing is never stored. More in [Privacy](docs/PRIVACY.md).

## Build from source

You need Windows, Node 24, pnpm and Rust 1.90 or newer with the MSVC tools.

```powershell
pnpm install
pnpm tauri dev
```

[Development](docs/DEVELOPMENT.md) lists the tests and checks.

## Contributing

Bug reports, ideas and code are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems [privately](SECURITY.md).

## Licence and author

Copyright (C) 2026 [Waseem Anjum](https://fabwaseem.com/).

Lumotake is free software under the [GNU Affero General Public License, version 3 only](LICENSE). The parts it contains keep their own licences, listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).
