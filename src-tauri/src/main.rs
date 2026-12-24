// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    lumotake_lib::run();
}

/// Recording and encoding exist only for Windows so far, so there is no app to open elsewhere.
#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("Lumotake records on Windows only for now. Linux and macOS are planned: https://github.com/fabwaseem/lumotake");
    std::process::ExitCode::FAILURE
}
