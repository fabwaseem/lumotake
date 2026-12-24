// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Runs one recording: every stream shares one clock and writes files that survive a crash.
use crate::core::clock::RecClock;
use crate::core::model::{Edit, Media, PROJECT_VERSION, Project, Style, WebcamMedia};
use crate::core::wav::{Pcm, WavReader};
use crate::core::{align::RATE, autozoom};
use crate::error::Result;
use crate::platform::audio::{Source, Track, Wasapi};
use crate::platform::capture::ScreenCapture;
use crate::platform::input::{EventSink, SharedClock, watch};
use crate::platform::media::remux;
use crate::platform::sources::{Pick, resolve};
use crate::platform::traits::{AudioInput, CameraInput};
use crate::platform::webcam::{CamTrack, MfCamera, Thumb};
use crate::platform::{qpc, synthetic};
use crate::store::{self, Library, Marker};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SystemSound {
    Off,
    #[default]
    All,
    /// Only the program that owns the recorded window.
    App,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub pick: Pick,
    pub fps: u32,
    pub mic: bool,
    pub mic_id: Option<String>,
    pub system: SystemSound,
    pub camera: bool,
    pub camera_id: Option<String>,
    pub keys: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub active: bool,
    pub paused: bool,
    pub elapsed: f64,
    pub mic: Option<f32>,
    pub system: Option<f32>,
    pub camera: bool,
    pub bytes: u64,
    /// A stream that failed while the rest keeps recording.
    pub fault: Option<String>,
    /// The recorded window or display went away.
    pub closed: bool,
}

pub struct Session {
    pub id: String,
    dir: PathBuf,
    marker: Marker,
    clock: SharedClock,
    screen: ScreenCapture,
    mic: Option<Track>,
    system: Option<Track>,
    camera: Option<CamTrack>,
    input: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

/// Real devices, or generated ones that share a start time for tests.
pub fn mic_input(id: Option<String>, epoch: Option<i64>) -> Box<dyn AudioInput> {
    match epoch {
        Some(epoch) => Box::new(synthetic::Beeps { epoch, ppm: 0.0 }),
        None => Box::new(Wasapi(Source::Mic(id))),
    }
}

pub fn camera_input(id: Option<String>, epoch: Option<i64>) -> Box<dyn CameraInput> {
    match epoch {
        Some(epoch) => Box::new(synthetic::TestCard { epoch }),
        None => Box::new(MfCamera(id)),
    }
}

impl Session {
    /// Open every device. Nothing is recorded until `go`.
    pub fn prepare(lib: &Library, o: &Options, name: String, epoch: Option<i64>) -> Result<Session> {
        let r = resolve(&o.pick)?;
        let fps = if o.fps >= 60 { 60 } else { 30 };
        let id = store::new_id();
        let dir = lib.dir(&id)?;
        fs::create_dir_all(&dir)?;
        let clock: SharedClock = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let raw = |n: &str| dir.join(store::raw(n));
        let build = || -> Result<Session> {
            let screen = ScreenCapture::start(r.target, r.size, &raw(store::SCREEN), fps, clock.clone())?;
            let marker = Marker {
                name, started_at: store::now(), label: r.label.clone(),
                pointer_scale: 32.0 * r.scale / r.size.1.max(1) as f64,
                width: screen.size.0, height: screen.size.1, pid: std::process::id(),
            };
            lib.mark(&id, &marker)?;
            let mic = o.mic.then(|| Track::start(mic_input(o.mic_id.clone(), epoch), Some(dir.join(store::MIC)), clock.clone())).transpose()?;
            let source = match (o.system, r.pid) {
                (SystemSound::Off, _) => None,
                (SystemSound::App, Some(pid)) => Some(Source::Process(pid)),
                _ => Some(Source::System),
            };
            let system = source
                .map(|s| {
                    let input: Box<dyn AudioInput> = match epoch {
                        Some(epoch) => Box::new(synthetic::Beeps { epoch, ppm: 80.0 }),
                        None => Box::new(Wasapi(s)),
                    };
                    Track::start(input, Some(dir.join(store::SYSTEM)), clock.clone())
                })
                .transpose()?;
            let camera =
                o.camera.then(|| CamTrack::start(camera_input(o.camera_id.clone(), epoch), Some(raw(store::WEBCAM)), clock.clone())).transpose()?;
            let sink = EventSink::create(&dir.join(store::EVENTS))?;
            let (c, s, keys, area) = (clock.clone(), stop.clone(), o.keys, r.area);
            let input = std::thread::Builder::new().name("input".into()).spawn(move || {
                match epoch {
                    Some(e) => synthetic::act(e, c, sink, s),
                    None => watch(area, c, sink, keys, s),
                }
            })?;
            Ok(Session { id: id.clone(), dir: dir.clone(), marker, clock: clock.clone(), screen, mic, system, camera, input: Some(input), stop: stop.clone() })
        };
        build().inspect_err(|_| {
            stop.store(true, Ordering::Relaxed);
            let _ = fs::remove_dir_all(&dir);
        })
    }

    pub fn go(&self) {
        *self.clock.lock() = Some(RecClock::new(qpc()));
    }

    pub fn pause(&self, on: bool) {
        if let Some(c) = self.clock.lock().as_mut() {
            if on { c.pause(qpc()) } else { c.resume(qpc()) }
        }
    }

    pub fn status(&self) -> Status {
        let (elapsed, paused, active) =
            self.clock.lock().as_ref().map_or((0.0, false, false), |c| (c.elapsed(qpc()), c.paused(), true));
        let fault = self
            .screen
            .fault()
            .or_else(|| self.mic.as_ref()?.fault())
            .or_else(|| self.system.as_ref()?.fault())
            .or_else(|| self.camera.as_ref()?.fault());
        Status {
            active, paused, elapsed, fault,
            mic: self.mic.as_ref().map(Track::level),
            system: self.system.as_ref().map(Track::level),
            camera: self.camera.is_some(),
            bytes: store::dir_size(&self.dir),
            closed: self.screen.closed(),
        }
    }

    pub fn camera_thumb(&self) -> Option<Thumb> {
        self.camera.as_ref().map(CamTrack::thumb)
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(i) = self.input.take() {
            let _ = i.join();
        }
    }

    pub fn finish(mut self, lib: &Library, style: Style, auto_zoom: bool) -> Result<Project> {
        let end = {
            let mut c = self.clock.lock();
            let now = qpc();
            if let Some(c) = c.as_mut() {
                c.pause(now);
            }
            c.as_ref().map_or(0.0, |c| c.elapsed(now))
        };
        self.halt();
        let Session { id, dir, marker, screen, mic, system, camera, .. } = self;
        screen.finish(end)?;
        for t in [mic, system].into_iter().flatten() {
            if let Err(e) = t.finish(end) {
                tracing::warn!("a sound track was not closed cleanly: {e}");
            }
        }
        if let Some(c) = camera && let Err(e) = c.finish(end) {
            tracing::warn!("the camera track was not closed cleanly: {e}");
        }
        assemble(lib, &id, &dir, &marker, style, auto_zoom)
    }

    pub fn discard(mut self, lib: &Library) -> Result<()> {
        self.halt();
        let id = self.id.clone();
        drop(self);
        lib.discard(&id)
    }
}

/// Build the project from whatever the recording left on disk. Used after a normal stop and
/// after a crash.
pub fn assemble(lib: &Library, id: &str, dir: &Path, m: &Marker, style: Style, auto_zoom: bool) -> Result<Project> {
    let swap = |name: &str| -> Result<Option<f64>> {
        let (raw, fin) = (dir.join(store::raw(name)), dir.join(name));
        if !raw.exists() {
            return Ok(None);
        }
        let tmp = dir.join(format!("tmp-{name}"));
        let d = remux(&raw, &tmp)?;
        fs::rename(&tmp, &fin)?;
        fs::remove_file(&raw)?;
        Ok(Some(d))
    };
    let duration = match swap(store::SCREEN)? {
        Some(d) => d,
        // Finished once already, but the app stopped before the project was written.
        None => crate::platform::media::duration(&dir.join(store::SCREEN))?,
    };
    let sound = |name: &str| WavReader::open(&dir.join(name)).is_ok_and(|w| w.frames() > RATE as u64 / 10);
    let webcam = match swap(store::WEBCAM) {
        Ok(Some(_)) => crate::platform::media::size(&dir.join(store::WEBCAM)).ok().map(|(width, height)| WebcamMedia { width, height }),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!("camera video could not be recovered: {e}");
            None
        }
    };
    let media = Media {
        width: m.width, height: m.height, duration, has_mic: sound(store::MIC), has_system: sound(store::SYSTEM), webcam,
        source_label: m.label.clone(), pointer_scale: m.pointer_scale,
        takes: Vec::new(),
    };
    let mut edit = Edit { style, ..Edit::whole(duration) };
    if auto_zoom {
        edit.zooms = autozoom::suggest(&lib.log(id)?, duration);
    }
    edit.sanitize(duration);
    let p = Project {
        version: PROJECT_VERSION, id: id.to_owned(), name: m.name.clone(), created_at: m.started_at, updated_at: store::now(), sample: false, media, edit,
    };
    lib.save(&p)?;
    if let Err(e) = crate::preview::write_thumb(dir, &p, &lib.log(id)?) {
        tracing::warn!("no thumbnail: {e}");
    }
    lib.unmark(id)?;
    Ok(p)
}

/// Level meter and camera preview for the setup screen. Nothing is written.
#[derive(Default)]
pub struct Monitor {
    pub mic: Mutex<Option<Track>>,
    pub camera: Mutex<Option<CamTrack>>,
}
