// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::steps::Step;
use serde::{Deserialize, Serialize};

pub const PROJECT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub sample: bool,
    pub media: Media,
    pub edit: Edit,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Media {
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub has_mic: bool,
    pub has_system: bool,
    pub webcam: Option<WebcamMedia>,
    pub source_label: String,
    /// Height of a normal pointer as a fraction of the captured height.
    pub pointer_scale: f64,
    /// The files behind the recording, in order. Empty when it is one uninterrupted take.
    pub takes: Vec<Take>,
}

/// A stretch of one take. `dir` is a folder inside the project, or empty for the project itself.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Take {
    pub dir: String,
    /// Where it begins in its file.
    pub from: f64,
    /// How long it lasts in the recording.
    pub len: f64,
    /// Seconds of the file per second of the recording. Fits a new picture under an old voice.
    pub rate: f64,
    pub width: u32,
    pub height: u32,
    /// Voice, computer sound and camera, when they come from another take.
    pub sound: Option<Sound>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Sound {
    pub dir: String,
    pub from: f64,
}

impl Default for Take {
    fn default() -> Take {
        Take { dir: String::new(), from: 0.0, len: 0.0, rate: 1.0, width: 0, height: 0, sound: None }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WebcamMedia {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Edit {
    /// Kept pieces of the recording, in source order and never overlapping.
    pub clips: Vec<Clip>,
    /// Zoom blocks in source time, so they stay attached to the action when cuts change.
    pub zooms: Vec<Zoom>,
    pub steps: Vec<Step>,
    /// Places hidden from the finished video, in source time.
    pub covers: Vec<Cover>,
    /// Length of the recording when it was last checked for private information.
    pub checked: Option<f64>,
    pub style: Style,
    pub audio: AudioMix,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub start: f64,
    pub end: f64,
    #[serde(default = "one")]
    pub speed: f64,
    /// Ease from normal speed into `speed` and back instead of switching at the cut.
    #[serde(default)]
    pub ramp: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Private {
    Email,
    Phone,
    Card,
    Iban,
    Key,
    Address,
    /// A word or name the user listed.
    Word,
    /// Drawn by hand.
    #[default]
    Drawn,
}

/// A place in the picture from `t` on, as fractions of the recording.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Spot {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Cover {
    pub id: String,
    pub kind: Private,
    /// Enough to recognise what is hidden, never all of it.
    pub hint: String,
    pub start: f64,
    pub end: f64,
    /// Where it is over time. Between two places both are covered.
    pub path: Vec<Spot>,
    pub on: bool,
}

impl Cover {
    pub fn at(&self, t: f64) -> Option<Spot> {
        if !self.on || t < self.start || t >= self.end {
            return None;
        }
        let i = self.path.partition_point(|s| s.t <= t).max(1) - 1;
        let a = *self.path.get(i)?;
        let Some(b) = self.path.get(i + 1) else { return Some(a) };
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Some(Spot { t, x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y })
    }
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ZoomMode {
    Follow,
    Fixed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Zoom {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub scale: f64,
    pub mode: ZoomMode,
    pub x: f64,
    pub y: f64,
    /// Follow the pointer only when it leaves the frame around `x`, `y`.
    #[serde(default)]
    pub hold: bool,
    pub ease_in: f64,
    pub ease_out: f64,
    #[serde(default)]
    pub auto: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Aspect {
    #[default]
    Source,
    Wide,
    Tall,
    Square,
}

impl Aspect {
    pub fn ratio(self, media: &Media) -> f64 {
        match self {
            Aspect::Source => media.width.max(1) as f64 / media.height.max(1) as f64,
            Aspect::Wide => 16.0 / 9.0,
            Aspect::Tall => 9.0 / 16.0,
            Aspect::Square => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// Show the whole recording.
    #[default]
    Fit,
    /// Fill the canvas shape and pan with the pointer.
    Fill,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Background {
    Solid { color: String },
    Gradient { from: String, to: String, angle: f64 },
    /// File name inside the project folder.
    Image { file: String, blur: f64 },
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CamShape {
    #[default]
    Circle,
    Rounded,
    Rectangle,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub aspect: Aspect,
    pub fit: Fit,
    pub background: Background,
    /// 0 to 1, where 1 is a 20% margin on the short side.
    pub padding: f64,
    /// 0 to 1.
    pub radius: f64,
    /// 0 to 1.
    pub shadow: f64,
    pub motion_blur: bool,
    pub cursor: CursorStyle,
    pub webcam: CamStyle,
    pub keys: KeyStyle,
    /// Show the name of each step in the video.
    pub steps: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CursorStyle {
    pub visible: bool,
    /// 1 is the recorded size.
    pub size: f64,
    /// 0 is the raw path, 1 is the smoothest.
    pub smoothing: f64,
    pub hide_idle: bool,
    pub clicks: bool,
    pub click_color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CamStyle {
    pub visible: bool,
    pub shape: CamShape,
    pub corner: Corner,
    /// Fraction of the short side, 0.1 to 0.5.
    pub size: f64,
    pub mirror: bool,
    pub shrink_on_zoom: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct KeyStyle {
    pub visible: bool,
    /// Also show Enter, Esc, Tab, arrows and function keys pressed alone.
    pub special: bool,
    pub size: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioMix {
    pub mic: f64,
    pub system: f64,
    pub mic_muted: bool,
    pub system_muted: bool,
    /// Silence audio inside clips that do not play at normal speed.
    pub mute_fast: bool,
}

impl Default for Background {
    fn default() -> Self {
        Background::Gradient { from: "#2b3a42".into(), to: "#8a9a8f".into(), angle: 135.0 }
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            aspect: Aspect::Source,
            fit: Fit::Fit,
            background: Background::default(),
            padding: 0.4,
            radius: 0.35,
            shadow: 0.5,
            motion_blur: true, steps: false,
            cursor: CursorStyle::default(),
            webcam: CamStyle::default(),
            keys: KeyStyle::default(),
        }
    }
}

impl Default for CursorStyle {
    fn default() -> Self {
        CursorStyle {
            visible: true,
            size: 1.6,
            smoothing: 0.5,
            hide_idle: false,
            clicks: true,
            click_color: "#ffffff".into(),
        }
    }
}

impl Default for CamStyle {
    fn default() -> Self {
        CamStyle {
            visible: true,
            shape: CamShape::Circle,
            corner: Corner::BottomRight,
            size: 0.24,
            mirror: true,
            shrink_on_zoom: true,
        }
    }
}

impl Default for KeyStyle {
    fn default() -> Self {
        KeyStyle { visible: true, special: false, size: 1.0 }
    }
}

impl Default for AudioMix {
    fn default() -> Self {
        AudioMix { mic: 1.0, system: 0.8, mic_muted: false, system_muted: false, mute_fast: false }
    }
}

fn clean(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

impl Edit {
    pub fn whole(duration: f64) -> Edit {
        Edit {
            clips: vec![Clip { id: "c1".into(), start: 0.0, end: duration, speed: 1.0, ramp: false }],
            ..Edit::default()
        }
    }

    /// Bring untrusted input back into the ranges the renderer expects.
    pub fn sanitize(&mut self, duration: f64) {
        self.clips.truncate(10_000);
        self.zooms.truncate(5_000);
        for c in &mut self.clips {
            c.start = clean(c.start, 0.0, duration, 0.0);
            c.end = clean(c.end, 0.0, duration, duration);
            c.speed = clean(c.speed, 0.25, 16.0, 1.0);
        }
        self.clips.retain(|c| c.end - c.start > 0.001);
        self.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut last = 0.0;
        for c in &mut self.clips {
            c.start = c.start.max(last);
            c.end = c.end.max(c.start);
            last = c.end;
        }
        self.clips.retain(|c| c.end - c.start > 0.001);
        for z in &mut self.zooms {
            z.start = clean(z.start, 0.0, duration, 0.0);
            z.end = clean(z.end, 0.0, duration, duration);
            z.scale = clean(z.scale, 1.0, 6.0, 2.0);
            z.x = clean(z.x, 0.0, 1.0, 0.5);
            z.y = clean(z.y, 0.0, 1.0, 0.5);
            z.ease_in = clean(z.ease_in, 0.05, 3.0, 0.7);
            z.ease_out = clean(z.ease_out, 0.05, 3.0, 0.7);
        }
        self.zooms.retain(|z| z.end - z.start > 0.05);
        self.zooms.sort_by(|a, b| a.start.total_cmp(&b.start));
        for i in 1..self.zooms.len() {
            let prev_end = self.zooms[i - 1].end;
            let z = &mut self.zooms[i];
            z.start = z.start.max(prev_end);
            z.end = z.end.max(z.start);
        }
        self.zooms.retain(|z| z.end - z.start > 0.05);
        self.steps.truncate(500);
        for s in &mut self.steps {
            s.at = clean(s.at, 0.0, duration, 0.0);
            s.shot = clean(s.shot, 0.0, duration, s.at);
            s.title = s.title.chars().filter(|c| !c.is_control()).take(120).collect();
            s.note = s.note.chars().filter(|c| !c.is_control() || *c == '\n').take(1000).collect();
        }
        self.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        self.covers.truncate(2000);
        for c in &mut self.covers {
            c.start = clean(c.start, 0.0, duration, 0.0);
            c.end = clean(c.end, 0.0, duration, duration);
            c.path.truncate(20_000);
            for s in &mut c.path {
                s.t = clean(s.t, 0.0, duration, 0.0);
                (s.x, s.y) = (clean(s.x, 0.0, 1.0, 0.0), clean(s.y, 0.0, 1.0, 0.0));
                (s.w, s.h) = (clean(s.w, 0.0, 1.0 - s.x, 0.1), clean(s.h, 0.0, 1.0 - s.y, 0.1));
            }
            c.path.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
        self.covers.retain(|c| c.end - c.start > 0.001 && !c.path.is_empty());
        self.style.sanitize();
        let a = &mut self.audio;
        a.mic = clean(a.mic, 0.0, 4.0, 1.0);
        a.system = clean(a.system, 0.0, 4.0, 1.0);
    }
}

impl Style {
    pub fn sanitize(&mut self) {
        self.padding = clean(self.padding, 0.0, 1.0, 0.4);
        self.radius = clean(self.radius, 0.0, 1.0, 0.3);
        self.shadow = clean(self.shadow, 0.0, 1.0, 0.5);
        self.cursor.size = clean(self.cursor.size, 0.5, 5.0, 1.6);
        self.cursor.smoothing = clean(self.cursor.smoothing, 0.0, 1.0, 0.5);
        self.webcam.size = clean(self.webcam.size, 0.08, 0.6, 0.24);
        self.keys.size = clean(self.keys.size, 0.5, 2.0, 1.0);
        match &mut self.background {
            Background::Gradient { angle, .. } => *angle = clean(*angle, 0.0, 360.0, 135.0),
            Background::Image { file, blur } => {
                *blur = clean(*blur, 0.0, 1.0, 0.0);
                if file.contains(['/', '\\', ':']) || file.contains("..") {
                    file.clear();
                }
            }
            Background::Solid { .. } => {}
        }
    }
}

/// `#rrggbb` to linear 0..1 channel values, falling back to mid grey.
pub fn hex(color: &str) -> [f32; 3] {
    let h = color.trim_start_matches('#');
    let n = if h.len() == 6 && h.is_ascii() { u32::from_str_radix(h, 16).unwrap_or(0x808080) } else { 0x808080 };
    [(n >> 16 & 255) as f32 / 255.0, (n >> 8 & 255) as f32 / 255.0, (n & 255) as f32 / 255.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_repairs_overlaps_and_nan() {
        let mut e = Edit::whole(10.0);
        e.clips.push(Clip { id: "b".into(), start: 5.0, end: f64::NAN, speed: 900.0, ramp: false });
        e.clips.push(Clip { id: "x".into(), start: 3.0, end: 2.0, speed: 1.0, ramp: false });
        e.zooms.push(Zoom {
            id: "z".into(), start: -4.0, end: 90.0, scale: f64::INFINITY, mode: ZoomMode::Fixed,
            x: 7.0, y: -1.0, hold: false, ease_in: 0.0, ease_out: 99.0, auto: false,
        });
        e.sanitize(10.0);
        assert_eq!(e.clips.len(), 1);
        assert_eq!((e.zooms[0].start, e.zooms[0].end, e.zooms[0].scale), (0.0, 10.0, 2.0));
        assert_eq!((e.zooms[0].x, e.zooms[0].y), (1.0, 0.0));
    }

    #[test]
    fn image_background_cannot_escape_the_project() {
        let mut s = Style { background: Background::Image { file: "..\\..\\secret.png".into(), blur: 0.0 }, ..Style::default() };
        s.sanitize();
        assert_eq!(s.background, Background::Image { file: String::new(), blur: 0.0 });
    }

    #[test]
    fn old_projects_load_with_defaults() {
        let e: Edit = serde_json::from_str(r#"{"clips":[{"id":"a","start":0,"end":3}]}"#).unwrap();
        assert_eq!(e.clips[0].speed, 1.0);
        assert_eq!(e.style, Style::default());
    }
}
