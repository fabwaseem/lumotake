// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::{Shared, work};
use crate::core::model::{Background, Project, Style};
use crate::db::{SavedStyle, Summary};
use crate::error::{AppError, Result};
use crate::store::{self, Library, copy_dir, dir_size, new_id, now};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::ipc::{Channel, Response};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    id: String,
    name: String,
    started_at: i64,
    bytes: u64,
}

#[tauri::command]
pub async fn projects(app: Shared<'_>, trashed: bool) -> Result<Vec<Summary>> {
    work(&app, move |a| a.db.projects(trashed)).await
}

#[tauri::command]
pub async fn unfinished(app: Shared<'_>) -> Result<Vec<Unfinished>> {
    work(&app, |a| {
        let lib = a.lib();
        let live = a.session.lock().as_ref().map(|s| s.id.clone());
        Ok(lib
            .unfinished()
            .into_iter()
            .filter(|(id, _)| Some(id) != live.as_ref())
            .map(|(id, m)| Unfinished { bytes: lib.size(&id), id, name: m.name, started_at: m.started_at })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn recover(app: Shared<'_>, id: String) -> Result<Project> {
    work(&app, move |a| {
        let lib = a.lib();
        let (_, m) = lib.unfinished().into_iter().find(|(i, _)| *i == id).ok_or_else(|| AppError::invalid("That recording is no longer there."))?;
        let s = a.settings.lock().clone();
        let p = crate::recorder::assemble(&lib, &id, &lib.dir(&id)?, &m, s.default_style.unwrap_or_default(), s.auto_zoom)?;
        a.db.put_project(&p)?;
        Ok(p)
    })
    .await
}

#[tauri::command]
pub async fn discard_unfinished(app: Shared<'_>, id: String) -> Result<()> {
    work(&app, move |a| a.lib().discard(&id)).await
}

#[tauri::command]
pub async fn create_sample(app: Shared<'_>) -> Result<Project> {
    work(&app, |a| {
        let p = crate::sample::create(&a.lib())?;
        a.db.put_project(&p)?;
        Ok(p)
    })
    .await
}

#[tauri::command]
pub async fn thumb(app: Shared<'_>, id: String) -> Result<Response> {
    work(&app, move |a| Ok(Response::new(std::fs::read(a.lib().dir(&id)?.join(store::THUMB)).unwrap_or_default()))).await
}

#[tauri::command]
pub async fn rename_project(app: Shared<'_>, id: String, name: String) -> Result<()> {
    work(&app, move |a| {
        let name = name.trim().chars().take(120).collect::<String>();
        if name.is_empty() {
            return Err(AppError::invalid("Give the project a name with at least one letter."));
        }
        a.flush()?;
        let mut open = a.open.lock();
        let mut p = match open.as_mut().filter(|o| o.project.id == id) {
            Some(o) => {
                o.project.name = name.clone();
                o.project.clone()
            }
            None => a.lib().load(&id)?,
        };
        p.name = name;
        p.updated_at = now();
        a.lib().save(&p)?;
        a.db.put_project(&p)
    })
    .await
}

fn close_if(a: &crate::state::App, id: &str) -> Result<()> {
    a.flush()?;
    let mut o = a.open.lock();
    if o.as_ref().is_some_and(|o| o.project.id == id) {
        *a.mixer.lock() = None;
        *o = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_project(app: Shared<'_>, id: String) -> Result<()> {
    work(&app, move |a| {
        close_if(a, &id)?;
        a.lib().trash(&id)?;
        a.db.trash(&id, Some(now()))
    })
    .await
}

#[tauri::command]
pub async fn restore_project(app: Shared<'_>, id: String) -> Result<()> {
    work(&app, move |a| {
        a.lib().restore(&id)?;
        a.db.trash(&id, None)
    })
    .await
}

/// Permanently delete everything in the deleted list.
#[tauri::command]
pub async fn empty_deleted(app: Shared<'_>) -> Result<u32> {
    work(&app, |a| {
        let list = a.db.projects(true)?;
        for p in &list {
            a.lib().purge(&p.id)?;
            a.db.forget(&p.id)?;
        }
        Ok(list.len() as u32)
    })
    .await
}

#[tauri::command]
pub async fn duplicate_project(app: Shared<'_>, id: String) -> Result<Project> {
    work(&app, move |a| {
        a.flush()?;
        let lib = a.lib();
        let mut p = lib.load(&id)?;
        p.id = new_id();
        p.name = format!("{} copy", p.name);
        (p.created_at, p.updated_at) = (now(), now());
        let to = lib.dir(&p.id)?;
        let made = copy_dir(&lib.dir(&id)?, &to, &mut |_| true).and_then(|()| lib.save(&p));
        if let Err(e) = made {
            let _ = std::fs::remove_dir_all(&to);
            return Err(e);
        }
        a.db.put_project(&p)?;
        Ok(p)
    })
    .await
}

#[tauri::command]
pub async fn styles(app: Shared<'_>) -> Result<Vec<SavedStyle>> {
    work(&app, |a| a.db.styles()).await
}

fn style_dir(data: &Path) -> PathBuf {
    data.join("styles")
}

/// Saved styles keep their own copy of a background picture.
#[tauri::command]
pub async fn save_style(app: Shared<'_>, project: String, name: String, mut style: Style) -> Result<SavedStyle> {
    work(&app, move |a| {
        let name = name.trim().chars().take(60).collect::<String>();
        if name.is_empty() {
            return Err(AppError::invalid("Give the style a name."));
        }
        style.sanitize();
        let id = new_id();
        if let Background::Image { file, .. } = &mut style.background && !file.is_empty() {
            let from = a.lib().dir(&project)?.join(&*file);
            let kept = format!("{id}.{}", from.extension().and_then(|e| e.to_str()).unwrap_or("jpg"));
            std::fs::create_dir_all(style_dir(&a.data))?;
            std::fs::copy(from, style_dir(&a.data).join(&kept))?;
            *file = kept;
        }
        let s = SavedStyle { id, name, style };
        a.db.put_style(&s, now())?;
        Ok(s)
    })
    .await
}

/// Returns the style ready for `project`, with its picture copied into the project.
#[tauri::command]
pub async fn apply_style(app: Shared<'_>, project: String, id: String) -> Result<Style> {
    work(&app, move |a| {
        let s = a.db.styles()?.into_iter().find(|s| s.id == id).ok_or_else(|| AppError::invalid("That style was deleted."))?;
        if let Background::Image { file, .. } = &s.style.background && !file.is_empty() {
            std::fs::copy(style_dir(&a.data).join(file), a.lib().dir(&project)?.join(file))?;
        }
        Ok(s.style)
    })
    .await
}

#[tauri::command]
pub async fn delete_style(app: Shared<'_>, id: String) -> Result<()> {
    work(&app, move |a| {
        if let Some(s) = a.db.styles()?.into_iter().find(|s| s.id == id)
            && let Background::Image { file, .. } = &s.style.background
            && !file.is_empty()
        {
            let _ = std::fs::remove_file(style_dir(&a.data).join(file));
        }
        a.db.delete_style(&id)
    })
    .await
}

#[derive(Clone, Serialize)]
pub struct CopyStep {
    done: u64,
    total: u64,
}

fn target_dir(p: &str) -> Result<PathBuf> {
    let p = PathBuf::from(p);
    if !p.is_absolute() || !p.is_dir() {
        return Err(AppError::invalid("That folder does not exist. Choose another one."));
    }
    Ok(p)
}

fn begin(a: &crate::state::App) -> Result<Arc<AtomicBool>> {
    let mut j = a.job.lock();
    if j.is_some() {
        return Err(AppError::invalid("Another export or copy is running. Wait for it or cancel it first."));
    }
    let c = Arc::new(AtomicBool::new(false));
    *j = Some(c.clone());
    Ok(c)
}

/// Copy every project, saved style and setting into a new folder.
#[tauri::command]
pub async fn export_all(app: Shared<'_>, folder: String, name: String, tell: Channel<CopyStep>) -> Result<PathBuf> {
    work(&app, move |a| {
        a.flush()?;
        let safe: String = name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect();
        let to = target_dir(&folder)?.join(safe.trim_matches(['.', ' ']));
        if to.exists() {
            return Err(AppError::invalid("A folder with that name already exists there. Choose another place."));
        }
        let cancel = begin(a)?;
        let lib = a.lib();
        let ids = lib.ids();
        let total: u64 = ids.iter().map(|i| lib.size(i)).sum();
        let mut done = 0;
        let mut go = || -> Result<()> {
            for id in &ids {
                copy_dir(&lib.dir(id)?, &to.join("projects").join(id), &mut |n| {
                    done += n;
                    let _ = tell.send(CopyStep { done, total });
                    !cancel.load(Ordering::Relaxed)
                })?;
            }
            std::fs::create_dir_all(&to)?;
            std::fs::write(to.join("settings.json"), serde_json::to_string_pretty(&*a.settings.lock())?)?;
            std::fs::write(to.join("styles.json"), serde_json::to_string_pretty(&a.db.styles()?)?)?;
            if style_dir(&a.data).is_dir() {
                copy_dir(&style_dir(&a.data), &to.join("styles"), &mut |_| true)?;
            }
            Ok(())
        };
        let r = go();
        *a.job.lock() = None;
        if r.is_err() {
            let _ = std::fs::remove_dir_all(&to);
        }
        r.map(|()| to)
    })
    .await
}

/// Move the library. Originals are removed only after every copy succeeded.
#[tauri::command]
pub async fn move_library(app: Shared<'_>, folder: String, tell: Channel<CopyStep>) -> Result<PathBuf> {
    work(&app, move |a| {
        if a.session.lock().is_some() {
            return Err(AppError::invalid("Stop the recording before moving the library."));
        }
        let root = target_dir(&folder)?;
        let to = if root.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Lumotake")) { root } else { root.join("Lumotake") };
        let from = a.lib();
        if to == from.0 {
            return Ok(to);
        }
        if to.starts_with(&from.0) {
            return Err(AppError::invalid("Choose a folder outside the current library."));
        }
        a.flush()?;
        *a.mixer.lock() = None;
        *a.open.lock() = None;
        let cancel = begin(a)?;
        let r = shift(&from, &to, &cancel, &tell);
        *a.job.lock() = None;
        r?;
        let lib = Library::open(to.clone())?;
        *a.library.lock() = lib;
        let mut s = a.settings.lock().clone();
        s.library = Some(to.clone());
        a.save_settings(s)?;
        a.sync_index()?;
        Ok(to)
    })
    .await
}

fn shift(from: &Library, to: &Path, cancel: &AtomicBool, tell: &Channel<CopyStep>) -> Result<()> {
    std::fs::create_dir_all(to)?;
    let items: Vec<PathBuf> = std::fs::read_dir(&from.0)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    let name = |p: &PathBuf| p.file_name().map(|n| to.join(n)).ok_or_else(|| AppError::invalid("A folder in the library has no name."));
    for p in &items {
        if name(p)?.exists() {
            return Err(AppError::invalid("That folder already holds some of these projects. Choose an empty one."));
        }
    }
    let total: u64 = items.iter().map(|p| dir_size(p)).sum();
    let mut done = 0;
    let mut made: Vec<PathBuf> = Vec::new();
    for p in &items {
        let dst = name(p)?;
        made.push(dst.clone());
        let r = copy_dir(p, &dst, &mut |n| {
            done += n;
            let _ = tell.send(CopyStep { done, total });
            !cancel.load(Ordering::Relaxed)
        });
        if let Err(e) = r {
            for m in &made {
                let _ = std::fs::remove_dir_all(m);
            }
            return Err(e);
        }
    }
    for p in &items {
        std::fs::remove_dir_all(p)?;
    }
    Ok(())
}

pub fn start_job(a: &crate::state::App) -> Result<Arc<AtomicBool>> {
    begin(a)
}
