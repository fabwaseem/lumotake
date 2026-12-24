// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Makes the sample project on the user's own PC. It is generated, never a real recording.
use crate::core::align::RATE;
use crate::core::art::Bitmap;
use crate::core::model::{Background, Edit, Media, PROJECT_VERSION, Project, Style};
use crate::core::scene::Rect;
use crate::core::wav::WavWriter;
use crate::core::{autozoom, demo};
use crate::error::{AppError, Result};
use crate::platform::gpu::Gpu;
use crate::platform::media::{VideoConfig, VideoWriter, bitrate};
use crate::store::{self, Library};
use std::io::Write;

const FPS: u32 = 30;

pub fn create(lib: &Library) -> Result<Project> {
    let id = store::new_id();
    let dir = lib.dir(&id)?;
    std::fs::create_dir_all(&dir)?;
    build(lib, &id).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })
}

fn build(lib: &Library, id: &str) -> Result<Project> {
    let dir = lib.dir(id)?;
    let (w, h) = (1920, 1080);
    let gpu = Gpu::new()?;
    let cfg = VideoConfig { w, h, fps: FPS, bitrate: bitrate(w, h, FPS, 1.0), fragmented: true, audio: false, hardware: true };
    let raw = dir.join(store::raw(store::SCREEN));
    let mut out = VideoWriter::create(&gpu, &raw, cfg)?;
    let total = (demo::LENGTH * FPS as f64) as u32;
    let batch = 6;
    for first in (0..total).step_by(batch as usize) {
        let pics: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = (first..(first + batch).min(total))
                .map(|n| s.spawn(move || (n, demo::paint(n as f64 / FPS as f64, w, None))))
                .collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).collect()
        });
        for (n, pic) in pics {
            let pic = pic.ok_or_else(|| AppError::Media("the sample could not be drawn".into()))?;
            let srv = gpu.upload(&Bitmap { w, h, px: pic.take() })?;
            out.frame(&gpu, &srv, Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, n as f64 / FPS as f64)?;
        }
    }
    out.finish(Some(demo::LENGTH))?;
    crate::platform::media::remux(&raw, &dir.join(store::SCREEN))?;
    std::fs::remove_file(&raw)?;

    let mut wav = WavWriter::create(&dir.join(store::SYSTEM))?;
    let pcm: Vec<f32> = (0..(demo::LENGTH * RATE as f64) as u32).flat_map(|i| [demo::chime(i as f64 / RATE as f64); 2]).collect();
    wav.write(&pcm)?;
    wav.finish()?;

    let mut log = std::io::BufWriter::new(std::fs::File::create(dir.join(store::EVENTS))?);
    for e in demo::events(demo::LENGTH) {
        serde_json::to_writer(&mut log, &e)?;
        log.write_all(b"\n")?;
    }
    log.flush()?;
    drop(log);

    let log = lib.log(id)?;
    let style = Style {
        background: Background::Gradient { from: "#1f3a33".into(), to: "#b9c7a8".into(), angle: 140.0 },
        ..Style::default()
    };
    let now = store::now();
    let mut p = Project {
        version: PROJECT_VERSION, id: id.to_owned(), name: "Sample: adding a task".into(), created_at: now, updated_at: now, sample: true,
        media: Media {
            width: w, height: h, duration: demo::LENGTH, has_mic: false, has_system: true, webcam: None,
            source_label: "Generated sample".into(), pointer_scale: 32.0 / 720.0, takes: Vec::new(),
        },
        edit: Edit { style, zooms: autozoom::suggest(&log, demo::LENGTH), ..Edit::whole(demo::LENGTH) },
    };
    p.edit.steps = crate::scan::named(&log, &["Add a task", "What needs doing?", "Save", "Write the release notes"]);
    p.edit.sanitize(demo::LENGTH);
    lib.save(&p)?;
    crate::preview::write_thumb(&dir, &p, &log)?;
    Ok(p)
}
