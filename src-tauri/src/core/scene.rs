// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The one description of a finished frame.
//!
//! `Stage::frame` is pure: the same project, time and size always give the same drawing list.
//! The preview and the exporter hand that list to the same GPU code, so they cannot disagree.
use super::camera::{Camera, View};
use super::cursor::{Path, smooth_step};
use super::events::{Log, Shape};
use super::model::{CamShape, Corner, Cover, Edit, Fit, Media, Style, Zoom};
use super::steps::shown;
use super::timeline::Timeline;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub w: f64,
    pub h: f64,
    /// Moment of the recording to show.
    pub src: f64,
    pub content: Rect,
    pub radius: f64,
    pub shadow: Option<Shadow>,
    /// Camera at the opening and closing of the shutter.
    pub view: [View; 2],
    /// Places that must not be seen, in output pixels, wide enough for a moving camera.
    pub covers: Vec<Rect>,
    pub ripples: Vec<Ripple>,
    pub cursor: Option<Cursor>,
    pub webcam: Option<Cam>,
    pub badge: Option<Badge>,
    /// Name of the step, along the bottom like a caption.
    pub title: Option<Badge>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub blur: f64,
    pub dy: f64,
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ripple {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub shape: Shape,
    pub x: f64,
    pub y: f64,
    /// Side of the square cursor image.
    pub size: f64,
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub rect: Rect,
    pub radius: f64,
    pub mirror: bool,
    pub shadow: Shadow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub label: String,
    pub cx: f64,
    pub cy: f64,
    pub h: f64,
    pub alpha: f64,
}

/// Half of a 180 degree shutter at 30 fps.
const SHUTTER: f64 = 1.0 / 120.0;
const RIPPLE: f64 = 0.55;
const BADGE: f64 = 1.4;
const TITLE: f64 = 3.5;

pub struct Stage {
    pub tl: Timeline,
    pub camera: Camera,
    pub style: Style,
    media: Media,
    path: Path,
    /// Clicks and keys that survive the edit, in output time.
    clicks: Vec<(f64, f64, f64, f64)>,
    keys: Vec<(f64, String)>,
    /// Start, end and name of every step, in output time.
    steps: Vec<(f64, f64, String)>,
    covers: Vec<Cover>,
    ratio: f64,
    /// How much of a zoom block's strength the camera uses. Below 1 when the frame is filled.
    share: f64,
}

impl Stage {
    pub fn new(media: &Media, edit: &Edit, log: &Log) -> Stage {
        let tl = Timeline::new(&edit.clips);
        let path = Path::new(log, media.duration, edit.style.cursor.smoothing);
        let ratio = edit.style.aspect.ratio(media);
        let base = base_view(media, &edit.style, ratio);
        // Filling a frame already crops the picture. A zoom adds only its share on top, or little would stay readable.
        let share = base.0.min(base.1);
        let zooms: Vec<_> = edit.zooms.iter().cloned().map(|z| Zoom { scale: 1.0 + (z.scale - 1.0) * share, ..z }).collect();
        let camera = Camera::new(&zooms, &tl, &path, base);
        let clicks = log
            .clicks
            .iter()
            .filter(|c| tl.keeps(c.t))
            .map(|c| (tl.out_at(c.t), tl.out_at(c.up), c.x, c.y))
            .collect();
        let keys = log
            .keys
            .iter()
            .filter(|k| tl.keeps(k.t) && (!k.special || edit.style.keys.special))
            .map(|k| (tl.out_at(k.t), k.label.clone()))
            .collect();
        let steps = shown(&edit.steps, &tl).into_iter().filter(|s| !s.step.title.is_empty()).map(|s| (s.start, s.end, s.step.title.clone())).collect();
        Stage { tl, camera, style: edit.style.clone(), media: media.clone(), path, clicks, keys, covers: edit.covers.clone(), steps, ratio, share }
    }

    /// The zoom at `t` in the numbers the user sets, for drawing blocks on the timeline.
    pub fn lens(&self, t: f64) -> f64 {
        1.0 + (self.camera.scale(t) - 1.0) / self.share
    }

    /// Output pixels for a quality named by its short side. Always even.
    pub fn size(&self, short: u32) -> (u32, u32) {
        let s = short as f64;
        let (w, h) = if self.ratio >= 1.0 { (s * self.ratio, s) } else { (s, s / self.ratio) };
        // Encoders stop at 4096 pixels.
        let k = (4096.0 / w.max(h)).min(1.0);
        let even = |v: f64| ((v * k / 2.0).round() as u32 * 2).max(2);
        (even(w), even(h))
    }

    pub fn frame(&self, t: f64, w: u32, h: u32) -> Frame {
        let (w, h) = (w as f64, h as f64);
        let short = w.min(h);
        let st = &self.style;
        let content = content_rect(&self.media, st, w, h);
        let src = self.tl.src_at(t);
        let view = self.camera.view(t);
        let shutter = if st.motion_blur { SHUTTER } else { 0.0 };
        let to_canvas = |x: f64, y: f64| {
            (content.x + (x - view.x) / view.w * content.w, content.y + (y - view.y) / view.h * content.h)
        };

        // The pointer grows with the zoom, but less than the picture does.
        let zoom = self.camera.scale(t);
        let box_size = self.media.pointer_scale.max(0.008) * content.h / view.h * zoom.powf(-0.3) * st.cursor.size;

        let i = self.clicks.partition_point(|c| c.0 <= t);
        let mut ripples = Vec::new();
        if st.cursor.clicks {
            for c in self.clicks[..i].iter().rev().take_while(|c| t - c.0 < RIPPLE) {
                let p = (t - c.0) / RIPPLE;
                let (x, y) = to_canvas(c.2, c.3);
                let grow = 1.0 - (1.0 - p).powi(3);
                ripples.push(Ripple { x, y, r: box_size * (0.25 + 0.95 * grow), alpha: (1.0 - p).powi(2) * 0.7 });
            }
        }

        let cursor = (st.cursor.visible && !self.path.is_empty()).then(|| {
            let (x, y) = self.path.at(src);
            let (x, y) = to_canvas(x, y);
            let press = self.clicks[..(i + 1).min(self.clicks.len())]
                .iter()
                .rev()
                .take(2)
                .map(|c| smooth_step((t - c.0 + 0.07) / 0.07).min(1.0 - smooth_step((t - c.1) / 0.16)))
                .fold(0.0, f64::max);
            let alpha = if st.cursor.hide_idle { self.path.presence(src) } else { 1.0 };
            Cursor { shape: self.path.shape(src), x, y, size: box_size * (1.0 - 0.16 * press), alpha }
        });
        let cursor = cursor.filter(|c| c.alpha > 0.004 && c.shape != Shape::Hidden);

        let views = [self.camera.view(t - shutter), self.camera.view(t + shutter)];
        let covers = self
            .covers
            .iter()
            .filter_map(|c| c.at(src))
            .map(|s| {
                let on = |v: &View| {
                    let k = (content.w / v.w, content.h / v.h);
                    (content.x + (s.x - v.x) * k.0, content.y + (s.y - v.y) * k.1, s.w * k.0, s.h * k.1)
                };
                let (a, b) = (on(&views[0]), on(&views[1]));
                let (x, y) = (a.0.min(b.0) - 1.0, a.1.min(b.1) - 1.0);
                Rect { x, y, w: (a.0 + a.2).max(b.0 + b.2) + 1.0 - x, h: (a.1 + a.3).max(b.1 + b.3) + 1.0 - y }
            })
            .collect();

        Frame {
            w,
            h,
            src,
            content,
            radius: st.radius * 0.07 * content.w.min(content.h),
            shadow: (st.shadow > 0.0 && st.padding > 0.0).then_some(Shadow {
                blur: short * (0.02 + 0.06 * st.shadow),
                dy: short * 0.018 * st.shadow,
                alpha: 0.18 + 0.42 * st.shadow,
            }),
            view: views,
            covers,
            ripples,
            cursor,
            webcam: self.webcam(w, h, short, zoom),
            badge: self.badge(t, w, h, short),
            title: self.title(t, w, h, short),
        }
    }

    fn webcam(&self, w: f64, h: f64, short: f64, zoom: f64) -> Option<Cam> {
        let cam = self.media.webcam?;
        let s = &self.style.webcam;
        if !s.visible {
            return None;
        }
        let shrink = if s.shrink_on_zoom { 1.0 - 0.3 * ((zoom - 1.0) / 0.8).clamp(0.0, 1.0) } else { 1.0 };
        let ch = s.size * short * shrink;
        let (cw, radius) = match s.shape {
            CamShape::Circle => (ch, ch / 2.0),
            CamShape::Rounded => (ch, ch * 0.2),
            CamShape::Rectangle => (ch * cam.width.max(1) as f64 / cam.height.max(1) as f64, ch * 0.08),
        };
        let m = short * 0.035;
        let (left, top) = match s.corner {
            Corner::TopLeft => (true, true),
            Corner::TopRight => (false, true),
            Corner::BottomLeft => (true, false),
            Corner::BottomRight => (false, false),
        };
        let rect = Rect { x: if left { m } else { w - m - cw }, y: if top { m } else { h - m - ch }, w: cw, h: ch };
        let shadow = Shadow { blur: short * 0.03, dy: short * 0.008, alpha: 0.4 };
        Some(Cam { rect, radius, mirror: s.mirror, shadow })
    }

    fn title(&self, t: f64, w: f64, h: f64, short: f64) -> Option<Badge> {
        let i = self.steps.partition_point(|s| s.0 <= t).checked_sub(1)?;
        let (from, to, label) = &self.steps[i];
        // Long enough to read, short enough not to cover what follows.
        let last = (from + TITLE).min(*to);
        if !self.style.steps || t >= last {
            return None;
        }
        let alpha = smooth_step((t - from) / 0.2).min(smooth_step((last - t) / 0.2));
        let bh = short * 0.062;
        Some(Badge { label: label.clone(), cx: w / 2.0, cy: h - short * 0.05 - bh / 2.0, h: bh, alpha })
    }

    fn badge(&self, t: f64, w: f64, h: f64, short: f64) -> Option<Badge> {
        let s = &self.style.keys;
        let i = self.keys.partition_point(|k| k.0 <= t).checked_sub(1)?;
        let (at, label) = &self.keys[i];
        let age = t - at;
        if !s.visible || age > BADGE {
            return None;
        }
        // A shortcut that replaces another one appears in place.
        let fresh = i == 0 || at - self.keys[i - 1].0 > BADGE;
        let enter = if fresh { smooth_step(age / 0.12) } else { 1.0 };
        let alpha = enter.min(1.0 - smooth_step((age - BADGE + 0.25) / 0.25));
        let bh = short * 0.062 * s.size;
        // The step's name keeps its place, and the shortcut stands above it.
        let lift = if self.title(t, w, h, short).is_some() { short * 0.075 } else { 0.0 };
        Some(Badge { label: label.clone(), cx: w / 2.0, cy: h - lift - short * 0.05 - bh / 2.0 + (1.0 - enter) * bh * 0.25, h: bh, alpha })
    }
}

fn area(st: &Style, w: f64, h: f64) -> Rect {
    let m = st.padding * 0.2 * w.min(h);
    Rect { x: m, y: m, w: w - 2.0 * m, h: h - 2.0 * m }
}

fn content_rect(media: &Media, st: &Style, w: f64, h: f64) -> Rect {
    let a = area(st, w, h);
    if st.fit == Fit::Fill {
        return a;
    }
    let r = media.width.max(1) as f64 / media.height.max(1) as f64;
    let (cw, ch) = if a.w / a.h > r { (a.h * r, a.h) } else { (a.w, a.w / r) };
    Rect { x: (w - cw) / 2.0, y: (h - ch) / 2.0, w: cw, h: ch }
}

/// The window onto a `w` by `h` picture, as fractions of it, that shows all of it in an
/// `ow` by `oh` frame. Values outside 0..1 are the black bars.
pub fn contain(w: f64, h: f64, ow: f64, oh: f64) -> Rect {
    let k = (w / h) / (ow / oh);
    // Encoder sizes are rounded to even numbers, which is not worth a bar.
    if (k - 1.0).abs() < 0.01 {
        return Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    }
    let (fw, fh) = ((1.0 / k).max(1.0), k.max(1.0));
    Rect { x: (1.0 - fw) / 2.0, y: (1.0 - fh) / 2.0, w: fw, h: fh }
}

fn base_view(media: &Media, st: &Style, ratio: f64) -> (f64, f64) {
    if st.fit == Fit::Fit {
        return (1.0, 1.0);
    }
    let a = area(st, ratio.max(1.0), (1.0 / ratio).max(1.0));
    let r = (a.w / a.h) / (media.width.max(1) as f64 / media.height.max(1) as f64);
    (r.min(1.0), (1.0 / r).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::Event;
    use crate::core::model::{Aspect, WebcamMedia, Zoom, ZoomMode};

    fn stage(aspect: Aspect, fit: Fit) -> Stage {
        let media = Media {
            width: 2560, height: 1440, duration: 10.0, pointer_scale: 0.03,
            webcam: Some(WebcamMedia { width: 1280, height: 720 }), ..Media::default()
        };
        let mut log = Log::default();
        for i in 0..1200 {
            let t = i as f64 / 120.0;
            log.push(Event::Move { t, x: 0.2 + t * 0.06, y: 0.5, s: Shape::Arrow });
        }
        log.push(Event::Click { t: 4.0, x: 0.44, y: 0.5, right: false, down: true });
        log.push(Event::Key { t: 4.2, label: "Ctrl+S".into(), special: false });
        log.push(Event::Key { t: 4.4, label: "Enter".into(), special: true });
        let mut edit = Edit::whole(10.0);
        edit.style.aspect = aspect;
        edit.style.fit = fit;
        edit.zooms.push(Zoom {
            id: "z".into(), start: 3.0, end: 7.0, scale: 2.0, mode: ZoomMode::Follow, x: 0.5, y: 0.5, hold: false,
            ease_in: 0.7, ease_out: 0.7, auto: true,
        });
        Stage::new(&media, &edit, &log)
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * a.abs().max(1.0), "{a} != {b}");
    }

    #[test]
    fn preview_and_export_sizes_give_the_same_picture() {
        for (aspect, fit) in [(Aspect::Wide, Fit::Fit), (Aspect::Tall, Fit::Fill), (Aspect::Square, Fit::Fill)] {
            let s = stage(aspect, fit);
            let (pw, ph) = s.size(540);
            let (ew, eh) = (pw * 4, ph * 4);
            for i in 0..200 {
                let t = i as f64 * 0.05;
                let (a, b) = (s.frame(t, pw, ph), s.frame(t, ew, eh));
                assert_eq!((a.src, a.view), (b.src, b.view));
                close(a.content.x * 4.0, b.content.x);
                close(a.content.w * 4.0, b.content.w);
                assert_eq!(a.ripples.len(), b.ripples.len());
                if let (Some(a), Some(b)) = (a.cursor, b.cursor) {
                    close(a.x * 4.0, b.x);
                    close(a.size * 4.0, b.size);
                }
                if let (Some(a), Some(b)) = (&a.badge, &b.badge) {
                    assert_eq!(a.label, b.label);
                    close(a.h * 4.0, b.h);
                }
            }
        }
    }

    #[test]
    fn sizes_are_even_and_within_encoder_limits() {
        assert_eq!(stage(Aspect::Wide, Fit::Fit).size(1080), (1920, 1080));
        assert_eq!(stage(Aspect::Tall, Fit::Fit).size(1080), (1080, 1920));
        assert_eq!(stage(Aspect::Square, Fit::Fit).size(2160), (2160, 2160));
        assert_eq!(stage(Aspect::Wide, Fit::Fit).size(2160), (3840, 2160));
        let mut s = stage(Aspect::Wide, Fit::Fit);
        s.ratio = 32.0 / 9.0;
        let (w, h) = s.size(2160);
        assert!(w <= 4096 && w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn resized_windows_keep_their_shape() {
        assert_eq!(contain(1920.0, 1080.0, 1280.0, 720.0), Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
        let r = contain(2000.0, 500.0, 1000.0, 1000.0);
        assert_eq!((r.w, r.h, r.y), (1.0, 4.0, -1.5));
    }

    #[test]
    fn filled_vertical_video_keeps_the_pointer_in_frame() {
        let s = stage(Aspect::Tall, Fit::Fill);
        for i in 0..100 {
            let f = s.frame(i as f64 * 0.1, 1080, 1920);
            let c = f.cursor.unwrap();
            assert!(c.x > f.content.x && c.x < f.content.x + f.content.w, "pointer left the frame at {i}");
        }
    }

    #[test]
    fn a_filled_frame_zooms_gently_but_the_block_keeps_its_height() {
        let (fit, fill) = (stage(Aspect::Wide, Fit::Fit), stage(Aspect::Tall, Fit::Fill));
        for i in 0..100 {
            let t = i as f64 * 0.1;
            assert!(fill.camera.scale(t) <= fit.camera.scale(t) + 1e-9);
        }
        let top = |s: &Stage| (0..200).map(|i| s.lens(i as f64 * 0.05)).fold(1.0, f64::max);
        assert!(top(&fit) > 1.2 && (top(&fit) - top(&fill)).abs() < 1e-6);
    }

    #[test]
    fn camera_and_pointer_start_and_stop_gently() {
        let mut log = Log::default();
        for e in crate::core::demo::events(16.0) {
            log.push(e);
        }
        let media = Media { width: 1920, height: 1080, duration: 16.0, pointer_scale: 0.03, ..Default::default() };
        let edit = Edit { zooms: crate::core::autozoom::suggest(&log, 16.0), ..Edit::whole(16.0) };
        let s = Stage::new(&media, &edit, &log);
        let fps = 60.0;
        // Each path in output pixels, frame by frame: camera centre and width, and the pointer.
        let at = |i: usize| {
            let f = s.frame(i as f64 / fps, 1920, 1080);
            let v = s.camera.view(i as f64 / fps);
            let c = f.cursor.map_or((0.0, 0.0), |c| (c.x, c.y));
            [(v.x + v.w / 2.0) * 1920.0, (v.y + v.h / 2.0) * 1080.0, v.w * 1920.0, c.0, c.1]
        };
        let all: Vec<_> = (0..960).map(at).collect();
        for (k, name) in ["camera x", "camera y", "camera width", "pointer x", "pointer y"].iter().enumerate() {
            let speed: Vec<f64> = all.windows(2).map(|w| w[1][k] - w[0][k]).collect();
            let peak = speed.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let kick = speed.windows(2).fold(0.0f64, |m, w| m.max((w[1] - w[0]).abs()));
            println!("{name}: peak {peak:.1} px a frame, largest change of speed {kick:.2}");
            // A jump would change the speed by about its peak in one frame.
            assert!(kick < peak * 0.3 + 0.5, "{name} jerks: {kick:.2} of {peak:.1}");
        }
    }

    #[test]
    fn clicks_and_badges_show_when_they_should() {
        let s = stage(Aspect::Wide, Fit::Fit);
        assert!(s.frame(3.9, 1920, 1080).ripples.is_empty());
        let f = s.frame(4.3, 1920, 1080);
        assert_eq!(f.ripples.len(), 1);
        assert_eq!(f.badge.unwrap().label, "Ctrl+S");
        assert_eq!(s.frame(4.6, 1920, 1080).badge.unwrap().label, "Ctrl+S");
        assert!(s.frame(6.0, 1920, 1080).badge.is_none());
    }
}
