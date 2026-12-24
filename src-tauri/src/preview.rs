// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Draws finished frames for the editor, thumbnails and the timeline filmstrip.
use crate::core::events::Log;
use crate::core::mix::Mixer;
use crate::core::model::{Edit, Project};
use crate::core::scene::{Rect, Stage};
use crate::core::takes::{Part, locate, parts, window};
use crate::core::align::RATE;
use crate::core::model::Media;
use crate::core::wav::{Joined, Pcm, WavReader};
use crate::error::Result;
use crate::platform::gpu::{Canvas, Compositor, Gpu, Nv12};
use crate::platform::media::VideoReader;
use crate::platform::sources::jpeg;
use crate::store;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The files behind a recording, shown as one.
struct Reel {
    parts: Vec<Part>,
    /// By folder. A take without a camera has no entry in the camera's reel.
    files: HashMap<String, VideoReader>,
    media: Media,
    /// The camera belongs to the voice, not to the picture of the screen.
    camera: bool,
}

impl Reel {
    fn open(gpu: &Gpu, dir: &Path, m: &Media, name: &str) -> Result<Reel> {
        let camera = name == store::WEBCAM;
        let parts = parts(m);
        let mut files = HashMap::new();
        for p in &parts {
            let from = if camera { p.take.heard().0 } else { &p.take.dir };
            if !files.contains_key(from) {
                let file = dir.join(from).join(name);
                if file.is_file() {
                    files.insert(from.to_owned(), VideoReader::open(gpu, &file)?);
                }
            }
        }
        Ok(Reel { parts, files, media: m.clone(), camera })
    }

    /// The picture at `t` and the window onto it.
    fn show(&mut self, gpu: &Gpu, t: f64, rough: bool) -> Result<Option<(&Nv12, Rect)>> {
        let Some((i, at)) = locate(&self.parts, t) else { return Ok(None) };
        let (start, take) = (self.parts[i].start, &self.parts[i].take);
        let (from, at) = if self.camera { take.heard() } else { (take.dir.as_str(), at) };
        let at = if self.camera { at + (t - start).clamp(0.0, take.len) } else { at };
        let Some(f) = self.files.get_mut(from) else { return Ok(None) };
        if rough {
            f.show_near(gpu, at)?;
        } else {
            f.show(gpu, at)?;
        }
        Ok(Some((&f.pic, window(&self.media, take))))
    }
}

/// A project opened for drawing. Export makes its own so both can run at once.
pub struct Renderer {
    pub gpu: Gpu,
    pub stage: Stage,
    comp: Compositor,
    screen: Reel,
    webcam: Option<Reel>,
    canvas: Option<Canvas>,
    /// Key frames are close enough, as for the timeline's thumbnails.
    rough: bool,
}

impl Renderer {
    pub fn open(dir: &Path, p: &Project, log: &Log) -> Result<Renderer> {
        let gpu = Gpu::new()?;
        let screen = Reel::open(&gpu, dir, &p.media, store::SCREEN)?;
        let webcam = p.media.webcam.and_then(|_| Reel::open(&gpu, dir, &p.media, store::WEBCAM).ok());
        Ok(Renderer { stage: Stage::new(&p.media, &p.edit, log), comp: Compositor::new(dir.to_owned()), screen, webcam, canvas: None, rough: false, gpu })
    }

    /// Draw the frame at output time `t` and return the canvas holding it.
    pub fn draw(&mut self, t: f64, w: u32, h: u32, readable: bool) -> Result<&Canvas> {
        let f = self.stage.frame(t, w, h);
        let pic = self.screen.show(&self.gpu, f.src, self.rough)?;
        let cam = match &mut self.webcam {
            Some(c) if f.webcam.is_some() => c.show(&self.gpu, f.src, false)?.map(|c| c.0),
            _ => None,
        };
        let win = pic.map_or(Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, |p| p.1);
        let c = match self.canvas.take() {
            Some(c) if c.w == w && c.h == h => c,
            _ => Canvas::new(&self.gpu, w, h, readable)?,
        };
        self.comp.draw(&self.gpu, &f, &self.stage.style, pic.map(|p| p.0), win, cam, &c)?;
        Ok(self.canvas.insert(c))
    }

    pub fn pixels(&mut self, t: f64, w: u32, h: u32, out: &mut [u8]) -> Result<()> {
        self.draw(t, w, h, true)?;
        match &self.canvas {
            Some(c) => c.read(&self.gpu, out),
            None => Ok(()),
        }
    }
}

/// One sound track of the whole recording.
pub fn sound(dir: &Path, m: &Media, name: &str) -> Joined {
    let f = |t: f64| (t * RATE as f64).round() as i64;
    let parts = parts(m)
        .into_iter()
        .map(|p| {
            let (a, b) = (f(p.start), f(p.end()));
            let (from, at) = p.take.heard();
            (a, f(at), b - a, WavReader::open(&dir.join(from).join(name)).ok())
        })
        .collect();
    Joined { parts }
}

pub fn mixer(dir: &Path, p: &Project) -> Mixer {
    let open = |on: bool, name: &str| on.then(|| Box::new(sound(dir, &p.media, name)) as Box<dyn Pcm>);
    Mixer::new(
        crate::core::timeline::Timeline::new(&p.edit.clips), &p.edit.audio,
        open(p.media.has_mic, store::MIC), open(p.media.has_system, store::SYSTEM),
    )
}

/// What the timeline needs from the real renderer to draw an edit.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Derived {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub lenses: Vec<Lens>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lens {
    pub id: String,
    pub start: f64,
    pub end: f64,
    /// Zoom level at even steps from start to end, straight from the camera.
    pub scale: Vec<f32>,
}

pub fn derive(s: &Stage, e: &Edit) -> Derived {
    const N: usize = 48;
    let (width, height) = s.size(1080);
    let lenses = e
        .zooms
        .iter()
        .map(|z| {
            let (a, b) = (s.tl.out_at(z.start), s.tl.out_at(z.end));
            let scale = (0..=N).map(|i| s.lens(a + (b - a) * i as f64 / N as f64) as f32).collect();
            Lens { id: z.id.clone(), start: a, end: b, scale }
        })
        .collect();
    Derived { duration: s.tl.duration(), width, height, lenses }
}

pub fn write_thumb(dir: &Path, p: &Project, log: &Log) -> Result<()> {
    let mut r = Renderer::open(dir, p, log)?;
    let (w, h) = r.stage.size(270);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let t = r.stage.tl.duration() * 0.35;
    r.pixels(t, w, h, &mut px)?;
    let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    std::fs::write(dir.join(store::THUMB), jpeg(&rgb, w, h, 86)?)?;
    Ok(())
}

/// `count` plain pictures from the recording, side by side as RGBA.
pub fn filmstrip(dir: &Path, p: &Project, count: u32, h: u32) -> Result<(u32, u32, Vec<u8>)> {
    let mut r = Renderer::open(dir, &crate::scan::plain(p), &Log::default())?;
    r.rough = true;
    let w = ((h as f64 * p.media.width as f64 / p.media.height.max(1) as f64 / 2.0).round() as u32 * 2).clamp(2, 1024);
    let mut one = vec![0u8; (w * h * 4) as usize];
    let mut out = vec![0u8; (w * h * 4 * count) as usize];
    let row = (w * 4) as usize;
    for i in 0..count {
        r.pixels(p.media.duration * (i as f64 + 0.5) / count as f64, w, h, &mut one)?;
        for y in 0..h as usize {
            let at = y * row * count as usize + i as usize * row;
            out[at..at + row].copy_from_slice(&one[y * row..(y + 1) * row]);
        }
    }
    Ok((w * count, h, out))
}

pub struct Open {
    pub dir: PathBuf,
    pub project: Project,
    pub log: Log,
    pub renderer: Renderer,
    /// Newest preview request drawn so far.
    pub seq: u64,
}
