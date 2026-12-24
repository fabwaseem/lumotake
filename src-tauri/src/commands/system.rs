// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::{Shared, work};
use crate::error::{AppError, Result};
use crate::settings::Settings;
use crate::windows;
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

/// Fill both in to switch updates on; see README.
const UPDATE_ENDPOINT: &str = "";
const UPDATE_KEY: &str = "";

pub fn updates_ready() -> bool {
    !UPDATE_ENDPOINT.is_empty() && !UPDATE_KEY.is_empty()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    settings: Settings,
    version: String,
    library: String,
    data: String,
    updates: bool,
    /// Generated devices are in use. Shown in the interface so nobody mistakes them for real ones.
    rig: bool,
    hotkey_problem: Option<String>,
}

#[tauri::command]
pub async fn boot(handle: AppHandle, app: Shared<'_>) -> Result<Boot> {
    let problem = windows::hotkey_problem(&handle);
    let version = handle.package_info().version.to_string();
    work(&app, move |a| {
        Ok(Boot {
            settings: a.settings.lock().clone(),
            version,
            library: a.lib().0.display().to_string(),
            data: a.data.display().to_string(),
            updates: updates_ready(),
            rig: a.rig.is_some(),
            hotkey_problem: problem,
        })
    })
    .await
}

/// Returns a sentence when a hotkey could not be registered.
#[tauri::command]
pub async fn save_settings(handle: AppHandle, app: Shared<'_>, settings: Settings) -> Result<Option<String>> {
    let old = app.settings.lock().clone();
    // The library only moves through `move_library`.
    let next = Settings { library: old.library.clone(), ..settings };
    let keys = (old.hotkey_record != next.hotkey_record) || (old.hotkey_pause != next.hotkey_pause);
    work(&app, move |a| a.save_settings(next)).await?;
    if keys {
        windows::register_hotkeys(&handle);
    }
    Ok(windows::hotkey_problem(&handle))
}

#[tauri::command]
pub fn show_main(window: WebviewWindow) -> Result<()> {
    window.show()?;
    Ok(())
}

#[tauri::command]
pub fn maximize_area(window: WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Result<()> {
    windows::snap::place(&window, x, y, width, height)
}

#[tauri::command]
pub fn open_library(app: Shared<'_>) -> Result<()> {
    tauri_plugin_opener::open_path(app.lib().0, None::<&str>).map_err(|_| AppError::invalid("Explorer could not open the library folder."))
}

/// The licences of everything inside Lumotake, in the user's text editor.
#[tauri::command]
pub fn open_notices(handle: AppHandle) -> Result<()> {
    let missing = || AppError::invalid("The licence list is missing. Install Lumotake again to get it back.");
    let p = handle.path().resolve("licenses/third-party.txt", tauri::path::BaseDirectory::Resource).map_err(|_| missing())?;
    if !p.is_file() {
        return Err(missing());
    }
    tauri_plugin_opener::open_path(p, None::<&str>).map_err(|_| AppError::invalid("The licence list could not be opened."))
}

/// One of the project's own pages, in the browser. The page names it and never sends an address.
#[tauri::command]
pub fn open_page(page: String) -> Result<()> {
    let url = match page.as_str() {
        "website" => "https://fabwaseem.com/",
        "source" => "https://github.com/fabwaseem/lumotake",
        "licence" => "https://www.gnu.org/licenses/agpl-3.0.html",
        _ => return Err(AppError::invalid("There is no such page.")),
    };
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|_| AppError::invalid("Your browser could not be opened."))
}

/// Checks the owner's update server. Unavailable until it is configured.
#[tauri::command]
pub async fn check_update(handle: AppHandle) -> Result<Option<String>> {
    use tauri_plugin_updater::UpdaterExt;
    if !updates_ready() {
        return Err(AppError::invalid("Updates are not set up in this build."));
    }
    let bad = |_| AppError::invalid("The update server could not be reached. Check your connection and try again.");
    let url = UPDATE_ENDPOINT.parse().map_err(|_| AppError::invalid("The update address is not valid."))?;
    let up = handle.updater_builder().pubkey(UPDATE_KEY).endpoints(vec![url]).map_err(bad)?.build().map_err(bad)?;
    let Some(u) = up.check().await.map_err(bad)? else { return Ok(None) };
    let v = u.version.clone();
    u.download_and_install(|_, _| {}, || {}).await.map_err(bad)?;
    Ok(Some(v))
}

#[tauri::command]
pub fn quit(handle: AppHandle) {
    if let Some(a) = handle.try_state::<std::sync::Arc<crate::state::App>>() && let Err(e) = a.flush() {
        tracing::error!("last save failed: {e}");
    }
    handle.exit(0);
}
