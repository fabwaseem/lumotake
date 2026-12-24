// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::{Shared, library::start_job, work};
use crate::core::events::Log;
use crate::core::model::{Clip, Cover, Edit, Project, Take, Zoom};
use crate::core::scene::Stage;
use crate::core::steps::Step;
use crate::core::takes;
use crate::core::wav::peaks;
use crate::core::{align::RATE, autozoom};
use crate::error::{AppError, Result};
use crate::export::{self, Job, Progress, Report, Spec};
use crate::preview::{self, Derived, Open, Renderer, derive, mixer};
use crate::{guide, scan, store};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::ipc::{Channel, Response};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    project: Project,
    derived: Derived,
    /// Click and shortcut moments in source time, drawn as marks on the timeline.
    clicks: Vec<f64>,
    keys: Vec<(f64, String)>,
    typing: Vec<(f64, f64)>,
}

fn opened(o: &Open) -> Opened {
    Opened {
        derived: derive(&o.renderer.stage, &o.project.edit),
        clicks: o.log.clicks.iter().map(|c| c.t).collect(),
        keys: o.log.keys.iter().filter(|k| !k.special).map(|k| (k.t, k.label.clone())).collect(),
        typing: o.log.typing.iter().map(|t| (t.t, t.end)).collect(),
        project: o.project.clone(),
    }
}

#[tauri::command]
pub async fn open_project(app: Shared<'_>, id: String) -> Result<Opened> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let project = lib.load(&id)?;
        let (dir, log) = (lib.dir(&id)?, lib.full_log(&project)?);
        let renderer = Renderer::open(&dir, &project, &log)?;
        *a.mixer.lock() = Some(mixer(&dir, &project));
        let o = Open { dir, project, log, renderer, seq: 0 };
        let r = opened(&o);
        *a.open.lock() = Some(o);
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn close_project(app: Shared<'_>) -> Result<()> {
    work(&app, |a| {
        a.flush()?;
        *a.mixer.lock() = None;
        let o = a.open.lock().take();
        if let Some(o) = o {
            // The library picture should match the last edit.
            preview::write_thumb(&o.dir, &o.project, &o.log)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn update_edit(app: Shared<'_>, id: String, mut edit: Edit) -> Result<Derived> {
    work(&app, move |a| {
        a.with_open(&id, |o| {
            edit.sanitize(o.project.media.duration);
            let sound = o.project.edit.clips != edit.clips || o.project.edit.audio != edit.audio;
            o.project.edit = edit;
            o.project.updated_at = store::now();
            o.renderer.stage = Stage::new(&o.project.media, &o.project.edit, &o.log);
            if sound {
                *a.mixer.lock() = Some(mixer(&o.dir, &o.project));
            }
            *a.dirty.lock() = Some(o.project.clone());
            Ok(derive(&o.renderer.stage, &o.project.edit))
        })
    })
    .await
}

#[tauri::command]
pub async fn save_now(app: Shared<'_>) -> Result<()> {
    work(&app, |a| a.flush()).await
}

/// Hand the page memory for `bytes` of preview pictures.
#[tauri::command]
pub async fn preview_buffer(window: tauri::WebviewWindow, app: Shared<'_>, bytes: u32) -> Result<()> {
    work(&app, move |a| a.shared.offer(&window, bytes as usize)).await
}

/// Draw one finished frame as RGBA into the shared memory. The same drawing code writes the
/// exported file. False when a newer frame was drawn first, so this one is not needed.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn preview_frame(app: Shared<'_>, id: String, t: f64, width: u32, height: u32, slot: u32, seq: u64) -> Result<bool> {
    work(&app, move |a| {
        if !(16..=4096).contains(&width) || !(16..=4096).contains(&height) || slot > 7 || !t.is_finite() {
            return Err(AppError::invalid("The preview size is not valid."));
        }
        a.with_open(&id, |o| {
            // Requests run on several threads and may arrive out of order. Going back is slow.
            if seq <= o.seq {
                return Ok(false);
            }
            o.seq = seq;
            let len = width as usize * height as usize * 4;
            let ok = a.shared.fill(slot as usize * len, len, |px| o.renderer.pixels(t, width, height, px))?;
            if ok { Ok(true) } else { Err(AppError::invalid("The preview is not ready yet.")) }
        })
    })
    .await
}

/// Finished sound as 32-bit float stereo.
#[tauri::command]
pub async fn preview_audio(app: Shared<'_>, start: u64, frames: u32) -> Result<Response> {
    work(&app, move |a| {
        let mut pcm = vec![0f32; frames.min(RATE * 2) as usize * 2];
        if let Some(m) = a.mixer.lock().as_mut() {
            m.render(start, &mut pcm);
        }
        Ok(Response::new(bytemuck::cast_slice(&pcm).to_vec()))
    })
    .await
}

fn track_file(track: &str) -> Result<&'static str> {
    match track {
        "mic" => Ok(store::MIC),
        "system" => Ok(store::SYSTEM),
        _ => Err(AppError::invalid("There is no such track.")),
    }
}

#[tauri::command]
pub async fn waveform(app: Shared<'_>, id: String, track: String, buckets: u32) -> Result<Response> {
    work(&app, move |a| {
        let lib = a.lib();
        let mut s = preview::sound(&lib.dir(&id)?, &lib.load(&id)?.media, track_file(&track)?);
        Ok(Response::new(peaks(&mut s, buckets.clamp(1, 400_000) as usize)))
    })
    .await
}

/// Width and height as two little-endian numbers, then RGBA.
#[tauri::command]
pub async fn filmstrip(app: Shared<'_>, id: String, count: u32, height: u32) -> Result<Response> {
    work(&app, move |a| {
        let lib = a.lib();
        let p = lib.load(&id)?;
        let (w, h, px) = preview::filmstrip(&lib.dir(&id)?, &p, count.clamp(1, 64), height.clamp(16, 160) & !1)?;
        let mut out = Vec::with_capacity(px.len() + 8);
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&px);
        Ok(Response::new(out))
    })
    .await
}

#[tauri::command]
pub async fn suggest_zooms(app: Shared<'_>, id: String) -> Result<Vec<Zoom>> {
    work(&app, move |a| a.with_open(&id, |o| Ok(autozoom::suggest(&o.log, o.project.media.duration)))).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tidied {
    clips: Vec<Clip>,
    cut: u32,
    sped: u32,
}

/// Clips without the dead time. The interface applies them, so undo works as for any edit.
#[tauri::command]
pub async fn tidy(app: Shared<'_>, id: String, tell: Channel<f64>) -> Result<Tidied> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let p = lib.load(&id)?;
        let (dir, log) = (lib.dir(&id)?, lib.full_log(&p)?);
        let stop = start_job(a)?;
        let r = scan::tidy(&dir, &p, &log, &stop, &mut |v| {
            let _ = tell.send(v);
        });
        *a.job.lock() = None;
        let (clips, d) = r?;
        Ok(Tidied { clips, cut: d.cut, sped: d.sped })
    })
    .await
}

/// Read every picture of the recording and return covers for the private information in it.
#[tauri::command]
pub async fn find_private(app: Shared<'_>, id: String, tell: Channel<f64>) -> Result<Vec<Cover>> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let p = lib.load(&id)?;
        let own = a.settings.lock().private_words.clone();
        let stop = start_job(a)?;
        let r = scan::private(&lib.dir(&id)?, &p, &own, &stop, &mut |v| {
            let _ = tell.send(v);
        });
        *a.job.lock() = None;
        r
    })
    .await
}

/// Split the recording into named steps.
#[tauri::command]
pub async fn find_steps(app: Shared<'_>, id: String, tell: Channel<f64>) -> Result<Vec<Step>> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let p = lib.load(&id)?;
        let log = lib.full_log(&p)?;
        let own = a.settings.lock().private_words.clone();
        let stop = start_job(a)?;
        let r = scan::steps(&lib.dir(&id)?, &p, &log, &own, &stop, &mut |v| {
            let _ = tell.send(v);
        });
        *a.job.lock() = None;
        r
    })
    .await
}

/// Write the steps as a web page with pictures into a new folder inside `folder`.
#[tauri::command]
pub async fn export_guide(app: Shared<'_>, id: String, folder: PathBuf, tell: Channel<f64>) -> Result<PathBuf> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let p = lib.load(&id)?;
        let log = lib.full_log(&p)?;
        let stop = start_job(a)?;
        let r = guide::write(&lib.dir(&id)?, &p, &log, &folder, &stop, &mut |v| {
            let _ = tell.send(v);
        });
        *a.job.lock() = None;
        let to = r?;
        *a.last_export.lock() = Some(to.join("index.html"));
        Ok(to)
    })
    .await
}

/// Put the finished recording `take` in the place of `from..to`, in the recording's own time.
/// `keep_sound` lays only its picture under the voice that is there. Returns whether that was possible.
#[tauri::command]
pub async fn replace_part(app: Shared<'_>, id: String, take: String, from: f64, to: f64, keep_sound: bool) -> Result<bool> {
    work(&app, move |a| {
        a.flush()?;
        if id == take || !from.is_finite() || !to.is_finite() {
            return Err(AppError::invalid("That part cannot be replaced."));
        }
        let lib = a.lib();
        let before = lib.load(&id)?;
        let t = lib.load(&take)?;
        if !t.media.takes.is_empty() || t.media.duration < 0.2 {
            return Err(AppError::invalid("The new take is too short to use. It is in your library."));
        }
        let mut p = before.clone();
        let dir = lib.adopt(&id, &take)?;
        let piece = Take { dir, len: t.media.duration, width: t.media.width, height: t.media.height, ..Take::default() };
        let fitted = if keep_sound { takes::under(&p.media, &p.edit, &piece, from, to) } else { None };
        let kept = fitted.is_some();
        takes::replace(&mut p.media, &mut p.edit, fitted.unwrap_or_else(|| takes::Piece::plain(piece)), t.edit.zooms, from, to);
        if !kept {
            p.media.has_mic |= t.media.has_mic;
            p.media.has_system |= t.media.has_system;
            p.media.webcam = p.media.webcam.or(t.media.webcam);
        }
        p.updated_at = store::now();
        p.edit.sanitize(p.media.duration);
        if let Err(e) = lib.save(&p) {
            // The take goes back to the library rather than getting lost.
            lib.release(&id, &take)?;
            return Err(e);
        }
        a.db.forget(&take)?;
        a.db.put_project(&p)?;
        *a.replaced.lock() = Some((before, take));
        Ok(kept)
    })
    .await
}

/// Bring the old version back. The new take becomes a recording of its own again.
#[tauri::command]
pub async fn undo_replace(app: Shared<'_>, id: String) -> Result<()> {
    work(&app, move |a| {
        let Some((before, take)) = a.replaced.lock().take().filter(|b| b.0.id == id) else {
            return Err(AppError::invalid("That can no longer be undone."));
        };
        a.flush()?;
        *a.mixer.lock() = None;
        *a.open.lock() = None;
        let lib = a.lib();
        lib.save(&before)?;
        lib.release(&id, &take)?;
        a.db.put_project(&before)?;
        a.db.put_project(&lib.load(&take)?)
    })
    .await
}

/// Where the recording is inside the picture, all as fractions.
#[derive(Serialize)]
pub struct Place {
    /// Left, top, width and height of the recording in the finished picture.
    content: [f64; 4],
    /// The part of the recording that the camera shows there.
    view: [f64; 4],
}

#[tauri::command]
pub async fn frame_place(app: Shared<'_>, id: String, t: f64) -> Result<Place> {
    work(&app, move |a| {
        a.with_open(&id, |o| {
            let st = &o.renderer.stage;
            let (w, h) = st.size(1080);
            let f = st.frame(if t.is_finite() { t } else { 0.0 }, w, h);
            let (c, [v, u]) = (f.content, f.view);
            Ok(Place {
                content: [c.x / f.w, c.y / f.h, c.w / f.w, c.h / f.h],
                view: [(v.x + u.x) / 2.0, (v.y + u.y) / 2.0, (v.w + u.w) / 2.0, (v.h + u.h) / 2.0],
            })
        })
    })
    .await
}

/// Copy a picture into the project after proving it really is one.
#[tauri::command]
pub async fn import_background(app: Shared<'_>, id: String, path: String) -> Result<String> {
    work(&app, move |a| {
        let from = PathBuf::from(&path);
        let ext = from.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) {
            return Err(AppError::invalid("Choose a PNG, JPEG, WebP or BMP picture."));
        }
        image::open(&from).map_err(|_| AppError::invalid("That picture could not be opened. It may be damaged or not really an image."))?;
        let name = format!("background-{}.{ext}", store::new_id());
        std::fs::copy(&from, a.lib().dir(&id)?.join(&name))?;
        Ok(name)
    })
    .await
}

#[tauri::command]
pub async fn export_video(app: Shared<'_>, id: String, spec: Spec, path: String, tell: Channel<Progress>) -> Result<Report> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let project = lib.load(&id)?;
        let log: Log = lib.full_log(&project)?;
        let to = PathBuf::from(path);
        export::check(&to, spec.format)?;
        let cancel = start_job(a)?;
        let dir = lib.dir(&id)?;
        let job = Job { dir: &dir, project: &project, log: &log, spec: &spec, to: &to, cancel: &cancel };
        let r = export::run(&job, &mut |p| {
            let _ = tell.send(p);
        });
        *a.job.lock() = None;
        let r = r?;
        *a.last_export.lock() = Some(r.path.clone());
        Ok(r)
    })
    .await
}

#[tauri::command]
pub fn cancel_job(app: Shared<'_>) {
    if let Some(c) = app.job.lock().as_ref() {
        c.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Show the last export in Explorer. Only that file, never a path from the interface.
#[tauri::command]
pub fn reveal_export(app: Shared<'_>) -> Result<()> {
    let p = app.last_export.lock().clone().ok_or_else(|| AppError::invalid("Nothing has been exported yet."))?;
    reveal(&p)
}

pub fn reveal(p: &Path) -> Result<()> {
    tauri_plugin_opener::reveal_item_in_dir(p).map_err(|_| AppError::invalid("Explorer could not show that file. It may have been moved."))
}

#[tauri::command]
pub fn play_export(app: Shared<'_>) -> Result<()> {
    let p = app.last_export.lock().clone().ok_or_else(|| AppError::invalid("Nothing has been exported yet."))?;
    tauri_plugin_opener::open_path(&p, None::<&str>).map_err(|_| AppError::invalid("No program could open that file. Check that it still exists."))
}
