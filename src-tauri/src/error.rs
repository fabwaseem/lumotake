// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::{Serialize, Serializer, ser::SerializeStruct};

pub type Result<T> = std::result::Result<T, AppError>;

/// Every message is shown to the user, so each one says what happened and what to do next.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Graphics problem: {0}. Update your graphics driver, then restart Lumotake.")]
    Gpu(String),
    #[error("Windows could not process the video ({0}). Try again, or pick a lower quality.")]
    Media(String),
    #[error("Screen capture did not start: {0}. Pick the screen or window again.")]
    Capture(String),
    #[error("Audio capture did not start: {0}. Check the device in Windows sound settings, or turn that track off.")]
    Audio(String),
    #[error("The camera did not start: {0}. Close other apps that use it, or record without it.")]
    Camera(String),
    #[error("Lumotake could not read or write a file: {0}. Check that the drive is connected and has free space.")]
    Io(#[from] std::io::Error),
    #[error("The project list could not be updated: {0}. Restart Lumotake.")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("Cancelled")]
    Cancelled,
}

impl AppError {
    pub fn invalid(m: impl Into<String>) -> Self {
        AppError::Invalid(m.into())
    }

    fn code(&self) -> &'static str {
        match self {
            AppError::Gpu(_) => "gpu",
            AppError::Media(_) => "media",
            AppError::Capture(_) => "capture",
            AppError::Audio(_) => "audio",
            AppError::Camera(_) => "camera",
            AppError::Io(_) => "io",
            AppError::Db(_) => "db",
            AppError::Invalid(_) => "invalid",
            AppError::Cancelled => "cancelled",
        }
    }
}

#[cfg(windows)]
impl From<windows::core::Error> for AppError {
    fn from(e: windows::core::Error) -> Self {
        AppError::Media(format!("{} 0x{:08X}", e.message().trim_end_matches('.'), e.code().0))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Invalid(format!("The project file is damaged: {e}. Restore it from a backup."))
    }
}

#[cfg(windows)]
impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Invalid(format!("A window could not be updated: {e}. Restart Lumotake."))
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut o = s.serialize_struct("AppError", 2)?;
        o.serialize_field("code", self.code())?;
        o.serialize_field("message", &self.to_string())?;
        o.end()
    }
}
