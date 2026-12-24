// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Finds the moments worth a closer look, and frames them so that everything that matters stays in view.
//!
//! Each click and each stretch of typing asks for some room around it. Neighbouring actions share one
//! still frame when they fit together. When they do not fit, the picture stays wide: a camera that keeps
//! jumping is worse than no zoom.
use super::events::Log;
use super::model::{Zoom, ZoomMode};

const LEAD: f64 = 0.8;
const TAIL: f64 = 1.6;
/// Actions closer than this share one zoom when they fit.
const MERGE: f64 = 2.0;
/// Across a longer pause, one zoom goes on only if that hardly loosens the frame.
const LINGER: f64 = 3.6;
/// The camera needs this long to get from one place to the next.
const MOVE: f64 = 1.0;
/// A view held for less than this is not worth moving for.
const HOLD: f64 = 1.2;

/// Below `LEAST` a zoom only looks like a mistake; above `MOST` people lose their place.
const LEAST: f64 = 1.25;
const GOOD: f64 = 1.4;
const MOST: f64 = 1.7;
/// Part of the view kept free on every side.
const MARGIN: f64 = 0.1;

/// Room around a click, as fractions of the picture: enough for its button or menu.
const CLICK: (f64, f64) = (0.14, 0.15);
/// Text starts at the caret and grows to the right.
const TYPED: (f64, f64) = (0.19, 0.15);
const GROWS: f64 = 0.09;
const POINTER: (f64, f64) = (0.04, 0.04);

#[derive(Clone, Copy, Debug)]
struct Frame {
    lo: (f64, f64),
    hi: (f64, f64),
}

impl Frame {
    fn around(p: (f64, f64), room: (f64, f64)) -> Frame {
        // There is nothing to show beyond the edge of the picture.
        Frame { lo: ((p.0 - room.0).max(0.0), (p.1 - room.1).max(0.0)), hi: ((p.0 + room.0).min(1.0), (p.1 + room.1).min(1.0)) }
    }

    fn with(self, o: Frame) -> Frame {
        Frame { lo: (self.lo.0.min(o.lo.0), self.lo.1.min(o.lo.1)), hi: (self.hi.0.max(o.hi.0), self.hi.1.max(o.hi.1)) }
    }

    /// The closest zoom that shows all of it inside the margin.
    fn scale(self) -> f64 {
        let size = (self.hi.0 - self.lo.0).max(self.hi.1 - self.lo.1).max(1e-3);
        ((1.0 - 2.0 * MARGIN) / size).min(MOST)
    }

    fn center(self) -> (f64, f64) {
        ((self.lo.0 + self.hi.0) / 2.0, (self.lo.1 + self.hi.1) / 2.0)
    }
}

struct Group {
    start: f64,
    end: f64,
    frame: Frame,
}

fn inside(p: (f64, f64)) -> bool {
    (0.0..=1.0).contains(&p.0) && (0.0..=1.0).contains(&p.1)
}

fn actions(log: &Log, duration: f64) -> Vec<Group> {
    let mut out = Vec::new();
    for c in &log.clicks {
        // The click that stops a recording is not part of the demo.
        if inside((c.x, c.y)) && c.t > 0.3 && c.t < duration - 0.6 {
            out.push(Group { start: c.t, end: c.up.min(c.t + 4.0), frame: Frame::around((c.x, c.y), CLICK) });
        }
    }
    for t in log.typing.iter().filter(|t| t.end - t.t > 0.4) {
        // Without a known place, people type where they clicked last.
        let last = || log.clicks.iter().rev().find(|c| c.t <= t.t).map(|c| (c.x, c.y));
        if let Some(p) = t.at.or_else(last).filter(|p| inside(*p)) {
            out.push(Group { start: t.t, end: t.end, frame: Frame::around((p.0 + GROWS, p.1), TYPED) });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

pub fn suggest(log: &Log, duration: f64) -> Vec<Zoom> {
    // Where the pointer goes between two actions has to be in view as well.
    let travel = |a: f64, b: f64, f: Frame| {
        let i = log.moves.partition_point(|m| m.0 < a);
        log.moves[i..].iter().take_while(|m| m.0 <= b).filter(|m| inside((m.1, m.2))).fold(f, |f, m| f.with(Frame::around((m.1, m.2), POINTER)))
    };

    let mut groups: Vec<Group> = Vec::new();
    for a in actions(log, duration) {
        if let Some(g) = groups.last_mut() {
            let gap = a.start - g.end;
            let both = if gap < LINGER { travel(g.end, a.start, g.frame.with(a.frame)) } else { g.frame.with(a.frame) };
            let fits = both.scale();
            if gap < MOVE || (gap < MERGE && fits >= LEAST) || (gap < LINGER && fits >= GOOD) {
                (g.end, g.frame) = (g.end.max(a.end), both);
                continue;
            }
        }
        groups.push(a);
    }

    let mut out: Vec<Zoom> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        // Rounded down, so that rounding never cuts anything off.
        let scale = (g.frame.scale() * 20.0 + 1e-6).floor() / 20.0;
        let next = groups.get(i + 1).map_or(f64::MAX, |n| n.start - LEAD);
        let start = (g.start - LEAD).max(out.last().map_or(0.0, |p| p.end));
        let end = (g.end + TAIL).min(duration).min(next.max(g.end));
        if scale < LEAST || end - g.start < HOLD {
            continue;
        }
        let (x, y) = g.frame.center();
        out.push(Zoom {
            id: format!("auto{}", out.len() + 1),
            start,
            end,
            scale,
            mode: ZoomMode::Follow,
            x,
            y,
            hold: true,
            ease_in: (g.start - start).clamp(0.3, 0.8),
            ease_out: 0.8,
            auto: true,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camera::{Camera, View};
    use crate::core::cursor::Path;
    use crate::core::events::{Click, Shape, Typing};
    use crate::core::model::Clip;
    use crate::core::timeline::Timeline;

    fn click(t: f64, x: f64, y: f64) -> Click {
        Click { t, up: t + 0.1, x, y, right: false }
    }

    /// A pointer that rests on each click and glides to the next in the 0.8 seconds before it.
    fn visit(clicks: &[(f64, f64, f64)], typing: Vec<Typing>, duration: f64) -> Log {
        let mut log = Log { clicks: clicks.iter().map(|c| click(c.0, c.1, c.2)).collect(), typing, ..Log::default() };
        for i in 0..(duration * 100.0) as usize {
            let t = i as f64 / 100.0;
            let k = clicks.partition_point(|c| c.0 <= t);
            let from = clicks[k.saturating_sub(1)];
            let to = clicks[k.min(clicks.len() - 1)];
            let f = (1.0 - (to.0 - 0.1 - t) / 0.7).clamp(0.0, 1.0);
            log.moves.push((t, from.1 + (to.1 - from.1) * f, from.2 + (to.2 - from.2) * f, Shape::Arrow));
        }
        log
    }

    fn film(log: &Log, duration: f64) -> (Vec<Zoom>, Camera) {
        let tl = Timeline::new(&[Clip { id: String::new(), start: 0.0, end: duration, speed: 1.0, ramp: false }]);
        let z = suggest(log, duration);
        let c = Camera::new(&z, &tl, &Path::new(log, duration, 0.5), (1.0, 1.0));
        (z, c)
    }

    /// Smallest distance from a point to the edge of the view, as a part of it. Edges of the picture do not count.
    fn margin(v: View, p: (f64, f64)) -> f64 {
        let side = |lo: f64, size: f64, p: f64| {
            let a = if lo < 1e-6 { 1.0 } else { (p - lo) / size };
            let b = if lo + size > 1.0 - 1e-6 { 1.0 } else { (lo + size - p) / size };
            a.min(b)
        };
        side(v.x, v.w, p.0).min(side(v.y, v.h, p.1))
    }

    /// Every action, and the pointer while the camera is close, stays inside the safe area.
    fn all_in_view(log: &Log, cam: &Camera, duration: f64) {
        for c in &log.clicks {
            for t in [c.t, c.up] {
                assert!(margin(cam.view(t), (c.x, c.y)) >= MARGIN - 1e-6, "click at {} {} in {:?}", c.x, c.y, cam.view(t));
            }
        }
        let path = Path::new(log, duration, 0.5);
        for i in 0..(duration * 30.0) as usize {
            let t = i as f64 / 30.0;
            assert!(margin(cam.view(t), path.at(t)) > 0.0, "pointer left the picture at {t}");
        }
    }

    #[test]
    fn groups_nearby_actions_and_never_overlaps() {
        let log = Log {
            clicks: vec![click(2.0, 0.2, 0.2), click(3.5, 0.25, 0.22), click(12.0, 0.8, 0.8), click(16.2, 0.1, 0.1), click(29.8, 0.99, 0.01)],
            typing: vec![Typing { t: 4.5, end: 8.0, at: None }],
            ..Log::default()
        };
        let z = suggest(&log, 30.0);
        assert_eq!(z.len(), 3);
        assert!((z[0].start - 1.2).abs() < 1e-9 && (z[0].end - 9.6).abs() < 1e-9);
        assert!(z.windows(2).all(|w| w[0].end <= w[1].start));
        assert!(z.iter().all(|z| (LEAST..=MOST).contains(&z.scale)));
    }

    #[test]
    fn ignores_clicks_outside_and_very_short_recordings() {
        let log = Log { clicks: vec![click(1.0, 1.4, 0.2)], ..Log::default() };
        assert!(suggest(&log, 10.0).is_empty());
        let log = Log { clicks: vec![click(0.2, 0.4, 0.2)], ..Log::default() };
        assert!(suggest(&log, 0.5).is_empty());
    }

    #[test]
    fn clicks_at_edges_and_corners_stay_in_view() {
        for (x, y) in [(0.01, 0.01), (0.99, 0.01), (0.01, 0.99), (0.99, 0.99), (0.5, 0.0), (0.5, 1.0), (0.0, 0.5), (1.0, 0.5), (0.86, 0.12)] {
            let log = visit(&[(3.0, x, y)], vec![], 8.0);
            let (z, cam) = film(&log, 8.0);
            assert_eq!(z.len(), 1, "{x} {y}");
            assert!(z[0].scale >= GOOD);
            all_in_view(&log, &cam, 8.0);
        }
    }

    #[test]
    fn a_dialog_is_shown_whole_and_the_camera_holds_still() {
        // A field in the upper left of a dialog, then its button in the lower right.
        let typing = vec![Typing { t: 3.6, end: 6.5, at: Some((0.44, 0.46)) }];
        let log = visit(&[(3.0, 0.44, 0.46), (7.6, 0.625, 0.62)], typing, 12.0);
        let (z, cam) = film(&log, 12.0);
        assert_eq!(z.len(), 1, "{z:?}");
        let v = cam.view(3.0);
        for t in [3.5, 5.0, 6.5, 7.0, 7.6, 7.9] {
            let n = cam.view(t);
            assert!((n.x - v.x).abs() < 2e-3 && (n.y - v.y).abs() < 2e-3, "moved at {t}");
        }
        // The dialog itself, around the two places that were used.
        assert!(margin(v, (0.3125, 0.328)) > 0.05 && margin(v, (0.6875, 0.678)) > 0.05, "{v:?}");
        all_in_view(&log, &cam, 12.0);
    }

    #[test]
    fn quick_activity_all_over_the_screen_stays_wide() {
        let far: Vec<_> = (0..12).map(|i| (1.5 + i as f64 * 0.9, if i % 2 == 0 { 0.08 } else { 0.92 }, 0.1 + 0.07 * i as f64)).collect();
        let log = visit(&far, vec![], 15.0);
        assert!(suggest(&log, 15.0).is_empty());
        // Slightly slower, there would be time to move, but not to look.
        let far: Vec<_> = (0..8).map(|i| (1.5 + i as f64 * 1.5, if i % 2 == 0 { 0.08 } else { 0.92 }, 0.5)).collect();
        let log = visit(&far, vec![], 16.0);
        let (z, cam) = film(&log, 16.0);
        assert!(z.len() <= 1, "{z:?}");
        all_in_view(&log, &cam, 16.0);
    }

    #[test]
    fn wider_activity_gets_a_gentler_zoom() {
        let at = |d: f64| suggest(&visit(&[(3.0, 0.5 - d, 0.5), (4.5, 0.5 + d, 0.5)], vec![], 9.0), 9.0).iter().map(|z| z.scale).fold(1.0, f64::max);
        assert!(at(0.02) > at(0.13) && at(0.13) > at(0.17) && at(0.17) >= LEAST, "{} {} {}", at(0.02), at(0.13), at(0.17));
    }

    #[test]
    fn far_places_with_time_between_get_one_calm_move_each() {
        let log = visit(&[(3.0, 0.15, 0.2), (9.0, 0.85, 0.8), (15.0, 0.2, 0.85)], vec![], 20.0);
        let (z, cam) = film(&log, 20.0);
        assert_eq!(z.len(), 3);
        all_in_view(&log, &cam, 20.0);
    }

    #[test]
    fn many_random_recordings_never_lose_the_action() {
        let mut seed = 7u64;
        let mut roll = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        for _ in 0..300 {
            let mut t = 1.0;
            let clicks: Vec<_> = (0..14)
                .map(|_| {
                    t += 0.9 + roll() * 4.0;
                    (t, roll(), roll())
                })
                .collect();
            let log = visit(&clicks, vec![], t + 4.0);
            let (_, cam) = film(&log, t + 4.0);
            all_in_view(&log, &cam, t + 4.0);
        }
    }
}
