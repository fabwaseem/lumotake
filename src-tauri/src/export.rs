// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Writes the finished video with the same renderer the preview uses.
use crate::core::align::RATE;
use crate::core::events::Log;
use crate::core::faststart;
use crate::core::gifenc::{CLEAR, Histogram, delay_cs, diff};
use crate::core::model::Project;
use crate::core::scene::Rect;
use crate::error::{AppError, Result};
use crate::platform::media::{VideoConfig, VideoWriter, bitrate};
use crate::preview::{Renderer, mixer};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Mp4,
    Gif,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub format: Format,
    /// Pixels on the short side.
    pub short: u32,
    pub fps: u32,
    /// 0.5 small, 1 balanced, 2 best.
    pub quality: f64,
    pub hardware: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub fps: f64,
    pub left: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: PathBuf,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
    pub encoder: String,
}

pub struct Job<'a> {
    pub dir: &'a Path,
    pub project: &'a Project,
    pub log: &'a Log,
    pub spec: &'a Spec,
    pub to: &'a Path,
    pub cancel: &'a AtomicBool,
}

/// Check a destination that came from the interface.
pub fn check(to: &Path, f: Format) -> Result<()> {
    let ext = to.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let want = if f == Format::Mp4 { "mp4" } else { "gif" };
    if ext != want {
        return Err(AppError::invalid(format!("The file name must end in .{want}.")));
    }
    if !to.is_absolute() || !to.parent().is_some_and(Path::is_dir) {
        return Err(AppError::invalid("That folder does not exist. Choose another place to save."));
    }
    Ok(())
}

pub fn run(j: &Job<'_>, tell: &mut dyn FnMut(Progress)) -> Result<Report> {
    check(j.to, j.spec.format)?;
    let begun = Instant::now();
    // Work in a hidden neighbour so a cancelled export never replaces a good file.
    let name = j.to.file_name().and_then(|n| n.to_str()).unwrap_or("video");
    let tmp = j.to.with_file_name(format!(".lumotake-{}-{name}", std::process::id()));
    let r = match j.spec.format {
        Format::Mp4 => mp4(j, &tmp, tell, begun),
        Format::Gif => gif(j, &tmp, tell, begun),
    };
    let done = r.and_then(|(width, height, encoder)| {
        fs::rename(&tmp, j.to)?;
        Ok(Report {
            path: j.to.to_owned(), bytes: fs::metadata(j.to)?.len(), width, height, seconds: begun.elapsed().as_secs_f64(), encoder,
        })
    });
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

struct Pace {
    total: u64,
    begun: Instant,
    said: Instant,
}

impl Pace {
    fn step(&mut self, j: &Job<'_>, n: u64, tell: &mut dyn FnMut(Progress)) -> Result<()> {
        if j.cancel.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled);
        }
        if n == self.total || self.said.elapsed().as_millis() >= 100 {
            self.said = Instant::now();
            let fps = n as f64 / self.begun.elapsed().as_secs_f64().max(1e-3);
            tell(Progress { done: n, total: self.total, fps, left: (self.total - n) as f64 / fps.max(0.1) });
        }
        Ok(())
    }
}

fn frames(r: &Renderer, fps: u32) -> Result<u64> {
    let n = (r.stage.tl.duration() * fps as f64).round() as u64;
    if n == 0 {
        return Err(AppError::invalid("The timeline is empty. Undo a delete, then export again."));
    }
    Ok(n)
}

fn mp4(j: &Job<'_>, tmp: &Path, tell: &mut dyn FnMut(Progress), begun: Instant) -> Result<(u32, u32, String)> {
    let mut r = Renderer::open(j.dir, j.project, j.log)?;
    let fps = j.spec.fps.clamp(10, 60);
    let (w, h) = r.stage.size(j.spec.short.clamp(240, 2160));
    let total = frames(&r, fps)?;
    let mut sound = mixer(j.dir, j.project);
    let cfg = VideoConfig {
        w, h, fps, bitrate: bitrate(w, h, fps, j.spec.quality.clamp(0.25, 3.0)), fragmented: false, audio: !sound.is_silent(), hardware: j.spec.hardware,
    };
    let mut out = VideoWriter::create(&r.gpu, tmp, cfg)?;
    let mut pace = Pace { total, begun, said: begun };
    let end = total as f64 / fps as f64;
    let sound_end = (end * RATE as f64).round() as u64;
    let mut heard = 0u64;
    let mut buf = vec![0f32; RATE as usize / 2];
    let whole = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    for n in 0..total {
        let t = n as f64 / fps as f64;
        while !sound.is_silent() && heard < sound_end && heard as f64 <= t * RATE as f64 {
            let k = ((sound_end - heard) as usize).min(buf.len() / 2);
            sound.render(heard, &mut buf[..k * 2]);
            out.audio(&buf[..k * 2], heard)?;
            heard += k as u64;
        }
        let pic = r.draw(t, w, h, false)?.srv.clone();
        out.frame(&r.gpu, &pic, whole, t)?;
        pace.step(j, n + 1, tell)?;
    }
    let encoder = out.encoder.clone();
    out.finish(Some(end))?;
    let front = tmp.with_extension("front.mp4");
    match faststart::index_first(tmp, &front) {
        Ok(true) => fs::rename(&front, tmp)?,
        // The video is complete either way; only web playback starts later.
        r => {
            let _ = fs::remove_file(&front);
            if let Err(e) = r {
                tracing::warn!("index stays at the end: {e}");
            }
        }
    }
    Ok((w, h, encoder))
}

fn gif(j: &Job<'_>, tmp: &Path, tell: &mut dyn FnMut(Progress), begun: Instant) -> Result<(u32, u32, String)> {
    let mut r = Renderer::open(j.dir, j.project, j.log)?;
    // Pictures that move under the dither would flicker, and blur wastes colours.
    r.stage.style.motion_blur = false;
    let fps = j.spec.fps.clamp(5, 50);
    let (w, h) = r.stage.size(j.spec.short.clamp(120, 1080));
    let total = frames(&r, fps)?;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut hist = Histogram::default();
    let samples = total.min(32);
    for i in 0..samples {
        r.pixels((i as f64 + 0.5) / samples as f64 * r.stage.tl.duration(), w, h, &mut px)?;
        hist.add(&px);
        if j.cancel.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled);
        }
    }
    let pal = hist.palette();
    let bad = |e: gif::EncodingError| AppError::Media(format!("GIF: {e}"));
    let file = BufWriter::new(fs::File::create(tmp)?);
    let mut enc = gif::Encoder::new(file, w as u16, h as u16, &pal.bytes()).map_err(bad)?;
    enc.set_repeat(gif::Repeat::Infinite).map_err(bad)?;
    let mut pace = Pace { total, begun, said: begun };
    let mut prev: Option<Vec<u8>> = None;
    let mut held: Option<gif::Frame<'static>> = None;
    for n in 0..total {
        r.pixels(n as f64 / fps as f64, w, h, &mut px)?;
        let next = pal.map(&px, w as usize);
        let delay = delay_cs(n, fps as f64);
        match diff(prev.as_deref(), &next, w as usize) {
            Some(p) => {
                if let Some(f) = held.take() {
                    enc.write_frame(&f).map_err(bad)?;
                }
                held = Some(gif::Frame {
                    delay, left: p.x as u16, top: p.y as u16, width: p.w as u16, height: p.h as u16, buffer: p.px.into(),
                    transparent: Some(CLEAR), dispose: gif::DisposalMethod::Keep, ..gif::Frame::default()
                });
            }
            // Nothing moved, so the last picture simply stays longer.
            None => {
                if let Some(f) = &mut held {
                    f.delay = f.delay.saturating_add(delay);
                }
            }
        }
        prev = Some(next);
        pace.step(j, n + 1, tell)?;
    }
    if let Some(f) = held {
        enc.write_frame(&f).map_err(bad)?;
    }
    Ok((w, h, "GIF".into()))
}
