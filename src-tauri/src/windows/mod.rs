// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! App windows, tray icon and global hotkeys.
pub mod snap;

use crate::commands::record;
use crate::error::{AppError, Result};
use crate::platform::sources::{Pick, displays};
use crate::state::App;
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::HSTRING;

const HUD: (f64, f64) = (392.0, 56.0);

pub fn free_space(p: &Path) -> Option<u64> {
    let mut n = 0u64;
    // SAFETY: valid out pointer.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p), Some(&mut n), None, None).ok()? };
    Some(n)
}

/// The small control bar. It is excluded from screen capture.
pub fn open_hud(app: &AppHandle, pick: &Pick) -> Result<()> {
    if let Some(m) = app.get_webview_window("main") {
        m.minimize()?;
    }
    if let Some(old) = app.get_webview_window("hud") {
        old.destroy()?;
    }
    let all = displays();
    let on = match pick {
        Pick::Display { id } | Pick::Region { id, .. } => all.iter().find(|d| d.id == *id),
        Pick::Window { .. } => None,
    }
    .or(all.first());
    let w = WebviewWindowBuilder::new(app, "hud", WebviewUrl::App("index.html?view=hud".into()))
        .title("Lumotake recording")
        .inner_size(HUD.0, HUD.1)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .content_protected(true)
        .shadow(true)
        .focused(false)
        .visible(false)
        .build()?;
    if let Some(d) = on {
        let (pw, ph) = ((HUD.0 * d.scale) as i32, (HUD.1 * d.scale) as i32);
        let x = d.x + (d.width as i32 - pw) / 2;
        let y = d.y + d.height as i32 - ph - (72.0 * d.scale) as i32;
        w.set_position(PhysicalPosition::new(x, y))?;
        w.set_size(PhysicalSize::new(pw as u32, ph as u32))?;
    }
    Ok(())
}

pub fn recording_over(app: &AppHandle) {
    if let Some(h) = app.get_webview_window("hud") {
        let _ = h.destroy();
    }
    tray_recording(app, false);
    show_main(app);
}

pub fn show_main(app: &AppHandle) {
    if let Some(m) = app.get_webview_window("main") {
        let _ = m.show();
        let _ = m.unminimize();
        let _ = m.set_focus();
    }
}

/// A full-screen sheet for drawing the area to record.
pub fn open_region(app: &AppHandle, display: &str) -> Result<()> {
    let d = displays().into_iter().find(|d| d.id == display).ok_or_else(|| AppError::Capture("that display is not connected".into()))?;
    if let Some(old) = app.get_webview_window("region") {
        old.destroy()?;
    }
    if let Some(m) = app.get_webview_window("main") {
        m.minimize()?;
    }
    let url = format!("index.html?view=region&display={}&w={}&h={}", d.id, d.width, d.height);
    let w = WebviewWindowBuilder::new(app, "region", WebviewUrl::App(url.into()))
        .title("Choose an area")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()?;
    w.set_position(PhysicalPosition::new(d.x, d.y))?;
    w.set_size(PhysicalSize::new(d.width, d.height))?;
    w.show()?;
    w.set_focus()?;
    Ok(())
}

struct Tray {
    stop: MenuItem<tauri::Wry>,
    start: MenuItem<tauri::Wry>,
}

#[derive(Default)]
pub struct Hotkeys(Mutex<Option<String>>);

pub fn build_tray(app: &AppHandle) -> Result<()> {
    let start = MenuItem::with_id(app, "record", "New recording", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop and save", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Lumotake", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &start, &stop, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut b = TrayIconBuilder::with_id("tray").tooltip("Lumotake").menu(&menu).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        b = b.icon(i.clone());
    }
    b.on_menu_event(|app, e| match e.id().as_ref() {
        "record" => {
            show_main(app);
            let _ = app.emit_to("main", "new-recording", ());
        }
        "stop" => stop_in_background(app),
        "open" => show_main(app),
        "quit" => {
            let app = app.clone();
            std::thread::spawn(move || {
                // Quitting must never lose a recording.
                if let Some(a) = app.try_state::<Arc<App>>() && a.session.lock().is_some() {
                    record::finish(&app, &a, None);
                }
                crate::commands::system::quit(app);
            });
        }
        _ => {}
    })
    .on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            show_main(t.app_handle());
        }
    })
    .build(app)?;
    app.manage(Tray { stop, start });
    Ok(())
}

pub fn tray_recording(app: &AppHandle, on: bool) {
    if let Some(t) = app.try_state::<Tray>() {
        let _ = t.stop.set_enabled(on);
        let _ = t.start.set_enabled(!on);
    }
    if let Some(t) = app.tray_by_id("tray") {
        let _ = t.set_tooltip(Some(if on { "Lumotake is recording" } else { "Lumotake" }));
        let icon = if on { tauri::image::Image::from_bytes(include_bytes!("../../icons/tray-recording.png")).ok() } else { app.default_window_icon().cloned() };
        let _ = t.set_icon(icon);
    }
}

fn stop_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(a) = app.try_state::<Arc<App>>() {
            record::finish(&app, &a, None);
        }
    });
}

pub fn register_hotkeys(app: &AppHandle) {
    let Some(a) = app.try_state::<Arc<App>>() else { return };
    let s = a.settings.lock().clone();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut bad = Vec::new();
    for (keys, pause) in [(s.hotkey_record, false), (s.hotkey_pause, true)] {
        if keys.trim().is_empty() {
            continue;
        }
        let ok = keys.parse::<Shortcut>().is_ok_and(|k| {
            gs.on_shortcut(k, move |app, _, e| {
                if e.state == ShortcutState::Pressed {
                    pressed(app, pause);
                }
            })
            .is_ok()
        });
        if !ok {
            bad.push(keys);
        }
    }
    let msg = (!bad.is_empty()).then(|| format!("{} is used by another program. Choose a different shortcut in Settings.", bad.join(" and ")));
    if let Some(h) = app.try_state::<Hotkeys>() {
        *h.0.lock() = msg;
    }
}

pub fn hotkey_problem(app: &AppHandle) -> Option<String> {
    app.try_state::<Hotkeys>()?.0.lock().clone()
}

fn pressed(app: &AppHandle, pause: bool) {
    let Some(a) = app.try_state::<Arc<App>>() else { return };
    let live = a.session.lock().as_ref().map(crate::recorder::Session::status);
    match (live, pause) {
        (Some(s), true) => {
            if let Some(x) = a.session.lock().as_ref() {
                x.pause(!s.paused);
            }
        }
        (Some(_), false) => stop_in_background(app),
        (None, false) if !a.busy.load(Ordering::Acquire) => {
            // The interface knows the last source, so it starts the recording.
            let _ = app.emit_to("main", "hotkey-record", ());
        }
        _ => {}
    }
}
