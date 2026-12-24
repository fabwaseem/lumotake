// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! A made-up planning app with a scripted visitor. It feeds the sample project and the tests,
//! so neither ever needs a real screen, voice or keyboard.
use super::art::{measure, paint as ink, round_rect, text};
use super::cursor::smooth_step;
use super::events::{Event, Shape};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, PathBuilder, Pixmap, Stroke, Transform};

pub const LENGTH: f64 = 16.0;
const W: f64 = 1280.0;
const H: f64 = 720.0;

const TYPED: &str = "Record the onboarding video";
const NEW: (f64, f64) = (1138.0, 92.0);
const FIELD: (f64, f64) = (560.0, 330.0);
/// Where the text starts, as Windows reports the caret.
const CARET: (f64, f64) = (446.0, 327.0);
const SAVE: (f64, f64) = (800.0, 446.0);
const CHECK: (f64, f64) = (300.0, 214.0);

/// Pointer stops as (arrive, leave, x, y).
const STOPS: [(f64, f64, f64, f64); 7] = [
    (0.0, 0.8, 640.0, 520.0),
    (1.9, 2.5, NEW.0, NEW.1),
    (3.3, 6.6, FIELD.0, FIELD.1),
    (7.4, 8.1, SAVE.0, SAVE.1),
    (9.6, 10.4, CHECK.0, CHECK.1),
    (11.8, 12.4, 1020.0, 560.0),
    (13.6, 16.0, 700.0, 620.0),
];
const CLICKS: [(f64, f64, f64); 4] =
    [(2.1, NEW.0, NEW.1), (3.5, FIELD.0, FIELD.1), (7.7, SAVE.0, SAVE.1), (10.0, CHECK.0, CHECK.1)];
const TYPE: (f64, f64) = (3.9, 6.4);

fn pointer(t: f64) -> (f64, f64) {
    for w in STOPS.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= a.1 {
            return (a.2, a.3);
        }
        if t < b.0 {
            let k = (t - a.1) / (b.0 - a.1);
            let e = smooth_step(k);
            // A slight arc and wobble, as a hand would do.
            let arc = (k * std::f64::consts::PI).sin() * 34.0;
            let wob = (t * 47.0).sin() * 1.4 * (k * std::f64::consts::PI).sin();
            return (a.2 + (b.2 - a.2) * e + wob, a.3 + (b.3 - a.3) * e - arc + wob);
        }
    }
    let l = STOPS[STOPS.len() - 1];
    (l.2, l.3)
}

/// Everything the visitor does, as a recording would log it. Times wrap every `LENGTH`.
pub fn events(duration: f64) -> Vec<Event> {
    let mut out = Vec::new();
    let mut last = (-1.0, -1.0);
    for i in 0..(duration * 125.0) as u64 {
        let t = i as f64 / 125.0;
        let l = t % LENGTH;
        let (x, y) = pointer(l);
        if (x, y) != last {
            last = (x, y);
            let s = if near((x, y), NEW, 60.0) || near((x, y), SAVE, 50.0) || near((x, y), CHECK, 16.0) {
                Shape::Hand
            } else if l > 3.0 && l < 7.0 && near((x, y), FIELD, 80.0) {
                Shape::Text
            } else {
                Shape::Arrow
            };
            out.push(Event::Move { t, x: x / W, y: y / H, s });
        }
    }
    let mut base = 0.0;
    while base < duration {
        for (t, x, y) in CLICKS {
            for (t, down) in [(base + t, true), (base + t + 0.11, false)] {
                out.push(Event::Click { t, x: x / W, y: y / H, right: false, down });
            }
        }
        out.push(Event::Typing { t: base + TYPE.0, end: base + TYPE.1, x: Some(CARET.0 / W), y: Some(CARET.1 / H) });
        out.push(Event::Key { t: base + 12.6, label: "Ctrl+K".into(), special: false });
        base += LENGTH;
    }
    let at = |e: &Event| match e {
        Event::Move { t, .. } | Event::Click { t, .. } | Event::Key { t, .. } | Event::Typing { t, .. } => *t,
    };
    out.retain(|e| at(e) < duration);
    out.sort_by(|a, b| at(a).total_cmp(&at(b)));
    out
}

fn near(a: (f64, f64), b: (f64, f64), d: f64) -> bool {
    (a.0 - b.0).abs() < d && (a.1 - b.1).abs() < d.min(26.0)
}

struct Pen {
    pm: Pixmap,
    k: f32,
}

type Rgb = [u8; 3];
const INK: Rgb = [28, 33, 36];
const DIM: Rgb = [110, 118, 120];
const LINE: Rgb = [224, 226, 222];
const GREEN: Rgb = [32, 110, 86];

impl Pen {
    #[allow(clippy::too_many_arguments)]
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: u8) {
        let k = self.k;
        if let Some(p) = round_rect(x * k, y * k, w * k, h * k, r * k) {
            let c = Color::from_rgba8(c[0], c[1], c[2], a);
            self.pm.fill_path(&p, &ink(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    fn tick(&mut self, x: f32, y: f32) {
        let mut b = PathBuilder::new();
        b.move_to(x - 4.6, y + 0.2);
        b.line_to(x - 1.4, y + 3.4);
        b.line_to(x + 4.8, y - 3.4);
        let Some(path) = b.finish() else { return };
        let pen = Stroke { width: 2.2, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        self.pm.stroke_path(&path, &ink(Color::WHITE), &pen, Transform::from_scale(self.k, self.k), None);
    }

    fn text(&mut self, s: &str, x: f32, y: f32, px: f32, c: Rgb) {
        let k = self.k;
        text(&mut self.pm, s, x * k, y * k, px * k, c.map(|v| v as f32 / 255.0), 1.0);
    }
}

/// The app at `t`, `width` pixels wide. `flash` lights a corner square during the first
/// tenth of every second so tests can compare picture and sound.
pub fn paint(t: f64, width: u32, flash: Option<bool>) -> Option<Pixmap> {
    let k = width as f32 / W as f32;
    let mut p = Pen { pm: Pixmap::new(width, (H as f32 * k).round() as u32)?, k };
    let l = t % LENGTH;
    p.pm.fill(Color::from_rgba8(248, 248, 245, 255));
    p.rect(0.0, 0.0, 220.0, 720.0, 0.0, [236, 237, 232], 255);
    p.rect(20.0, 24.0, 22.0, 22.0, 6.0, GREEN, 255);
    p.text("Trailhead", 52.0, 41.0, 17.0, INK);
    p.text("Sample app", 21.0, 700.0, 12.0, DIM);
    // Something private to forget about, for trying the check. The address cannot exist.
    p.text("mina@trailhead.example", 21.0, 676.0, 12.5, INK);
    for (i, s) in ["Today", "Launch plan", "Customers", "Reports", "Archive"].iter().enumerate() {
        let y = 92.0 + i as f32 * 36.0;
        if i == 1 {
            p.rect(12.0, y - 21.0, 196.0, 32.0, 7.0, [218, 222, 213], 255);
        }
        p.text(s, 24.0, y, 14.0, if i == 1 { INK } else { DIM });
    }
    p.text("Launch plan", 256.0, 104.0, 28.0, INK);
    let saved = l > 7.85;
    let done = l > 10.05;
    p.text(if saved { "9 tasks, due Friday" } else { "8 tasks, due Friday" }, 256.0, 130.0, 14.0, DIM);
    let press = l > 2.05 && l < 2.25;
    p.rect(1060.0, 74.0, 156.0, 36.0, 8.0, if press { [22, 84, 65] } else { GREEN }, 255);
    p.text("Add a task", 1101.0, 97.0, 14.0, [255, 255, 255]);

    p.rect(256.0, 160.0, 608.0, 520.0, 10.0, LINE, 255);
    p.rect(257.0, 161.0, 606.0, 518.0, 9.0, [255, 255, 255], 255);
    let mut rows = vec![
        ("Write the release notes", "Mina", 1), ("Update the pricing page", "Jonas", 1), ("Test the installer on a clean PC", "Priya", 2),
        ("Send the beta invitations", "Mina", 0), ("Prepare the press kit", "Tomas", 2), ("Check the support articles", "Priya", 0),
        ("Book the launch call", "Jonas", 1), ("Review the analytics events", "Tomas", 0),
    ];
    let slide = if saved { smooth_step((l - 7.85) / 0.3) as f32 } else { 0.0 };
    if saved {
        rows.insert(1, (TYPED, "You", 2));
    }
    for (i, (name, who, tag)) in rows.iter().enumerate() {
        let mut y = 192.0 + i as f32 * 54.0;
        if saved && i > 0 {
            y -= 54.0 * (1.0 - slide);
        }
        if y > 660.0 {
            continue;
        }
        if saved && i == 1 && l < 9.4 {
            p.rect(258.0, y - 6.0, 604.0, 52.0, 0.0, [226, 240, 232], (255.0 * slide) as u8);
        }
        let on = i == 0 && done;
        p.rect(290.0, y + 12.0, 20.0, 20.0, 5.0, if on { GREEN } else { [196, 200, 194] }, 255);
        if !on {
            p.rect(291.5, y + 13.5, 17.0, 17.0, 4.0, [255, 255, 255], 255);
        } else {
            p.tick(300.0, y + 22.0);
        }
        p.text(name, 326.0, y + 27.0, 15.0, if on { DIM } else { INK });
        p.text(who, 690.0, y + 27.0, 13.0, DIM);
        let (label, c): (&str, Rgb) = [("Docs", [214, 226, 236]), ("Site", [238, 228, 205]), ("Launch", [220, 234, 222])][*tag];
        let w = measure(label, 12.0) + 20.0;
        p.rect(776.0, y + 11.0, w, 22.0, 6.0, c, 255);
        p.text(label, 786.0, y + 26.0, 12.0, INK);
        p.rect(257.0, y + 48.0, 606.0, 1.0, 0.0, [240, 240, 236], 255);
    }

    p.rect(888.0, 160.0, 328.0, 246.0, 10.0, LINE, 255);
    p.rect(889.0, 161.0, 326.0, 244.0, 9.0, [255, 255, 255], 255);
    p.text("Progress", 912.0, 194.0, 15.0, INK);
    p.text(if done { "44% done" } else { "33% done" }, 912.0, 216.0, 13.0, DIM);
    for i in 0..7 {
        let v = [38.0, 62.0, 54.0, 88.0, 74.0, 112.0, 96.0][i as usize] + if i == 6 && done { 26.0 * smooth_step((l - 10.05) / 0.5) as f32 } else { 0.0 };
        p.rect(912.0 + i as f32 * 41.0, 380.0 - v, 28.0, v, 4.0, if i == 6 { GREEN } else { [190, 208, 198] }, 255);
    }
    p.rect(888.0, 430.0, 328.0, 250.0, 10.0, LINE, 255);
    p.rect(889.0, 431.0, 326.0, 248.0, 9.0, [255, 255, 255], 255);
    p.text("Activity", 912.0, 464.0, 15.0, INK);
    for (i, (a, b)) in [("Priya finished the smoke test", "12 minutes ago"), ("Jonas moved the launch call", "1 hour ago"), ("Mina shared the draft notes", "Yesterday")].iter().enumerate() {
        let y = 500.0 + i as f32 * 58.0;
        p.rect(912.0, y - 12.0, 30.0, 30.0, 15.0, [[214, 226, 236], [238, 228, 205], [220, 234, 222]][i], 255);
        p.text(a, 954.0, y, 13.5, INK);
        p.text(b, 954.0, y + 18.0, 12.0, DIM);
    }

    if l > 2.2 && l < 7.95 {
        let o = smooth_step((l - 2.2) / 0.2).min(1.0 - smooth_step((l - 7.8) / 0.15)) as f32;
        p.rect(0.0, 0.0, 1280.0, 720.0, 0.0, [20, 26, 24], (96.0 * o) as u8);
        if o > 0.5 {
            let y = (1.0 - o) * 16.0;
            p.rect(400.0, 236.0 + y, 480.0, 252.0, 12.0, [255, 255, 255], 255);
            p.text("Add a task", 428.0, 276.0 + y, 19.0, INK);
            let focus = l > 3.5;
            p.rect(428.0, 304.0 + y, 424.0, 46.0, 8.0, if focus { GREEN } else { [205, 208, 203] }, 255);
            p.rect(429.5, 305.5 + y, 421.0, 43.0, 7.0, [255, 255, 255], 255);
            let n = (((l - TYPE.0) / (TYPE.1 - TYPE.0)).clamp(0.0, 1.0) * TYPED.len() as f64) as usize;
            let typed = &TYPED[..n];
            if n == 0 {
                p.text("What needs doing?", 444.0, 333.0 + y, 16.0, [160, 166, 164]);
            } else {
                p.text(typed, 444.0, 333.0 + y, 16.0, INK);
            }
            if focus && (l * 2.0) as i64 % 2 == 0 {
                p.rect(446.0 + measure(typed, 16.0), 316.0 + y, 1.6, 22.0, 0.0, INK, 255);
            }
            p.text("Assign to me", 428.0, 386.0 + y, 14.0, DIM);
            p.rect(818.0, 372.0 + y, 34.0, 20.0, 10.0, GREEN, 255);
            p.rect(834.0, 374.0 + y, 16.0, 16.0, 8.0, [255, 255, 255], 255);
            p.text("Cancel", 684.0, 451.0 + y, 14.0, DIM);
            p.rect(748.0, 428.0 + y, 104.0, 36.0, 8.0, if l > 7.66 { [22, 84, 65] } else { GREEN }, 255);
            p.text("Save", 784.0, 451.0 + y, 14.0, [255, 255, 255]);
        }
    }
    if let Some(on) = flash {
        let v = if on { 255 } else { 0 };
        p.rect(0.0, 560.0, 120.0, 120.0, 0.0, [v, v, v], 255);
    }
    Some(p.pm)
}

/// Sample soundtrack: a soft two-note chime on each click, quiet room tone otherwise.
pub fn chime(t: f64) -> f32 {
    let l = t % LENGTH;
    let mut v = 0.0;
    for (i, (c, ..)) in CLICKS.iter().enumerate() {
        let d = l - c;
        if (0.0..1.2).contains(&d) {
            let f = [392.0, 440.0, 523.25, 587.33][i];
            let e = (-d * 5.0).exp() * (d * 400.0).min(1.0);
            v += ((d * f * std::f64::consts::TAU).sin() + 0.4 * (d * f * 1.5 * std::f64::consts::TAU).sin()) * e * 0.16;
        }
    }
    v as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camera::Camera;
    use crate::core::cursor::Path;
    use crate::core::model::Clip;
    use crate::core::timeline::Timeline;
    use crate::core::{autozoom, events::Log};

    #[test]
    fn sample_story_gets_useful_zooms() {
        let mut log = Log::default();
        for e in events(LENGTH) {
            log.push(e);
        }
        let z = autozoom::suggest(&log, LENGTH);
        assert!((1..=3).contains(&z.len()), "{z:?}");
        // The whole "Add a task" dialog stays in a still picture from the first letter to Save.
        let tl = Timeline::new(&[Clip { id: String::new(), start: 0.0, end: LENGTH, speed: 1.0, ramp: false }]);
        let cam = Camera::new(&z, &tl, &Path::new(&log, LENGTH, 0.5), (1.0, 1.0));
        for t in [3.5, 3.9, 4.6, 6.4, 7.0, 7.7, 7.9] {
            let v = cam.view(t);
            assert!(v.x < 400.0 / W && v.y < 236.0 / H && v.x + v.w > 880.0 / W && v.y + v.h > 488.0 / H, "{t} {v:?}");
        }
        assert!(log.keys.iter().all(|k| !k.label.is_empty()));
    }

    #[test]
    fn paints_at_any_size() {
        assert_eq!(paint(5.0, 640, None).map(|p| (p.width(), p.height())), Some((640, 360)));
    }
}
