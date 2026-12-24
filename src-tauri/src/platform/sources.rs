// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Lists what can be recorded and makes the small pictures shown in the picker.
use super::capture::Target;
use super::input::Area;
use super::synthetic;
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub primary: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Win {
    pub id: String,
    pub title: String,
    pub app: String,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Pick {
    Display { id: String },
    Window { id: String },
    /// Physical pixels relative to the display.
    Region { id: String, x: u32, y: u32, width: u32, height: u32 },
}

fn handle(id: &str) -> Result<isize> {
    id.parse().map_err(|_| AppError::invalid("That source is not valid. Pick it again."))
}

extern "system" fn each_monitor(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    // SAFETY: `out` is the vector passed by `displays`, alive for the whole enumeration.
    unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(h) };
    true.into()
}

pub fn displays() -> Vec<Display> {
    let mut list: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only runs during this call.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each_monitor), LPARAM(&raw mut list as isize));
    }
    let mut out: Vec<Display> = Vec::new();
    for h in list {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dx, mut dy) = (96, 96);
        // SAFETY: valid out pointers and a handle from the enumeration.
        unsafe {
            if !GetMonitorInfoW(h, &mut mi).as_bool() {
                continue;
            }
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        }
        let r = mi.rcMonitor;
        out.push(Display {
            id: (h.0 as isize).to_string(), name: String::new(), x: r.left, y: r.top,
            width: (r.right - r.left) as u32, height: (r.bottom - r.top) as u32,
            scale: dx as f64 / 96.0, primary: mi.dwFlags & 1 != 0,
        });
    }
    out.sort_by_key(|d| (!d.primary, d.x));
    for (i, d) in out.iter_mut().enumerate() {
        d.name = format!("Display {}", i + 1);
    }
    out
}

/// `only_test` hides everything except this app and its test stage.
pub fn windows(only_test: bool) -> Vec<Win> {
    let own = std::process::id();
    let list = windows_capture::window::Window::enumerate().unwrap_or_default();
    let mut out = Vec::new();
    for w in list {
        let hwnd = HWND(w.as_raw_hwnd());
        let title = w.title().unwrap_or_default();
        if title.trim().is_empty() {
            continue;
        }
        let mine = w.process_id().is_ok_and(|p| p == own);
        if if only_test { title != synthetic::TITLE } else { mine } {
            continue;
        }
        let mut cloaked = 0u32;
        // SAFETY: queries on a handle that may be stale, which only makes them fail.
        let (min, shell) = unsafe {
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            (IsIconic(hwnd).as_bool(), GetShellWindow() == hwnd)
        };
        let Some(r) = (Area::Window { hwnd: hwnd.0 as isize, w: 1, h: 1 }).rect() else { continue };
        let (width, height) = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        if cloaked != 0 || shell || (!min && (width < 80 || height < 60)) {
            continue;
        }
        let app = w.process_name().unwrap_or_default();
        out.push(Win {
            id: (hwnd.0 as isize).to_string(), title, app: app.trim_end_matches(".exe").to_owned(), width, height, minimized: min,
        });
    }
    out
}

pub struct Resolved {
    pub target: Target,
    pub area: Area,
    pub size: (u32, u32),
    pub scale: f64,
    pub label: String,
    /// The program that owns a picked window.
    pub pid: Option<u32>,
}

pub fn resolve(p: &Pick) -> Result<Resolved> {
    let display = |id: &str| {
        displays().into_iter().find(|d| d.id == id).ok_or_else(|| AppError::Capture("that display is not connected".into()))
    };
    let rect = |x: i32, y: i32, w: u32, h: u32| RECT { left: x, top: y, right: x + w as i32, bottom: y + h as i32 };
    Ok(match p {
        Pick::Display { id } => {
            let d = display(id)?;
            Resolved {
                target: Target::Monitor(handle(id)?, None), area: Area::Fixed(rect(d.x, d.y, d.width, d.height)),
                size: (d.width, d.height), scale: d.scale, label: d.name, pid: None,
            }
        }
        Pick::Region { id, x, y, width, height } => {
            let d = display(id)?;
            let (w, h) = ((*width).min(d.width.saturating_sub(*x)) & !1, (*height).min(d.height.saturating_sub(*y)) & !1);
            if w < 64 || h < 64 {
                return Err(AppError::invalid("That area is too small to record. Draw one at least 64 pixels wide and tall."));
            }
            Resolved {
                target: Target::Monitor(handle(id)?, Some((*x, *y, w, h))),
                area: Area::Fixed(rect(d.x + *x as i32, d.y + *y as i32, w, h)),
                size: (w, h), scale: d.scale, label: format!("{w} x {h} area"), pid: None,
            }
        }
        Pick::Window { id } => {
            let hwnd = handle(id)?;
            // SAFETY: queries on a handle that may be stale.
            let (alive, min, dpi) = unsafe {
                let h = HWND(hwnd as *mut _);
                (IsWindow(Some(h)).as_bool(), IsIconic(h).as_bool(), GetDpiForWindow(h))
            };
            if !alive {
                return Err(AppError::Capture("that window was closed".into()));
            }
            if min {
                return Err(AppError::Capture("that window is minimised. Restore it first".into()));
            }
            let r = (Area::Window { hwnd, w: 1, h: 1 }).rect().ok_or_else(|| AppError::Capture("that window has no size".into()))?;
            let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
            let w = windows_capture::window::Window::from_raw_hwnd(hwnd as *mut _);
            Resolved {
                target: Target::Window(hwnd), area: Area::Window { hwnd, w: size.0, h: size.1 }, size,
                scale: (dpi as f64 / 96.0).max(1.0), label: w.title().unwrap_or_default(), pid: w.process_id().ok(),
            }
        }
    })
}

/// A JPEG of the source, at most 480 pixels wide.
pub fn thumbnail(p: &Pick) -> Result<Vec<u8>> {
    let fail = || AppError::Capture("no picture is available for this source".into());
    let r = resolve(p)?;
    let a = r.area.rect().ok_or_else(fail)?;
    let (w, h) = (a.right - a.left, a.bottom - a.top);
    let k = (480.0 / w as f64).min(1.0);
    let (tw, th) = (((w as f64 * k) as i32).max(1), ((h as f64 * k) as i32).max(1));
    let mut px = vec![0u8; (tw * th * 4) as usize];
    // SAFETY: every device context and bitmap created here is released below, and `px`
    // matches the bitmap description passed to GetDIBits.
    unsafe {
        let screen = GetDC(None);
        let small = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, tw, th);
        let old = SelectObject(small, bmp.into());
        SetStretchBltMode(small, HALFTONE);
        if let Target::Window(hwnd) = r.target {
            let full = CreateCompatibleDC(Some(screen));
            let fb = CreateCompatibleBitmap(screen, w, h);
            let fo = SelectObject(full, fb.into());
            // Flag 2 includes content drawn by the graphics card.
            let _ = PrintWindow(HWND(hwnd as *mut _), full, PRINT_WINDOW_FLAGS(2));
            let _ = StretchBlt(small, 0, 0, tw, th, Some(full), 0, 0, w, h, SRCCOPY);
            SelectObject(full, fo);
            let _ = DeleteObject(fb.into());
            let _ = DeleteDC(full);
        } else {
            let _ = StretchBlt(small, 0, 0, tw, th, Some(screen), a.left, a.top, w, h, SRCCOPY);
        }
        SelectObject(small, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: tw, biHeight: -th, biPlanes: 1, biBitCount: 32, ..Default::default()
            },
            ..Default::default()
        };
        GetDIBits(small, bmp, 0, th as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(small);
        ReleaseDC(None, screen);
    }
    let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    jpeg(&rgb, tw as u32, th as u32, 82)
}

pub fn jpeg(rgb: &[u8], w: u32, h: u32, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode(rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| AppError::invalid(format!("The picture could not be saved: {e}.")))?;
    Ok(out)
}
