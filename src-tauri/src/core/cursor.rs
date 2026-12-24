// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Turns the raw pointer log into a smooth path that still lands exactly on every click.
use super::events::{Log, Shape};

/// Samples per second of the prepared path.
pub const HZ: f64 = 120.0;
/// A longer gap between log entries means the pointer was resting.
const REST: f64 = 0.03;

#[derive(Clone, Debug, Default)]
pub struct Path {
    pts: Vec<(f32, f32)>,
    shapes: Vec<(f64, Shape)>,
    /// Moments the pointer moved or clicked, for hiding it while idle.
    active: Vec<f64>,
    /// Longer stretches of typing with the place of the text: from, to, x, y.
    typing: Vec<(f64, f64, f64, f64)>,
}

impl Path {
    pub fn new(log: &Log, duration: f64, smoothing: f64) -> Path {
        let m = &log.moves;
        if m.is_empty() {
            return Path::default();
        }
        let n = (duration.max(0.0) * HZ).ceil() as usize + 2;
        let mut raw = Vec::with_capacity(n);
        let mut i = 0;
        for k in 0..n {
            let t = k as f64 / HZ;
            while i + 1 < m.len() && m[i + 1].0 <= t {
                i += 1;
            }
            raw.push(match m.get(i + 1) {
                Some(b) if t > m[i].0 => {
                    let a = &m[i];
                    let from = if b.0 - a.0 > REST { b.0 - 1.0 / HZ } else { a.0 };
                    let f = ((t - from) / (b.0 - from).max(1e-6)).clamp(0.0, 1.0);
                    (a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f)
                }
                _ => (m[i].1, m[i].2),
            });
        }
        let sigma = smoothing.clamp(0.0, 1.0) * 0.11 * HZ;
        let smooth = if sigma < 0.3 {
            raw.clone()
        } else {
            // Each take on its own, or the pointer would glide from the end of one to the start of the next.
            let mut all = Vec::with_capacity(n);
            let mut from = 0;
            for to in log.joins.iter().map(|j| ((j * HZ).ceil() as usize).min(n)).chain([n]) {
                if to > from {
                    all.extend(gauss(&raw[from..to], sigma));
                    from = to;
                }
            }
            all
        };

        // Pull the smooth path back onto the real position around each click.
        let hold = 0.05;
        let blend = (smoothing * 0.28).max(0.02);
        let mut pull = vec![0.0f64; n];
        for c in &log.clicks {
            let (a, b) = (c.t - hold, c.up.min(c.t + 3.0) + hold);
            let lo = (((a - blend) * HZ).floor().max(0.0) as usize).min(n);
            let hi = (((b + blend) * HZ).ceil().max(0.0) as usize).min(n);
            for (k, p) in pull.iter_mut().enumerate().take(hi).skip(lo) {
                let t = k as f64 / HZ;
                let d = if t < a { (a - t) / blend } else if t > b { (t - b) / blend } else { 0.0 };
                *p = p.max(smooth_step(1.0 - d));
            }
        }
        let pts = (0..n)
            .map(|k| {
                let w = pull[k];
                ((smooth[k].0 + (raw[k].0 - smooth[k].0) * w) as f32, (smooth[k].1 + (raw[k].1 - smooth[k].1) * w) as f32)
            })
            .collect();

        let mut shapes: Vec<(f64, Shape)> = Vec::new();
        for e in m {
            if shapes.last().is_none_or(|l| l.1 != e.3) {
                shapes.push((e.0, e.3));
            }
        }
        let mut active: Vec<f64> = m
            .windows(2)
            .filter(|w| (w[0].1 - w[1].1).abs() + (w[0].2 - w[1].2).abs() > 1e-5)
            .map(|w| w[1].0)
            .chain(log.clicks.iter().flat_map(|c| [c.t, c.up]))
            .collect();
        active.sort_by(f64::total_cmp);
        let typing = log
            .typing
            .iter()
            .filter(|t| t.end - t.t > 0.4)
            .filter_map(|t| t.at.map(|p| (t.t - 0.4, t.end + 0.3, p.0.clamp(0.0, 1.0), p.1.clamp(0.0, 1.0))))
            .collect();
        Path { pts, shapes, active, typing }
    }

    pub fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }

    pub fn at(&self, t: f64) -> (f64, f64) {
        let Some(last) = self.pts.len().checked_sub(1) else { return (0.5, 0.5) };
        let p = (t * HZ).clamp(0.0, last as f64);
        let a = p as usize;
        let b = (a + 1).min(last);
        let f = (p - a as f64) as f32;
        let (p, q) = (self.pts[a], self.pts[b]);
        ((p.0 + (q.0 - p.0) * f) as f64, (p.1 + (q.1 - p.1) * f) as f64)
    }

    /// Where text is being typed at `t`.
    pub fn typing(&self, t: f64) -> Option<(f64, f64)> {
        self.typing.iter().find(|s| t >= s.0 && t <= s.1).map(|s| (s.2, s.3))
    }

    pub fn shape(&self, t: f64) -> Shape {
        let i = self.shapes.partition_point(|s| s.0 <= t);
        self.shapes.get(i.saturating_sub(1)).map_or(Shape::Arrow, |s| s.1)
    }

    /// 1 while in use, fading to 0 after two seconds of rest.
    pub fn presence(&self, t: f64) -> f64 {
        let i = self.active.partition_point(|&a| a <= t);
        let since = i.checked_sub(1).map_or(f64::MAX, |i| t - self.active[i]);
        let until = self.active.get(i).map_or(f64::MAX, |&a| a - t);
        let fade_out = 1.0 - smooth_step((since - 2.0) / 0.35);
        let fade_in = 1.0 - smooth_step(until / 0.25);
        fade_out.max(fade_in)
    }
}

pub fn smooth_step(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

fn gauss(src: &[(f64, f64)], sigma: f64) -> Vec<(f64, f64)> {
    let r = (sigma * 3.0).ceil() as isize;
    let k: Vec<f64> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f64 = k.iter().sum();
    let last = src.len() as isize - 1;
    (0..=last)
        .map(|i| {
            let (mut x, mut y) = (0.0, 0.0);
            for (j, w) in k.iter().enumerate() {
                let p = src[(i + j as isize - r).clamp(0, last) as usize];
                x += p.0 * w;
                y += p.1 * w;
            }
            (x / sum, y / sum)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::Click;

    fn zigzag() -> Log {
        let mut log = Log::default();
        for i in 0..500 {
            let t = i as f64 * 0.008;
            let j = if i % 2 == 0 { 0.004 } else { -0.004 };
            log.moves.push((t, 0.1 + t * 0.2 + j, 0.5 - j, Shape::Arrow));
        }
        log
    }

    #[test]
    fn smoothing_removes_jitter_without_lag() {
        let log = zigzag();
        let p = Path::new(&log, 4.0, 0.6);
        for i in 50..350 {
            let t = i as f64 * 0.01;
            let (x, _) = p.at(t);
            assert!((x - (0.1 + t * 0.2)).abs() < 0.0015, "at {t}: {x}");
        }
    }

    #[test]
    fn clicks_land_on_the_recorded_point() {
        let mut log = zigzag();
        log.moves.retain(|m| m.0 < 2.0);
        log.moves.push((2.0, 0.9, 0.1, Shape::Hand));
        log.clicks.push(Click { t: 2.05, up: 2.1, x: 0.9, y: 0.1, right: false });
        let p = Path::new(&log, 4.0, 1.0);
        let (x, y) = p.at(2.05);
        assert!((x - 0.9).abs() < 1e-3 && (y - 0.1).abs() < 1e-3);
        assert_eq!(p.shape(2.5), Shape::Hand);
    }

    #[test]
    fn a_resting_pointer_does_not_glide() {
        let mut log = Log::default();
        log.moves.push((0.0, 0.2, 0.2, Shape::Arrow));
        log.moves.push((3.0, 0.8, 0.8, Shape::Arrow));
        let p = Path::new(&log, 4.0, 0.0);
        assert!((p.at(2.9).0 - 0.2).abs() < 1e-6);
        assert!(p.presence(2.6) < 0.01);
        assert!(p.presence(3.1) > 0.99);
    }
}
