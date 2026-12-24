// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Keeps the Windows snap layouts flyout on a custom title bar.
//!
//! Windows shows it when the pointer is over something that answers "maximise button". The web
//! page covers the whole window, so a nearly invisible child window sits on the button.
use crate::error::{AppError, Result};
use tauri::{Emitter, WebviewWindow};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const ID: usize = 0x4C75;

struct State {
    window: WebviewWindow,
    over: bool,
}

/// Position in CSS pixels relative to the window.
pub fn place(window: &WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Result<()> {
    if ![x, y, width, height].iter().all(|v| v.is_finite() && (0.0..=20_000.0).contains(v)) {
        return Err(AppError::invalid("The title bar size is not valid."));
    }
    let parent = window.hwnd()?.0 as isize;
    let win = window.clone();
    window.run_on_main_thread(move || {
        let parent = HWND(parent as *mut _);
        // SAFETY: runs on the thread that owns the window. The state box is freed on WM_NCDESTROY.
        unsafe {
            let k = GetDpiForWindow(parent) as f64 / 96.0;
            let r = [x, y, width, height].map(|v| (v * k).round() as i32);
            let old = FindWindowExW(Some(parent), None, w!("STATIC"), w!("lumotake-max")).ok();
            let child = match old {
                Some(c) => c,
                None => {
                    let made = CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_NOACTIVATE, w!("STATIC"), w!("lumotake-max"), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x100),
                        r[0], r[1], r[2], r[3], Some(parent), None, None, None,
                    );
                    let c = match made {
                        Ok(c) => c,
                        Err(e) => {
                            tracing::warn!("no snap layouts on the title bar: {e}");
                            return;
                        }
                    };
                    // Alpha 1 of 255 cannot be seen but still receives the pointer.
                    let _ = SetLayeredWindowAttributes(c, COLORREF(0), 1, LWA_ALPHA);
                    let s = Box::into_raw(Box::new(State { window: win, over: false }));
                    let _ = SetWindowSubclass(c, Some(proc), ID, s as usize);
                    c
                }
            };
            let _ = SetWindowPos(child, Some(HWND_TOP), r[0], r[1], r[2], r[3], SWP_NOACTIVATE);
        }
    })?;
    Ok(())
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let s = data as *mut State;
    // SAFETY: `data` is the box created in `place`, used only on this thread until WM_NCDESTROY.
    unsafe {
        match m {
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE if !(*s).over => {
                (*s).over = true;
                let _ = (*s).window.emit_to((*s).window.label(), "max-hover", true);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                (*s).over = false;
                let _ = (*s).window.emit_to((*s).window.label(), "max-hover", false);
            }
            WM_NCLBUTTONDOWN => return LRESULT(0),
            WM_NCLBUTTONUP => {
                let win = &(*s).window;
                let _ = if win.is_maximized().unwrap_or(false) { win.unmaximize() } else { win.maximize() };
                return LRESULT(0);
            }
            WM_NCDESTROY => drop(Box::from_raw(s)),
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}
