// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! See `windows.rs`. The recorder it measures exists only there.
#[cfg(windows)]
#[path = "windows.rs"]
mod proof;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    proof::main()
}

#[cfg(not(windows))]
fn main() {
    println!("There is no recorder to measure on this system yet.");
}
