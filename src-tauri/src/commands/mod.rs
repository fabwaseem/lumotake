// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Thin layer between the interface and the rest of the app.
pub mod editor;
pub mod library;
pub mod record;
pub mod system;

use crate::error::{AppError, Result};
use crate::state::App;
use std::sync::Arc;

pub type Shared<'a> = tauri::State<'a, Arc<App>>;

/// Run blocking work off the interface thread.
pub async fn work<T: Send + 'static>(app: &Shared<'_>, f: impl FnOnce(&App) -> Result<T> + Send + 'static) -> Result<T> {
    let app = Arc::clone(app);
    tauri::async_runtime::spawn_blocking(move || f(&app))
        .await
        .map_err(|_| AppError::invalid("Something went wrong inside Lumotake. Try again; your project is saved."))?
}
