// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::{Shared, work};
use crate::error::{AppError, Result};
use crate::platform::audio::{AudioDevice, Track, microphones};
use crate::platform::sources::{self, Display, Pick, Win};
use crate::platform::webcam::{CamTrack, Camera, Thumb, cameras};
use crate::recorder::{Options, Session, Status, camera_input, mic_input};
use crate::state::App;
use crate::windows;
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize)]
pub struct Sources {
    displays: Vec<Display>,
    windows: Vec<Win>,
}

#[tauri::command]
pub async fn list_sources(app: Shared<'_>) -> Result<Sources> {
    work(&app, |a| Ok(Sources { displays: sources::displays(), windows: sources::windows(a.rig.is_some()) })).await
}

#[tauri::command]
pub async fn source_thumb(app: Shared<'_>, pick: Pick) -> Result<Response> {
    work(&app, move |a| {
        // Automated tests must never photograph the user's screen.
        if a.rig.is_some() && !matches!(pick, Pick::Window { .. }) {
            return Ok(Response::new(Vec::new()));
        }
        Ok(Response::new(sources::thumbnail(&pick)?))
    })
    .await
}

#[derive(Serialize)]
pub struct Devices {
    mics: Vec<AudioDevice>,
    cameras: Vec<Camera>,
}

#[tauri::command]
pub async fn list_devices(app: Shared<'_>) -> Result<Devices> {
    work(&app, |a| {
        if a.rig.is_some() {
            return Ok(Devices {
                mics: vec![AudioDevice { id: "test".into(), name: "Generated tone".into(), default: true }],
                cameras: vec![Camera { id: "test".into(), name: "Generated camera".into() }],
            });
        }
        Ok(Devices { mics: microphones().unwrap_or_default(), cameras: cameras().unwrap_or_default() })
    })
    .await
}

/// Turn the setup screen's level meter and camera preview on or off.
#[tauri::command]
pub async fn monitor(app: Shared<'_>, mic: bool, mic_id: Option<String>, camera: bool, camera_id: Option<String>) -> Result<()> {
    work(&app, move |a| {
        let (mut m, mut c) = (a.monitor.mic.lock(), a.monitor.camera.lock());
        *m = None;
        *c = None;
        if mic {
            *m = Some(Track::start(mic_input(mic_id, a.epoch()), None, Arc::default())?);
        }
        if camera {
            *c = Some(CamTrack::start(camera_input(camera_id, a.epoch()), None, Arc::default())?);
        }
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    mic: f32,
    mic_fault: Option<String>,
    camera_fault: Option<String>,
}

#[tauri::command]
pub fn monitor_levels(app: Shared<'_>) -> Levels {
    let (m, c) = (app.monitor.mic.lock(), app.monitor.camera.lock());
    Levels {
        mic: m.as_ref().map_or(0.0, Track::level),
        mic_fault: m.as_ref().and_then(Track::fault),
        camera_fault: c.as_ref().and_then(CamTrack::fault),
    }
}

/// Newest camera picture: width, height, then RGBA. Empty until the camera warms up.
#[tauri::command]
pub async fn camera_frame(app: Shared<'_>) -> Result<Response> {
    let live = app.session.lock().as_ref().and_then(Session::camera_thumb);
    let t: Thumb = live.or_else(|| app.monitor.camera.lock().as_ref().map(CamTrack::thumb)).unwrap_or_default();
    let mut out = Vec::with_capacity(t.rgba.len() + 8);
    if t.w > 0 {
        out.extend_from_slice(&t.w.to_le_bytes());
        out.extend_from_slice(&t.h.to_le_bytes());
        out.extend_from_slice(&t.rgba);
    }
    Ok(Response::new(out))
}

#[tauri::command]
pub async fn pick_region(handle: AppHandle, display: String) -> Result<()> {
    windows::open_region(&handle, &display)
}

/// The overlay reports the drawn area in physical pixels, or nothing when cancelled.
#[tauri::command]
pub fn region_done(handle: AppHandle, pick: Option<Pick>) -> Result<()> {
    if let Some(w) = handle.get_webview_window("region") {
        w.close()?;
    }
    if let Some(m) = handle.get_webview_window("main") {
        m.show()?;
        m.unminimize()?;
        let _ = m.set_focus();
    }
    handle.emit_to("main", "region-picked", pick)?;
    Ok(())
}

#[tauri::command]
pub async fn start_recording(handle: AppHandle, app: Shared<'_>, options: Options, name: String) -> Result<()> {
    if app.session.lock().is_some() || app.busy.swap(true, Ordering::AcqRel) {
        return Err(AppError::invalid("A recording is already running."));
    }
    let shown = handle.clone();
    let r = work(&app, move |a| {
        *a.monitor.mic.lock() = None;
        *a.monitor.camera.lock() = None;
        a.cancel_countdown.store(false, Ordering::Relaxed);
        let s = Session::prepare(&a.lib(), &options, name, a.epoch())?;
        *a.session.lock() = Some(s);
        Ok(options.pick)
    })
    .await;
    let pick = match r {
        Ok(p) => p,
        Err(e) => {
            app.busy.store(false, Ordering::Release);
            return Err(e);
        }
    };
    if let Err(e) = windows::open_hud(&shown, &pick) {
        tracing::warn!("recording bar did not open: {e}");
    }
    let a = Arc::clone(&app);
    std::thread::Builder::new().name("recording".into()).spawn(move || run(&shown, &a))?;
    Ok(())
}

/// Countdown, then report status until the recording ends.
fn run(handle: &AppHandle, a: &Arc<App>) {
    let secs = a.settings.lock().countdown;
    for left in (1..=secs).rev() {
        let _ = handle.emit("countdown", left);
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if a.cancel_countdown.load(Ordering::Relaxed) {
                let s = a.session.lock().take();
                if let Some(s) = s {
                    let _ = s.discard(&a.lib());
                }
                a.busy.store(false, Ordering::Release);
                windows::recording_over(handle);
                let _ = handle.emit("recording-cancelled", ());
                return;
            }
        }
    }
    let _ = handle.emit("countdown", 0);
    if let Some(s) = a.session.lock().as_ref() {
        s.go();
    }
    a.busy.store(false, Ordering::Release);
    windows::tray_recording(handle, true);
    let mut beat = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(80));
        let Some(st) = a.session.lock().as_ref().map(Session::status) else { return };
        let _ = handle.emit("recording-status", &st);
        beat += 1;
        let full = beat.is_multiple_of(25) && windows::free_space(&a.lib().0).is_some_and(|f| f < 400 << 20);
        if st.closed || full {
            let why = if full { "The disk is almost full, so the recording was stopped and saved." } else { "The recorded window or display closed, so the recording was stopped and saved." };
            finish(handle, a, Some(why));
            return;
        }
    }
}

pub fn finish(handle: &AppHandle, a: &Arc<App>, note: Option<&str>) {
    if a.busy.swap(true, Ordering::AcqRel) {
        // Still counting down: stopping now means "never mind".
        a.cancel_countdown.store(true, Ordering::Relaxed);
        return;
    }
    let s = a.session.lock().take();
    if let Some(s) = s {
        let _ = handle.emit("recording-saving", ());
        let set = a.settings.lock().clone();
        let r = s.finish(&a.lib(), set.default_style.unwrap_or_default(), set.auto_zoom).and_then(|p| a.db.put_project(&p).map(|()| p.id));
        windows::recording_over(handle);
        match r {
            Ok(id) => {
                let _ = handle.emit_to("main", "recording-finished", serde_json::json!({ "id": id, "note": note }));
            }
            Err(e) => {
                tracing::error!("finishing the recording: {e}");
                let _ = handle.emit_to("main", "recording-failed", e.to_string());
            }
        }
    }
    a.busy.store(false, Ordering::Release);
}

#[tauri::command]
pub async fn stop_recording(handle: AppHandle, app: Shared<'_>) -> Result<()> {
    let a = Arc::clone(&app);
    let _ = tauri::async_runtime::spawn_blocking(move || finish(&handle, &a, None)).await;
    Ok(())
}

#[tauri::command]
pub fn pause_recording(app: Shared<'_>, paused: bool) {
    if let Some(s) = app.session.lock().as_ref() {
        s.pause(paused);
    }
}

#[tauri::command]
pub async fn discard_recording(handle: AppHandle, app: Shared<'_>) -> Result<()> {
    if app.busy.load(Ordering::Acquire) {
        app.cancel_countdown.store(true, Ordering::Relaxed);
        return Ok(());
    }
    let r = work(&app, |a| {
        let s = a.session.lock().take();
        s.map_or(Ok(()), |s| s.discard(&a.lib()))
    })
    .await;
    windows::recording_over(&handle);
    handle.emit("recording-cancelled", ())?;
    r
}

#[tauri::command]
pub fn recording_status(app: Shared<'_>) -> Status {
    app.session.lock().as_ref().map(Session::status).unwrap_or_default()
}
