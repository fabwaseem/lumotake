// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Memory shared with the page, so preview pictures are not copied through the command channel.
use crate::error::{AppError, Result};
use parking_lot::Mutex;
use std::sync::mpsc;
use std::time::Duration;
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, ICoreWebView2_2, ICoreWebView2_17, ICoreWebView2Environment12, ICoreWebView2SharedBuffer,
};
use windows::core::{HSTRING, Interface};

struct Buffer {
    /// Owns the mapping behind `at`.
    raw: ICoreWebView2SharedBuffer,
    at: *mut u8,
    len: usize,
}

// SAFETY: `raw` is only created and closed. `at` is plain mapped memory, and every write goes
// through the mutex in `Shared` or to a slot that one request owns.
unsafe impl Send for Buffer {}

#[derive(Default)]
pub struct Shared(Mutex<Option<Buffer>>);

const MAX: usize = 4096 * 4096 * 4;

impl Shared {
    /// Make a buffer and hand it to the page, which receives it as a `sharedbufferreceived` event.
    pub fn offer(&self, window: &WebviewWindow, len: usize) -> Result<()> {
        if !(1024..=MAX).contains(&len) {
            return Err(AppError::invalid("The preview size is not valid."));
        }
        let (tx, rx) = mpsc::channel();
        window.with_webview(move |w| {
            // SAFETY: COM calls on the thread that owns the web view, with valid out pointers.
            let made = (|| unsafe {
                let core = w.controller().CoreWebView2()?;
                let env: ICoreWebView2Environment12 = core.cast::<ICoreWebView2_2>()?.Environment()?.cast()?;
                let raw = env.CreateSharedBuffer(len as u64)?;
                let mut at = std::ptr::null_mut();
                raw.Buffer(&mut at)?;
                core.cast::<ICoreWebView2_17>()?.PostSharedBufferToScript(&raw, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, &HSTRING::from("{\"use\":\"preview\"}"))?;
                Ok::<_, windows::core::Error>(Buffer { raw, at, len })
            })();
            let _ = tx.send(made);
        })?;
        let b = rx.recv_timeout(Duration::from_secs(5)).map_err(|_| AppError::Gpu("the window did not answer".into()))??;
        // The page keeps its own view of the old memory until it lets go.
        if let Some(old) = self.0.lock().replace(b) {
            // SAFETY: nothing here uses the old mapping any more: writers hold the mutex.
            unsafe {
                let _ = old.raw.Close();
            }
        }
        Ok(())
    }

    /// Let `f` fill `len` bytes at `offset`. False when there is no buffer that large.
    pub fn fill(&self, offset: usize, len: usize, f: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<bool> {
        let b = self.0.lock();
        let Some(b) = b.as_ref().filter(|b| offset.checked_add(len).is_some_and(|end| end <= b.len)) else { return Ok(false) };
        // SAFETY: in bounds by the check above, and the mutex keeps the mapping alive and unshared.
        f(unsafe { std::slice::from_raw_parts_mut(b.at.add(offset), len) })?;
        Ok(true)
    }
}
