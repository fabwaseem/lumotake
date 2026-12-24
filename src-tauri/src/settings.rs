// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::core::model::Style;
use crate::export::Spec;
use crate::recorder::SystemSound;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "system", "light" or "dark".
    pub theme: String,
    pub library: Option<PathBuf>,
    pub countdown: u32,
    pub auto_zoom: bool,
    pub hotkey_record: String,
    pub hotkey_pause: String,
    /// Keep running in the tray when the window closes, so the hotkeys keep working.
    pub background: bool,
    pub welcomed: bool,
    pub volume: f64,
    pub timeline_height: u32,
    pub inspector_width: u32,
    /// Names and words the user always wants hidden.
    pub private_words: Vec<String>,
    pub record: RecordPrefs,
    pub default_style: Option<Style>,
    pub export: Option<Spec>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordPrefs {
    pub mode: String,
    pub fps: u32,
    pub mic: bool,
    pub mic_id: Option<String>,
    pub system: SystemSound,
    pub camera: bool,
    pub camera_id: Option<String>,
    pub keys: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            library: None,
            countdown: 3,
            auto_zoom: true,
            hotkey_record: "Ctrl+Shift+F9".into(),
            hotkey_pause: "Ctrl+Shift+F10".into(),
            background: false,
            welcomed: false,
            volume: 1.0,
            timeline_height: 334,
            inspector_width: 312,
            private_words: Vec::new(),
            record: RecordPrefs::default(),
            default_style: None,
            export: None,
        }
    }
}

impl Default for RecordPrefs {
    fn default() -> Self {
        RecordPrefs {
            mode: "display".into(), fps: 60, mic: false, mic_id: None, system: SystemSound::All, camera: false, camera_id: None, keys: true,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            self.theme = "system".into();
        }
        self.countdown = self.countdown.min(10);
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 1.0 };
        self.timeline_height = self.timeline_height.clamp(180, 520);
        self.inspector_width = self.inspector_width.clamp(300, 460);
        self.private_words = self.private_words.iter().map(|w| w.trim().chars().take(80).collect::<String>()).filter(|w| w.chars().count() > 1).take(100).collect();
        if let Some(s) = &mut self.default_style {
            s.sanitize();
        }
    }
}
