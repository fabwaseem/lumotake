// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Generated stand-ins for the screen, microphone, camera and pointer.
//! They follow one shared start time, so any offset between streams is a real error.
use super::input::{EventSink, SharedClock};
use super::qpc;
use super::traits::{AudioInput, CamFrame, CameraInput};
use crate::core::align::RATE;
use crate::core::{demo, events::Event};
use crate::error::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const TITLE: &str = "Lumotake test stage";

/// Beeps for a tenth of a second at the start of every second after `epoch`.
pub struct Beeps {
    pub epoch: i64,
    /// Clock error to imitate, in parts per million.
    pub ppm: f64,
}

impl AudioInput for Beeps {
    fn run(self: Box<Self>, push: &mut dyn FnMut(i64, &[f32]), stop: &AtomicBool) -> Result<()> {
        let start = qpc();
        let mut n = 0u64;
        let rate = RATE as f64 * (1.0 + self.ppm / 1e6);
        let mut buf = [0f32; 960];
        while !stop.load(Ordering::Relaxed) {
            let at = start + (n as f64 / rate * 1e7) as i64;
            let ready = at + 100_000;
            while qpc() < ready {
                std::thread::sleep(Duration::from_millis(1));
            }
            for (i, f) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let t = (at - self.epoch) as f64 / 1e7 + i as f64 / rate;
                let on = t >= 0.0 && t.fract() < 0.1;
                let v = if on { ((t * 1000.0 * std::f64::consts::TAU).sin() * 0.5) as f32 } else { 0.0 };
                *f = [v, v];
            }
            push(at, &buf);
            n += 480;
        }
        Ok(())
    }
}

/// A grey card with a bar that sweeps once a second.
pub struct TestCard {
    pub epoch: i64,
}

impl CameraInput for TestCard {
    fn run(self: Box<Self>, push: &mut dyn FnMut(CamFrame<'_>), stop: &AtomicBool) -> Result<()> {
        let (w, h) = (640usize, 480usize);
        let mut px = vec![128u8; w * h * 3 / 2];
        while !stop.load(Ordering::Relaxed) {
            let at = qpc();
            let t = (at - self.epoch) as f64 / 1e7;
            let bar = (t.rem_euclid(1.0) * w as f64) as usize;
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x as f64 - 320.0, y as f64 - 200.0);
                    let head = dx * dx / 0.8 + dy * dy < 110.0 * 110.0;
                    let body = dx * dx / 2.6 + (y as f64 - 500.0).powi(2) < 170.0 * 170.0;
                    px[y * w + x] = if x.abs_diff(bar) < 5 { 220 } else if head { 176 } else if body { 150 } else { 70 };
                }
            }
            push(CamFrame { at, w: w as u32, h: h as u32, nv12: &px });
            std::thread::sleep(Duration::from_millis(33));
        }
        Ok(())
    }
}

/// Writes the scripted pointer as if a person had moved it.
pub fn act(epoch: i64, clock: SharedClock, mut sink: EventSink, stop: Arc<AtomicBool>) {
    let mut list = demo::events(1800.0).into_iter().peekable();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(4));
        let at = qpc();
        // The script runs with the stage. Only the part inside the recording is written down.
        let now = (at - epoch) as f64 / 1e7;
        let shift = clock.lock().as_ref().and_then(|c| c.at(at)).map(|t| t - now);
        while let Some(mut e) = list.next_if(|e| match e {
            Event::Typing { end, .. } => *end <= now,
            Event::Move { t, .. } | Event::Click { t, .. } | Event::Key { t, .. } => *t <= now,
        }) {
            let Some(by) = shift else { continue };
            match &mut e {
                Event::Typing { t, end, .. } => (*t, *end) = ((*t + by).max(0.0), *end + by),
                Event::Move { t, .. } | Event::Click { t, .. } | Event::Key { t, .. } => *t += by,
            }
            sink.put(&e);
        }
    }
}

/// A real window that plays the sample app. It never takes focus and sits behind everything.
pub struct Stage {
    hwnd: Arc<AtomicIsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: default handling for every message.
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Stage {
    pub fn open(epoch: i64, flash: bool) -> Stage {
        let hwnd = Arc::new(AtomicIsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (h, s) = (hwnd.clone(), stop.clone());
        // SAFETY: the window, its device context and its messages stay on this thread.
        let thread = std::thread::spawn(move || unsafe {
            let inst = GetModuleHandleW(None).map(Into::into).ok();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.unwrap_or_default(), lpszClassName: w!("LumotakeStage"), ..Default::default() };
            RegisterClassW(&class);
            let win = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_APPWINDOW, w!("LumotakeStage"), w!("Lumotake test stage"), WS_POPUP, 60, 60, 1280, 720, None, None, inst, None,
            );
            let Ok(win) = win else { return };
            let _ = SetWindowPos(win, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            h.store(win.0 as isize, Ordering::Release);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: 1280, biHeight: -720, biPlanes: 1, biBitCount: 32, ..Default::default()
                },
                ..Default::default()
            };
            let mut shown = false;
            while !s.load(Ordering::Relaxed) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                let t = (qpc() - epoch) as f64 / 1e7;
                let lit = t >= 0.0 && t.fract() < 0.1;
                if flash {
                    // The marker is drawn alone and at once, because painting the app takes a while.
                    if lit != shown {
                        shown = lit;
                        let dc = GetDC(Some(win));
                        let r = RECT { left: 0, top: 560, right: 120, bottom: 680 };
                        FillRect(dc, &r, HBRUSH(GetStockObject(if lit { WHITE_BRUSH } else { BLACK_BRUSH }).0));
                        let _ = GdiFlush();
                        ReleaseDC(Some(win), dc);
                    }
                    let near = t.rem_euclid(1.0);
                    if near > 0.92 || (0.02..0.12).contains(&near) {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                }
                let on = flash.then_some(lit);
                if let Some(mut pm) = demo::paint(t.max(0.0), 1280, on) {
                    for p in pm.data_mut().as_chunks_mut::<4>().0 {
                        p.swap(0, 2);
                    }
                    let dc = GetDC(Some(win));
                    SetDIBitsToDevice(dc, 0, 0, 1280, 720, 0, 0, 0, 720, pm.data().as_ptr().cast(), &info, DIB_RGB_COLORS);
                    ReleaseDC(Some(win), dc);
                }
                std::thread::sleep(Duration::from_millis(6));
            }
            let _ = DestroyWindow(win);
        });
        Stage { hwnd, stop, thread: Some(thread) }
    }

    pub fn hwnd(&self) -> isize {
        for _ in 0..400 {
            let h = self.hwnd.load(Ordering::Acquire);
            if h != 0 {
                return h;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        0
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
