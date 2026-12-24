// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! `core`, `db`, `error` and `store` build and are tested on every system. Everything else talks to
//! Windows: capture, encoding, text recognition and the app that uses them.
pub mod core;
pub mod db;
pub mod error;
pub mod store;

#[cfg(windows)]
mod app;
#[cfg(windows)]
pub mod commands;
#[cfg(windows)]
pub mod export;
#[cfg(windows)]
pub mod guide;
#[cfg(windows)]
pub mod platform;
#[cfg(windows)]
pub mod preview;
#[cfg(windows)]
pub mod recorder;
#[cfg(windows)]
pub mod sample;
#[cfg(windows)]
pub mod scan;
#[cfg(windows)]
pub mod settings;
#[cfg(windows)]
pub mod state;
#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
pub use app::run;
