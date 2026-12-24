// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Starts the desktop app: plugins, windows, tray, hotkeys and the commands the page may call.
use crate::state::App;
use crate::{commands, windows};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Manager, WindowEvent};
use tauri_plugin_window_state::StateFlags;

/// Logs stay on this PC and never contain keys, titles or file contents.
fn logging(dir: &std::path::Path) {
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .max_log_files(5)
        .filename_prefix("lumotake")
        .filename_suffix("log")
        .build(dir.join("logs"));
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn,lumotake_lib=info".into());
    if let Ok(f) = file {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(std::sync::Mutex::new(f)).try_init();
    }
}

pub fn run() {
    let states = tauri_plugin_window_state::Builder::default()
        .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
        .with_denylist(&["hud", "region"])
        .build();
    let mut b = tauri::Builder::default();
    // Debug test runs use their own data folder and must not hand over to the user's copy.
    if !cfg!(debug_assertions) || std::env::var_os("LUMOTAKE_DATA_DIR").is_none() {
        b = b.plugin(tauri_plugin_single_instance::init(|app, _, _| windows::show_main(app)));
    }
    if commands::system::updates_ready() {
        b = b.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let r = b
        .plugin(states)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let h = app.handle().clone();
            let data = app.path().app_local_data_dir()?;
            let videos = app.path().video_dir().unwrap_or_else(|_| data.clone());
            let a = Arc::new(App::start(data, videos)?);
            logging(&a.data);
            app.manage(a.clone());
            app.manage(windows::Hotkeys::default());
            windows::build_tray(&h)?;
            windows::register_hotkeys(&h);
            std::thread::Builder::new().name("autosave".into()).spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(700));
                    if let Err(e) = a.flush() {
                        tracing::error!("autosave: {e}");
                        use tauri::Emitter;
                        let _ = h.emit_to("main", "save-failed", e.to_string());
                    }
                }
            })?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" && let WindowEvent::CloseRequested { api, .. } = e {
                let app = w.app_handle();
                let Some(a) = app.try_state::<Arc<App>>() else { return };
                let live = a.session.lock().is_some();
                if live || a.settings.lock().background {
                    api.prevent_close();
                    let _ = w.hide();
                } else {
                    commands::system::quit(app.clone());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::boot, commands::system::save_settings, commands::system::show_main, commands::system::maximize_area,
            commands::system::open_library,
            commands::system::open_notices, commands::system::open_page, commands::system::check_update, commands::system::quit,
            commands::library::projects, commands::library::unfinished, commands::library::recover, commands::library::discard_unfinished,
            commands::library::create_sample, commands::library::thumb, commands::library::rename_project, commands::library::delete_project,
            commands::library::restore_project, commands::library::empty_deleted, commands::library::duplicate_project,
            commands::library::styles, commands::library::save_style, commands::library::apply_style, commands::library::delete_style,
            commands::library::export_all, commands::library::move_library,
            commands::editor::open_project, commands::editor::close_project, commands::editor::update_edit, commands::editor::save_now,
            commands::editor::preview_buffer, commands::editor::preview_frame, commands::editor::preview_audio, commands::editor::waveform, commands::editor::filmstrip,
            commands::editor::suggest_zooms, commands::editor::tidy, commands::editor::find_steps, commands::editor::export_guide, commands::editor::frame_place, commands::editor::find_private, commands::editor::replace_part, commands::editor::undo_replace, commands::editor::import_background, commands::editor::export_video,
            commands::editor::cancel_job, commands::editor::reveal_export, commands::editor::play_export,
            commands::record::list_sources, commands::record::source_thumb, commands::record::list_devices, commands::record::monitor,
            commands::record::monitor_levels, commands::record::camera_frame, commands::record::pick_region, commands::record::region_done,
            commands::record::start_recording, commands::record::stop_recording, commands::record::pause_recording,
            commands::record::discard_recording, commands::record::recording_status,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = r {
        tracing::error!("Lumotake could not start: {e}");
    }
}
