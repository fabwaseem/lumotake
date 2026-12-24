// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Watches the pointer, clicks and shortcuts while a recording runs.
//!
//! Uses Raw Input rather than a global hook, so it cannot slow the PC's own input down.
use super::qpc;
use crate::core::clock::RecClock;
use crate::core::events::{Event, Shape};
use crate::core::keys::{KeyFact, KeyFilter};
use crate::core::scene::contain;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Devices::HumanInterfaceDevice::{HID_USAGE_GENERIC_KEYBOARD, HID_USAGE_GENERIC_MOUSE, HID_USAGE_PAGE_GENERIC};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// The captured rectangle in screen pixels. A window is looked up again as it moves.
#[derive(Clone, Copy, Debug)]
pub enum Area {
    Fixed(RECT),
    Window { hwnd: isize, w: u32, h: u32 },
}

impl Area {
    pub fn rect(&self) -> Option<RECT> {
        match *self {
            Area::Fixed(r) => Some(r),
            Area::Window { hwnd, .. } => {
                let mut r = RECT::default();
                // SAFETY: a stale handle makes the call fail, which is handled.
                unsafe {
                    DwmGetWindowAttribute(HWND(hwnd as *mut _), DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32)
                        .ok()?
                };
                (r.right > r.left && r.bottom > r.top).then_some(r)
            }
        }
    }

    fn relative(&self, p: POINT) -> Option<(f64, f64)> {
        let r = self.rect()?;
        let (rw, rh) = ((r.right - r.left) as f64, (r.bottom - r.top) as f64);
        let (x, y) = ((p.x - r.left) as f64 / rw, (p.y - r.top) as f64 / rh);
        // A window resized while recording is letterboxed into its first size.
        let f = match *self {
            Area::Window { w, h, .. } => contain(rw, rh, w as f64, h as f64),
            Area::Fixed(_) => contain(1.0, 1.0, 1.0, 1.0),
        };
        Some(((x - f.x) / f.w, (y - f.y) / f.h))
    }
}

pub type SharedClock = Arc<Mutex<Option<RecClock>>>;

/// Where events go: the log file, flushed often enough that a crash loses under a second.
pub struct EventSink {
    out: std::io::BufWriter<std::fs::File>,
    flushed: std::time::Instant,
}

impl EventSink {
    pub fn create(path: &std::path::Path) -> std::io::Result<Self> {
        Ok(EventSink { out: std::io::BufWriter::new(std::fs::File::create(path)?), flushed: std::time::Instant::now() })
    }

    pub fn put(&mut self, e: &Event) {
        if serde_json::to_writer(&mut self.out, e).is_ok() {
            let _ = self.out.write_all(b"\n");
        }
        if self.flushed.elapsed().as_millis() > 500 {
            let _ = self.out.flush();
            self.flushed = std::time::Instant::now();
        }
    }
}

/// Start, newest key, and where the pointer was.
type Span = (f64, f64, Option<(f64, f64)>);

/// Collapses key presses into "typing from here to there".
#[derive(Default)]
struct Burst {
    open: Option<Span>,
}

impl Burst {
    fn touch(&mut self, t: f64, at: Option<(f64, f64)>) {
        match &mut self.open {
            Some(b) => b.1 = t,
            None => self.open = Some((t, t, at)),
        }
    }

    fn close(&mut self, now: f64, force: bool) -> Option<Event> {
        let (t, end, at) = self.open?;
        if !force && now - end < 1.2 {
            return None;
        }
        self.open = None;
        Some(Event::Typing { t, end, x: at.map(|p| p.0), y: at.map(|p| p.1) })
    }
}

pub fn watch(area: Area, clock: SharedClock, mut sink: EventSink, keys: bool, stop: Arc<AtomicBool>) {
    // SAFETY: all handles are created, used and released on this thread.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        timeBeginPeriod(1);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None);
        if let Ok(hwnd) = hwnd {
            let mut devs = vec![RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC, usUsage: HID_USAGE_GENERIC_MOUSE, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd,
            }];
            if keys {
                devs.push(RAWINPUTDEVICE { usUsage: HID_USAGE_GENERIC_KEYBOARD, ..devs[0] });
            }
            if let Err(e) = RegisterRawInputDevices(&devs, size_of::<RAWINPUTDEVICE>() as u32) {
                tracing::warn!("clicks will not be recorded: {e}");
            }
            run(area, &clock, &mut sink, &stop);
            for d in &mut devs {
                d.dwFlags = RIDEV_REMOVE;
                d.hwndTarget = HWND::default();
            }
            let _ = RegisterRawInputDevices(&devs, size_of::<RAWINPUTDEVICE>() as u32);
            let _ = DestroyWindow(hwnd);
        }
        timeEndPeriod(1);
    }
    let _ = sink.out.flush();
}

unsafe fn run(area: Area, clock: &SharedClock, sink: &mut EventSink, stop: &AtomicBool) {
    let shapes = system_shapes();
    let mut filter = KeyFilter::default();
    let mut burst = Burst::default();
    let mut last: Option<(f64, f64, f64, Shape)> = None;
    let mut last_click: Option<(f64, f64)> = None;
    let time = |q: i64| clock.lock().as_ref().and_then(|c| c.at(q));
    while !stop.load(Ordering::Relaxed) {
        // SAFETY: standard message pump on the thread that owns the window.
        unsafe { MsgWaitForMultipleObjects(None, false, 8, QS_ALLINPUT) };
        let now = qpc();
        let mut msg = MSG::default();
        // SAFETY: as above.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message != WM_INPUT {
                // SAFETY: as above.
                unsafe { DispatchMessageW(&msg) };
                continue;
            }
            let Some(raw) = read_raw(HRAWINPUT(msg.lParam.0 as *mut _)) else { continue };
            let t = time(now);
            match raw {
                Raw::Button { right, down } => {
                    let mut p = POINT::default();
                    // SAFETY: valid out pointer.
                    let at = unsafe { GetCursorPos(&mut p) }.ok().and_then(|_| area.relative(p));
                    if let (Some(t), Some((x, y))) = (t, at) {
                        if down {
                            last_click = Some((x, y));
                        }
                        sink.put(&Event::Click { t, x, y, right, down });
                    }
                }
                Raw::Key { vk, down, extended } => match (filter.key(vk, down, extended), t) {
                    (Some(KeyFact::Shortcut(label)), Some(t)) => sink.put(&Event::Key { t, label, special: false }),
                    (Some(KeyFact::Special(label)), Some(t)) => sink.put(&Event::Key { t, label, special: true }),
                    (Some(KeyFact::Typing), Some(t)) => burst.touch(t, caret(&area).or(last_click)),
                    _ => {}
                },
            }
        }
        let Some(t) = time(now) else { continue };
        if let Some(e) = burst.close(t, false) {
            sink.put(&e);
        }
        let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        // SAFETY: the size field is set as required.
        if unsafe { GetCursorInfo(&mut ci) }.is_err() {
            continue;
        }
        let Some((x, y)) = area.relative(ci.ptScreenPos) else { continue };
        let shape = if ci.flags.0 & CURSOR_SHOWING.0 == 0 {
            Shape::Hidden
        } else {
            shapes.get(&(ci.hCursor.0 as isize)).copied().unwrap_or(Shape::Arrow)
        };
        if last.is_none_or(|l| l.1 != x || l.2 != y || l.3 != shape) {
            sink.put(&Event::Move { t, x, y, s: shape });
            last = Some((t, x, y, shape));
        }
    }
    let now = clock.lock().as_ref().map_or(0.0, |c| c.elapsed(qpc()));
    if let Some(e) = burst.close(now, true) {
        sink.put(&e);
    }
}

fn system_shapes() -> HashMap<isize, Shape> {
    [
        (IDC_ARROW, Shape::Arrow), (IDC_HAND, Shape::Hand), (IDC_IBEAM, Shape::Text), (IDC_CROSS, Shape::Cross),
        (IDC_SIZEWE, Shape::SizeWe), (IDC_SIZENS, Shape::SizeNs), (IDC_SIZENWSE, Shape::SizeNwse),
        (IDC_SIZENESW, Shape::SizeNesw), (IDC_SIZEALL, Shape::Move), (IDC_NO, Shape::No),
    ]
    .into_iter()
    // SAFETY: loads shared system cursors, which are never freed.
    .filter_map(|(id, s)| unsafe { LoadCursorW(None, id) }.ok().map(|h| (h.0 as isize, s)))
    .collect()
}

/// The text caret of the focused program, when it uses a standard Windows caret.
fn caret(area: &Area) -> Option<(f64, f64)> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: the size field is set, and the caret window handle comes from Windows.
    unsafe {
        GetGUIThreadInfo(0, &mut g).ok()?;
        if g.hwndCaret.is_invalid() || g.rcCaret.bottom <= g.rcCaret.top {
            return None;
        }
        let mut p = POINT { x: g.rcCaret.left, y: (g.rcCaret.top + g.rcCaret.bottom) / 2 };
        ClientToScreen(g.hwndCaret, &mut p).as_bool().then_some(())?;
        area.relative(p).filter(|p| (0.0..=1.0).contains(&p.0) && (0.0..=1.0).contains(&p.1))
    }
}

#[derive(Debug, PartialEq)]
enum Raw {
    Button { right: bool, down: bool },
    Key { vk: u16, down: bool, extended: bool },
}

fn read_raw(h: HRAWINPUT) -> Option<Raw> {
    let mut r = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: the buffer is a whole RAWINPUT, enough for mouse and keyboard data.
    let n = unsafe { GetRawInputData(h, RID_INPUT, Some((&raw mut r).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
    (n != u32::MAX && n > 0).then(|| decode(&r)).flatten()
}

fn decode(r: &RAWINPUT) -> Option<Raw> {
    // SAFETY: the header says which union member is valid.
    unsafe {
        match RID_DEVICE_INFO_TYPE(r.header.dwType) {
            RIM_TYPEMOUSE => {
                let b = r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32;
                Some(match b {
                    _ if b & RI_MOUSE_LEFT_BUTTON_DOWN != 0 => Raw::Button { right: false, down: true },
                    _ if b & RI_MOUSE_LEFT_BUTTON_UP != 0 => Raw::Button { right: false, down: false },
                    _ if b & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 => Raw::Button { right: true, down: true },
                    _ if b & RI_MOUSE_RIGHT_BUTTON_UP != 0 => Raw::Button { right: true, down: false },
                    _ => return None,
                })
            }
            RIM_TYPEKEYBOARD => {
                let k = r.data.keyboard;
                Some(Raw::Key { vk: k.VKey, down: k.Flags & RI_KEY_BREAK as u16 == 0, extended: k.Flags & RI_KEY_E0 as u16 != 0 })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_packets_decode() {
        let mut r = RAWINPUT::default();
        r.header.dwType = RIM_TYPEMOUSE.0;
        r.data.mouse.Anonymous.Anonymous.usButtonFlags = RI_MOUSE_LEFT_BUTTON_DOWN as u16;
        assert_eq!(decode(&r), Some(Raw::Button { right: false, down: true }));
        let mut r = RAWINPUT::default();
        r.header.dwType = RIM_TYPEKEYBOARD.0;
        r.data.keyboard.VKey = 0x53;
        r.data.keyboard.Flags = RI_KEY_BREAK as u16;
        assert_eq!(decode(&r), Some(Raw::Key { vk: 0x53, down: false, extended: false }));
    }

    #[test]
    fn typing_is_one_span() {
        let mut b = Burst::default();
        for i in 0..20 {
            b.touch(1.0 + i as f64 * 0.125, Some((0.5, 0.5)));
        }
        assert_eq!(b.close(3.5, false), None);
        assert_eq!(b.close(4.6, false), Some(Event::Typing { t: 1.0, end: 3.375, x: Some(0.5), y: Some(0.5) }));
    }
}
