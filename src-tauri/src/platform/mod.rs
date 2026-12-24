// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Everything that talks to Windows. Other systems would add a sibling of these modules
//! and implement the traits in `traits.rs`.
pub mod audio;
pub mod capture;
pub mod gpu;
pub mod input;
pub mod media;
pub mod shared;
pub mod ocr;
pub mod sources;
pub mod synthetic;
pub mod traits;
pub mod webcam;

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// The performance counter in 100 ns units, the clock Windows stamps capture and audio with.
pub fn qpc() -> i64 {
    let (mut c, mut f) = (0i64, 0i64);
    // SAFETY: valid out pointers. Neither call fails on supported Windows versions.
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (c as i128 * 10_000_000 / f.max(1) as i128) as i64
}
