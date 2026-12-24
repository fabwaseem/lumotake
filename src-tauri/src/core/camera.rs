// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The virtual camera: how far in and where it looks at every output moment.
use super::cursor::{Path, smooth_step};
use super::model::{Zoom, ZoomMode};
use super::timeline::Timeline;

const HZ: f64 = 60.0;
/// Blocks closer than this pan straight from one to the next.
const CHAIN: f64 = 0.5;

/// Visible part of the recording, as fractions of its width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

struct Block {
    start: f64,
    end: f64,
    scale: f64,
    ease_in: f64,
    ease_out: f64,
    chained: bool,
    chains_on: bool,
    focus: Focus,
}

enum Focus {
    Fixed(f64, f64),
    /// Path sampled at `HZ` from the block start.
    Follow(Vec<(f64, f64)>),
}

impl Focus {
    fn at(&self, dt: f64) -> (f64, f64) {
        match self {
            Focus::Fixed(x, y) => (*x, *y),
            Focus::Follow(p) => sample(p, dt),
        }
    }
}

fn sample(p: &[(f64, f64)], dt: f64) -> (f64, f64) {
    let Some(last) = p.len().checked_sub(1) else { return (0.5, 0.5) };
    let k = (dt * HZ).clamp(0.0, last as f64);
    let a = k as usize;
    let b = (a + 1).min(last);
    let f = k - a as f64;
    (p[a].0 + (p[b].0 - p[a].0) * f, p[a].1 + (p[b].1 - p[a].1) * f)
}

pub struct Camera {
    base: (f64, f64),
    /// Slow pan used when the canvas shape crops the recording.
    pan: Vec<(f64, f64)>,
    blocks: Vec<Block>,
}

impl Camera {
    /// `base` is the part of the recording visible at zoom 1.
    pub fn new(zooms: &[Zoom], tl: &Timeline, path: &Path, base: (f64, f64)) -> Camera {
        let total = tl.duration();
        let mut blocks: Vec<Block> = Vec::new();
        for z in zooms {
            let (a, b) = (tl.out_at(z.start), tl.out_at(z.end));
            if b - a < 0.1 || z.scale <= 1.001 {
                continue;
            }
            let room = (b - a) * 0.45;
            let half = (base.0 / z.scale / 2.0, base.1 / z.scale / 2.0);
            let focus = match z.mode {
                ZoomMode::Follow if !path.is_empty() => {
                    Focus::Follow(follow(tl, path, a, (b + 0.6).min(total), half, z.ease_in.min(room), z.hold.then_some((z.x, z.y))))
                }
                _ => Focus::Fixed(clamp(z.x, half.0), clamp(z.y, half.1)),
            };
            let chained = blocks.last().is_some_and(|p| a - p.end < CHAIN);
            if chained && let Some(p) = blocks.last_mut() {
                p.chains_on = true;
            }
            blocks.push(Block {
                start: a,
                end: b,
                scale: z.scale,
                ease_in: z.ease_in.min(room),
                ease_out: z.ease_out.min(room),
                chained,
                chains_on: false,
                focus,
            });
        }
        let pan = if (base.0 < 0.999 || base.1 < 0.999) && !path.is_empty() {
            follow(tl, path, 0.0, total, (base.0 / 2.0, base.1 / 2.0), 0.0, None)
        } else {
            Vec::new()
        };
        Camera { base, pan, blocks }
    }

    /// Zoom level and focus. The focus is already inside the frame for the block's full scale.
    fn state(&self, t: f64) -> (f64, f64, (f64, f64)) {
        let i = self.blocks.partition_point(|b| b.start <= t);
        let Some(i) = i.checked_sub(1) else { return (1.0, 1.0, (0.5, 0.5)) };
        let b = &self.blocks[i];
        let focus = b.focus.at(t - b.start);
        let up = smooth_step((t - b.start) / b.ease_in);
        if b.chained && up < 1.0 {
            let p = &self.blocks[i - 1];
            let pf = p.focus.at(t - p.start);
            let mix = |a: f64, b: f64| a + (b - a) * up;
            let s = (mix(p.scale.ln(), b.scale.ln())).exp();
            return (s, s, (mix(pf.0, focus.0), mix(pf.1, focus.1)));
        }
        let down = if b.chains_on { 1.0 } else { smooth_step((b.end - t) / b.ease_out) };
        ((b.scale.ln() * up.min(down)).exp(), b.scale, focus)
    }

    pub fn scale(&self, t: f64) -> f64 {
        self.state(t).0
    }

    pub fn view(&self, t: f64) -> View {
        let (s, full, focus) = self.state(t);
        let c = if self.pan.is_empty() { (0.5, 0.5) } else { sample(&self.pan, t) };
        // Moving the centre in step with 1/s zooms about a fixed point and never leaves the frame.
        let k = if full > 1.0001 { (1.0 - 1.0 / s) / (1.0 - 1.0 / full) } else { 0.0 };
        let (w, h) = (self.base.0 / s, self.base.1 / s);
        let cx = clamp(c.0 + (focus.0 - c.0) * k, w / 2.0);
        let cy = clamp(c.1 + (focus.1 - c.1) * k, h / 2.0);
        View { x: cx - w / 2.0, y: cy - h / 2.0, w, h }
    }
}

fn clamp(v: f64, half: f64) -> f64 {
    if half >= 0.5 { 0.5 } else { v.clamp(half, 1.0 - half) }
}

/// Follow the pointer like an operator would: hold still while it stays near the middle,
/// then glide after it. The future is known, so the camera leads slightly.
fn follow(tl: &Timeline, path: &Path, a: f64, b: f64, half: (f64, f64), settle: f64, hold: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let n = ((b - a).max(0.0) * HZ).ceil() as usize + 2;
    // A prepared frame already holds everything, so the pointer may go near its edge before the camera moves.
    // In a frame narrower than the recording it does not hold everything, and the pointer matters more.
    let ready = hold.is_some() && (half.0 - half.1).abs() < 1e-6;
    let k = if ready { 0.72 } else { 0.45 };
    // What to look at, and how far from the middle it may be.
    let look = |t: f64| {
        let src = tl.src_at((t + 0.2).min(tl.duration()));
        match path.typing(src).filter(|_| !ready) {
            // People read what is typed, not where the pointer rests. The text needs room on its right.
            Some(p) => ((p.0 + half.0 * 0.45, p.1), (half.0 * 0.15, half.1 * k)),
            None => (path.at(src), (half.0 * k, half.1 * k)),
        }
    };
    // Start where the pointer will be once the zoom has arrived.
    let (first, dead) = look(a + settle);
    let aim = hold.map_or(first, |h| (h.0.clamp(first.0 - dead.0, first.0 + dead.0), h.1.clamp(first.1 - dead.1, first.1 + dead.1)));
    let mut target = (clamp(aim.0, half.0), clamp(aim.1, half.1));
    let mut pos = target;
    let mut vel = (0.0, 0.0);
    let (w, dt) = (5.0, 1.0 / HZ);
    (0..n)
        .map(|k| {
            let t = a + k as f64 * dt;
            if t >= a + settle {
                let (c, dead) = look(t);
                target.0 = clamp(target.0.clamp(c.0 - dead.0, c.0 + dead.0), half.0);
                target.1 = clamp(target.1.clamp(c.1 - dead.1, c.1 + dead.1), half.1);
            }
            for (p, v, g) in [(&mut pos.0, &mut vel.0, target.0), (&mut pos.1, &mut vel.1, target.1)] {
                *v += (w * w * (g - *p) - 2.0 * w * *v) * dt;
                *p += *v * dt;
            }
            pos
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::{Log, Shape, Typing};
    use crate::core::model::Clip;

    fn tl(d: f64) -> Timeline {
        Timeline::new(&[Clip { id: String::new(), start: 0.0, end: d, speed: 1.0, ramp: false }])
    }

    fn zoom(start: f64, end: f64, scale: f64, mode: ZoomMode, x: f64, y: f64) -> Zoom {
        Zoom { id: String::new(), start, end, scale, mode, x, y, hold: false, ease_in: 0.7, ease_out: 0.7, auto: false }
    }

    fn sweep() -> Path {
        let mut log = Log::default();
        for i in 0..2500 {
            let t = i as f64 * 0.008;
            log.moves.push((t, 0.5 + 0.6 * (t * 0.9).sin(), 0.5 + 0.6 * (t * 0.7).cos(), Shape::Arrow));
        }
        Path::new(&log, 20.0, 0.5)
    }

    #[test]
    fn view_never_leaves_the_recording_or_jumps() {
        let zs = [
            zoom(1.0, 4.0, 2.5, ZoomMode::Follow, 0.0, 0.0),
            zoom(4.2, 7.0, 3.0, ZoomMode::Fixed, 1.0, 0.0),
            zoom(9.0, 9.5, 6.0, ZoomMode::Follow, 0.0, 0.0),
            zoom(12.0, 20.0, 1.8, ZoomMode::Follow, 0.0, 0.0),
        ];
        let p = sweep();
        for base in [(1.0, 1.0), (0.316, 1.0)] {
            let c = Camera::new(&zs, &tl(20.0), &p, base);
            let mut last: Option<View> = None;
            for i in 0..=4800 {
                let v = c.view(i as f64 / 240.0);
                assert!(v.x >= -1e-9 && v.y >= -1e-9 && v.x + v.w <= 1.0 + 1e-9 && v.y + v.h <= 1.0 + 1e-9, "{i} {v:?}");
                if let Some(l) = last {
                    let d = (l.x - v.x).abs().max((l.y - v.y).abs()).max((l.w - v.w).abs());
                    // The 6x block has under a quarter second to arrive, so it moves fast.
                    assert!(d < 0.035, "jump of {d} at {}", i as f64 / 240.0);
                }
                last = Some(v);
            }
        }
    }

    #[test]
    fn a_narrow_frame_follows_the_text_and_not_the_resting_pointer() {
        let log = Log {
            moves: vec![(0.0, 0.6, 0.5, Shape::Arrow), (10.0, 0.6, 0.5, Shape::Arrow)],
            typing: vec![Typing { t: 4.0, end: 7.0, at: Some((0.35, 0.45)) }],
            ..Log::default()
        };
        let path = Path::new(&log, 10.0, 0.5);
        for zooms in [vec![], vec![zoom(3.0, 8.0, 1.2, ZoomMode::Follow, 0.0, 0.0)]] {
            let c = Camera::new(&zooms, &tl(10.0), &path, (0.316, 1.0));
            assert!(c.view(1.0).x > 0.35, "the pointer comes first when nothing is typed");
            for t in [4.6, 5.5, 7.0] {
                let at = (0.35 - c.view(t).x) / c.view(t).w;
                assert!((0.1..0.45).contains(&at), "text starts at {at} of the frame at {t}");
            }
        }
    }

    #[test]
    fn fixed_zoom_reaches_and_leaves_its_target() {
        let c = Camera::new(&[zoom(2.0, 6.0, 2.0, ZoomMode::Fixed, 0.3, 0.6)], &tl(10.0), &Path::default(), (1.0, 1.0));
        assert_eq!(c.view(1.0), View { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
        let v = c.view(4.0);
        assert!((v.x - 0.05).abs() < 1e-9 && (v.y - 0.35).abs() < 1e-9 && (v.w - 0.5).abs() < 1e-9);
        assert!((c.scale(6.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn close_blocks_do_not_zoom_out_between() {
        let c = Camera::new(
            &[zoom(1.0, 3.0, 2.0, ZoomMode::Fixed, 0.2, 0.2), zoom(3.3, 6.0, 2.0, ZoomMode::Fixed, 0.8, 0.8)],
            &tl(8.0), &Path::default(), (1.0, 1.0),
        );
        for i in 0..100 {
            assert!(c.scale(2.0 + i as f64 * 0.03) > 1.99);
        }
    }

    #[test]
    fn a_cut_through_a_zoom_keeps_it_attached() {
        let t = Timeline::new(&[
            Clip { id: String::new(), start: 0.0, end: 3.0, speed: 1.0, ramp: false },
            Clip { id: String::new(), start: 5.0, end: 10.0, speed: 1.0, ramp: false },
        ]);
        let c = Camera::new(&[zoom(4.0, 8.0, 2.0, ZoomMode::Fixed, 0.5, 0.5)], &t, &Path::default(), (1.0, 1.0));
        assert!((c.scale(2.9) - 1.0).abs() < 1e-9);
        assert!((c.scale(4.5) - 2.0).abs() < 1e-9);
        assert!((c.scale(6.1) - 1.0).abs() < 1e-9);
    }
}
