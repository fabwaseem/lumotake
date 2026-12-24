// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Camera capture through Media Foundation.
use super::gpu::Gpu;
use super::input::SharedClock;
use super::media::{VideoConfig, VideoWriter, bitrate, init, memory_sample, string};
use super::qpc;
use super::traits::{CamFrame, CameraInput};
use crate::core::model::WebcamMedia;
use crate::error::{AppError, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Camera {
    pub id: String,
    pub name: String,
}

fn cam(e: windows::core::Error) -> AppError {
    AppError::Camera(e.message().trim_end_matches('.').to_owned())
}

fn devices() -> Result<Vec<(Camera, IMFActivate)>> {
    init()?;
    let mut out = Vec::new();
    // SAFETY: Windows allocates the array of activation objects; each is taken once, then the array is freed.
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let Some(a) = a else { return Ok(out) };
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0);
        MFEnumDeviceSources(&a, &mut list, &mut n).map_err(cam)?;
        if list.is_null() {
            return Ok(out);
        }
        for i in 0..n as usize {
            if let Some(d) = std::ptr::read(list.add(i)) {
                let id = string(&d, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK);
                let name = string(&d, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
                if let (Some(id), Some(name)) = (id, name) {
                    out.push((Camera { id, name }, d));
                }
            }
        }
        CoTaskMemFree(Some(list.cast()));
    }
    Ok(out)
}

pub fn cameras() -> Result<Vec<Camera>> {
    Ok(devices()?.into_iter().map(|d| d.0).collect())
}

pub struct MfCamera(pub Option<String>);

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

impl CameraInput for MfCamera {
    fn run(self: Box<Self>, push: &mut dyn FnMut(CamFrame<'_>), stop: &AtomicBool) -> Result<()> {
        let mut list = devices()?;
        let i = self.0.as_ref().map_or(Some(0), |id| list.iter().position(|d| d.0.id == *id));
        let act = i.filter(|&i| i < list.len()).map(|i| list.swap_remove(i).1);
        let act = act.ok_or_else(|| AppError::Camera("no camera was found".into()))?;
        // SAFETY: COM calls on live objects. Buffers are unlocked before the next read.
        unsafe {
            let src: IMFMediaSource = act.ActivateObject().map_err(cam)?;
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            if let Some(a) = &a {
                a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            }
            let r = MFCreateSourceReaderFromMediaSource(&src, a.as_ref()).map_err(cam)?;
            // Prefer the format closest to 720p at 30 pictures a second or more.
            let mut best: Option<(f64, IMFMediaType)> = None;
            let mut k = 0;
            while let Ok(t) = r.GetNativeMediaType(VIDEO, k) {
                k += 1;
                let (Ok(s), Ok(f)) = (t.GetUINT64(&MF_MT_FRAME_SIZE), t.GetUINT64(&MF_MT_FRAME_RATE)) else { continue };
                let fps = (f >> 32) as f64 / (f as u32).max(1) as f64;
                let h = (s & 0xffff_ffff) as f64;
                let cost = (h - 720.0).abs() + (29.0 - fps).max(0.0) * 60.0;
                if best.as_ref().is_none_or(|b| cost < b.0) {
                    best = Some((cost, t));
                }
            }
            let (_, native) = best.ok_or_else(|| AppError::Camera("it offers no usable format".into()))?;
            r.SetCurrentMediaType(VIDEO, None, &native).map_err(cam)?;
            let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as u32, size as u32);
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            r.SetCurrentMediaType(VIDEO, None, &t).map_err(cam)?;
            while !stop.load(Ordering::Relaxed) {
                let (mut flags, mut s) = (0u32, None);
                r.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut s)).map_err(cam)?;
                if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                    return Err(AppError::Camera("it was disconnected".into()));
                }
                let Some(s) = s else { continue };
                let at = s.GetUINT64(&MFSampleExtension_DeviceTimestamp).map_or_else(|_| qpc(), |v| v as i64);
                let b = s.ConvertToContiguousBuffer()?;
                let (mut p, mut len) = (std::ptr::null_mut(), 0);
                b.Lock(&mut p, None, Some(&mut len))?;
                let need = (w * h * 3 / 2) as usize;
                if len as usize >= need {
                    push(CamFrame { at, w, h, nv12: std::slice::from_raw_parts(p, need) });
                }
                b.Unlock()?;
            }
            let _ = src.Shutdown();
        }
        Ok(())
    }
}

/// Small RGBA picture for the on-screen camera preview.
#[derive(Clone, Default)]
pub struct Thumb {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

pub struct CamTrack {
    stop: Arc<AtomicBool>,
    fault: Arc<Mutex<Option<String>>>,
    thumb: Arc<Mutex<Thumb>>,
    thread: Option<JoinHandle<Option<(VideoWriter, WebcamMedia)>>>,
}

impl CamTrack {
    /// Without a file the camera only feeds the preview.
    pub fn start(input: Box<dyn CameraInput>, file: Option<PathBuf>, clock: SharedClock) -> Result<CamTrack> {
        let stop = Arc::new(AtomicBool::new(false));
        let fault = Arc::new(Mutex::new(None));
        let thumb = Arc::new(Mutex::new(Thumb::default()));
        let (s, f, th) = (stop.clone(), fault.clone(), thumb.clone());
        let thread = std::thread::Builder::new().name("camera".into()).spawn(move || {
            let mut out: Option<(VideoWriter, WebcamMedia)> = None;
            let mut last: Option<f64> = None;
            let mut push = |c: CamFrame<'_>| {
                *th.lock() = shrink(&c);
                let (Some(file), Some(t)) = (&file, clock.lock().as_ref().and_then(|k| k.at(c.at))) else { return };
                let mut save = || -> Result<()> {
                    if out.is_none() {
                        let gpu = Gpu::new()?;
                        let cfg = VideoConfig {
                            w: c.w, h: c.h, fps: 30, bitrate: bitrate(c.w, c.h, 30, 1.2), fragmented: true, audio: false, hardware: true,
                        };
                        out = Some((VideoWriter::create(&gpu, file, cfg)?, WebcamMedia { width: c.w, height: c.h }));
                    }
                    if let Some((w, _)) = &mut out {
                        let t = last.map_or(0.0, |l| t.max(l + 0.001));
                        w.sample(memory_sample(c.nv12)?, t)?;
                        last = Some(t);
                    }
                    Ok(())
                };
                if let Err(e) = save() {
                    f.lock().get_or_insert(e.to_string());
                }
            };
            if let Err(e) = input.run(&mut push, &s) {
                f.lock().get_or_insert(e.to_string());
            }
            out
        })?;
        Ok(CamTrack { stop, fault, thumb, thread: Some(thread) })
    }

    pub fn thumb(&self) -> Thumb {
        self.thumb.lock().clone()
    }

    pub fn fault(&self) -> Option<String> {
        self.fault.lock().clone()
    }

    pub fn finish(mut self, duration: f64) -> Result<Option<WebcamMedia>> {
        self.stop.store(true, Ordering::Relaxed);
        let Some(Ok(Some((w, m)))) = self.thread.take().map(JoinHandle::join) else { return Ok(None) };
        w.finish(Some(duration))?;
        Ok(Some(m))
    }
}

impl Drop for CamTrack {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn shrink(c: &CamFrame<'_>) -> Thumb {
    let step = (c.h as usize / 180).max(1);
    let (w, h) = (c.w as usize / step, c.h as usize / step);
    let mut rgba = Vec::with_capacity(w * h * 4);
    let (stride, chroma) = (c.w as usize, c.w as usize * c.h as usize);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x * step, y * step);
            let l = (c.nv12[sy * stride + sx] as f32 - 16.0) * 1.164;
            let k = chroma + (sy / 2) * stride + (sx & !1);
            let (u, v) = (c.nv12[k] as f32 - 128.0, c.nv12[k + 1] as f32 - 128.0);
            for s in [l + 1.793 * v, l - 0.213 * u - 0.533 * v, l + 2.112 * u, 255.0] {
                rgba.push(s.clamp(0.0, 255.0) as u8);
            }
        }
    }
    Thumb { w: w as u32, h: h as u32, rgba }
}
