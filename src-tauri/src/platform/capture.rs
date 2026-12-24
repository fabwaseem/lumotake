// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Records a display, a window or part of a display, without the pointer in the picture.
use super::gpu::Gpu;
use super::input::SharedClock;
use super::media::{VideoConfig, VideoWriter, bitrate};
use super::qpc;
use crate::core::scene::contain;
use crate::error::{AppError, Result};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::*;
use windows_capture::window::Window;

/// Redraw a still screen this often so the file never has a long hole.
const HEARTBEAT: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// Handle and an optional pixel crop.
    Monitor(isize, Option<(u32, u32, u32, u32)>),
    Window(isize),
}

struct Still {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    w: u32,
    h: u32,
}

pub struct Sink {
    gpu: Gpu,
    writer: Option<VideoWriter>,
    clock: SharedClock,
    crop: Option<(u32, u32, u32, u32)>,
    still: Option<Still>,
    out: (u32, u32),
    fps: u32,
    last: Option<f64>,
    pub frames: u64,
    pub fault: Option<String>,
}

// SAFETY: the sink is only touched through its mutex.
unsafe impl Send for Sink {}

impl Sink {
    /// Keep a copy of the newest picture, cropped to the region.
    fn keep(&mut self, tex: &ID3D11Texture2D, w: u32, h: u32) -> Result<()> {
        let (x, y, cw, ch) = self.crop.unwrap_or((0, 0, w, h));
        let (cw, ch) = (cw.min(w.saturating_sub(x)), ch.min(h.saturating_sub(y)));
        if cw == 0 || ch == 0 {
            return Ok(());
        }
        if self.still.as_ref().is_none_or(|s| s.w != cw || s.h != ch) {
            let tex = self.gpu.texture(cw, ch, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE)?;
            self.still = Some(Still { srv: self.gpu.srv(&tex)?, tex, w: cw, h: ch });
        }
        if let Some(s) = &self.still {
            let b = D3D11_BOX { left: x, top: y, front: 0, right: x + cw, bottom: y + ch, back: 1 };
            // SAFETY: both textures live on this device and the box is inside the source.
            unsafe { self.gpu.ctx.CopySubresourceRegion(&s.tex, 0, 0, 0, 0, tex, 0, Some(&b)) };
        }
        Ok(())
    }

    fn write(&mut self, t: f64) -> Result<()> {
        let (Some(s), Some(w)) = (&self.still, &mut self.writer) else { return Ok(()) };
        let t = self.last.map_or(0.0, |l| t.max(l + 0.0005));
        let src = contain(s.w as f64, s.h as f64, self.out.0 as f64, self.out.1 as f64);
        w.frame(&self.gpu, &s.srv, src, t)?;
        self.last = Some(t);
        self.frames += 1;
        Ok(())
    }

    fn note(&mut self, r: Result<()>) {
        if let Err(e) = r {
            tracing::error!("screen recording: {e}");
            self.fault.get_or_insert(e.to_string());
        }
    }
}

struct Flags {
    path: PathBuf,
    clock: SharedClock,
    crop: Option<(u32, u32, u32, u32)>,
    size: (u32, u32),
    fps: u32,
}

struct Handler {
    sink: Arc<Mutex<Sink>>,
    closed: Arc<AtomicBool>,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = String;

    fn new(c: Context<Flags>) -> std::result::Result<Self, String> {
        let make = || -> Result<Sink> {
            let f = c.flags;
            let gpu = Gpu::wrap(c.device, c.device_context)?;
            let k = (4096.0 / f.size.0.max(f.size.1) as f64).min(1.0);
            let even = |v: u32| ((v as f64 * k / 2.0).floor() as u32 * 2).max(64);
            let out = (even(f.size.0), even(f.size.1));
            let cfg = VideoConfig {
                w: out.0, h: out.1, fps: f.fps, bitrate: bitrate(out.0, out.1, f.fps, 1.6),
                fragmented: true, audio: false, hardware: true,
            };
            let writer = VideoWriter::create(&gpu, &f.path, cfg)?;
            tracing::info!("recording {}x{} with {}", out.0, out.1, writer.encoder);
            Ok(Sink {
                gpu, writer: Some(writer), clock: f.clock, crop: f.crop, still: None, out, fps: f.fps, last: None, frames: 0, fault: None,
            })
        };
        Ok(Handler { sink: Arc::new(Mutex::new(make().map_err(|e| e.to_string())?)), closed: Arc::default() })
    }

    fn on_frame_arrived(&mut self, frame: &mut Frame, _: InternalCaptureControl) -> std::result::Result<(), String> {
        let at = frame.timestamp().map(|t| t.Duration).unwrap_or_else(|_| qpc());
        let mut s = self.sink.lock();
        let r = s.keep(frame.as_raw_texture(), frame.width(), frame.height());
        s.note(r);
        let t = s.clock.lock().as_ref().and_then(|c| c.at(at));
        if let Some(t) = t {
            // Screens can refresh faster than the chosen rate. Allow some jitter.
            let gap = 0.8 / s.fps as f64;
            if s.last.is_none_or(|l| t - l >= gap) {
                let r = s.write(t);
                s.note(r);
            }
        }
        Ok(())
    }

    fn on_closed(&mut self) -> std::result::Result<(), String> {
        self.closed.store(true, Ordering::Relaxed);
        Ok(())
    }
}

pub struct ScreenCapture {
    control: Option<CaptureControl<Handler, String>>,
    sink: Arc<Mutex<Sink>>,
    closed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    beat: Option<std::thread::JoinHandle<()>>,
    pub size: (u32, u32),
}

impl ScreenCapture {
    /// Opens the capture. Pictures are written once the clock starts.
    pub fn start(target: Target, size: (u32, u32), path: &Path, fps: u32, clock: SharedClock) -> Result<ScreenCapture> {
        let crop = if let Target::Monitor(_, c) = target { c } else { None };
        let flags = Flags { path: path.to_owned(), clock: clock.clone(), crop, size, fps };
        // Older Windows 10 builds cannot hide the yellow border.
        let border = if windows_capture::graphics_capture_api::GraphicsCaptureApi::is_border_settings_supported().unwrap_or(false) {
            DrawBorderSettings::WithoutBorder
        } else {
            DrawBorderSettings::Default
        };
        macro_rules! go {
            ($item:expr) => {
                Handler::start_free_threaded(Settings::new(
                    $item, CursorCaptureSettings::WithoutCursor, border, SecondaryWindowSettings::Default,
                    MinimumUpdateIntervalSettings::Default, DirtyRegionSettings::Default, ColorFormat::Bgra8, flags,
                ))
            };
        }
        let control = match target {
            Target::Monitor(h, _) => go!(Monitor::from_raw_hmonitor(h as *mut _)),
            Target::Window(h) => {
                // SAFETY: only asks whether the handle is still alive.
                if !unsafe { IsWindow(Some(HWND(h as *mut _))) }.as_bool() {
                    return Err(AppError::Capture("that window was closed".into()));
                }
                go!(Window::from_raw_hwnd(h as *mut _))
            }
        }
        .map_err(|e| AppError::Capture(e.to_string()))?;
        let (sink, closed) = {
            let h = control.callback();
            let h = h.lock();
            (h.sink.clone(), h.closed.clone())
        };
        let mut cap = ScreenCapture { control: Some(control), sink, closed, stop: Arc::default(), beat: None, size: (0, 0) };
        cap.size = cap.sink.lock().out;

        // Windows sends one picture straight away. None means a minimised or protected window.
        let begun = Instant::now();
        while cap.sink.lock().still.is_none() {
            if begun.elapsed() > Duration::from_secs(3) {
                return Err(AppError::Capture("Windows sent no picture. If the window is minimised, restore it".into()));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let (sink, stop) = (cap.sink.clone(), cap.stop.clone());
        cap.beat = Some(std::thread::Builder::new().name("heartbeat".into()).spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
                let now = clock.lock().as_ref().and_then(|c| c.at(qpc()));
                let Some(t) = now else { continue };
                let mut s = sink.lock();
                if s.last.is_none_or(|l| t - l > HEARTBEAT) {
                    let r = s.write(t);
                    s.note(r);
                }
            }
        })?);
        Ok(cap)
    }

    /// The window was closed or the display was unplugged.
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    pub fn fault(&self) -> Option<String> {
        self.sink.lock().fault.clone()
    }

    pub fn frames(&self) -> u64 {
        self.sink.lock().frames
    }

    pub fn encoder(&self) -> String {
        self.sink.lock().writer.as_ref().map(|w| w.encoder.clone()).unwrap_or_default()
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(b) = self.beat.take() {
            let _ = b.join();
        }
        if let Some(c) = self.control.take() && let Err(e) = c.stop() {
            tracing::warn!("capture stopped with: {e}");
        }
    }

    /// Hold the last picture until `duration`, then close the file.
    pub fn finish(mut self, duration: f64) -> Result<()> {
        self.halt();
        let mut s = self.sink.lock();
        let w = s.writer.take().ok_or_else(|| AppError::Media("the video was already closed".into()))?;
        w.finish(Some(duration))
    }
}

impl Drop for ScreenCapture {
    fn drop(&mut self) {
        self.halt();
    }
}

