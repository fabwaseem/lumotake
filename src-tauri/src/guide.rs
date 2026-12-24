// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Writes the steps of a recording as a guide: a web page, the same text as Markdown, and one picture per step.
use crate::core::events::Log;
use crate::core::model::Project;
use crate::core::pages::{file_name, pages};
use crate::core::steps::shown;
use crate::error::{AppError, Result};
use crate::platform::sources::jpeg;
use crate::preview::Renderer;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Creates a new folder inside `parent` and returns it. Nothing that exists is touched.
pub fn write(dir: &Path, p: &Project, log: &Log, parent: &Path, stop: &AtomicBool, tell: &mut dyn FnMut(f64)) -> Result<PathBuf> {
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(AppError::invalid("That folder does not exist. Choose another place to save."));
    }
    let mut r = Renderer::open(dir, p, log)?;
    // A guide has its own headings, and a still picture has nothing to blur.
    r.stage.style.steps = false;
    r.stage.style.motion_blur = false;
    let list = shown(&p.edit.steps, &r.stage.tl);
    if list.is_empty() {
        return Err(AppError::invalid("There are no steps yet. Find the steps first."));
    }
    let base = format!("{} guide", file_name(&p.name));
    let to = (1..1000)
        .map(|n| parent.join(if n == 1 { base.clone() } else { format!("{base} {n}") }))
        .find(|d| !d.exists())
        .ok_or_else(|| AppError::invalid("Too many guides with this name are in that folder. Choose another place to save."))?;
    std::fs::create_dir(&to)?;
    let made = (|| {
        std::fs::create_dir(to.join("images"))?;
        let (w, h) = r.stage.size(1080);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut steps = Vec::new();
        for (i, s) in list.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::Cancelled);
            }
            r.pixels(s.shot, w, h, &mut px)?;
            let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            let pic = format!("images/step-{:02}.jpg", i + 1);
            std::fs::write(to.join(&pic), jpeg(&rgb, w, h, 90)?)?;
            steps.push((s.step.title.clone(), s.step.note.clone(), pic));
            tell((i + 1) as f64 / list.len() as f64);
        }
        let (page, text) = pages(&p.name, &steps);
        std::fs::write(to.join("index.html"), page)?;
        std::fs::write(to.join("guide.md"), text)?;
        Ok(())
    })();
    if let Err(e) = made {
        // Only what this run created.
        let _ = std::fs::remove_dir_all(&to);
        return Err(e);
    }
    Ok(to)
}
