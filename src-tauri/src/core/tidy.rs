// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Finds the time in a recording that nobody wants to watch: pauses, and waiting for something to load.
use super::events::Log;
use super::model::Clip;

/// Loudness and picture changes are looked at this many times a second.
pub const VOICE_HZ: f64 = 50.0;
pub const PICTURE_HZ: f64 = 5.0;

/// A quiet moment shorter than this is a natural breath.
const SHORTEST: f64 = 0.9;
/// Left of every pause, so that cuts do not feel rushed.
const KEEP: f64 = 0.22;
/// How long a sped-up wait may still take.
const WAIT: f64 = 1.2;
const FASTEST: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fix {
    Cut,
    Speed(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub fix: Fix,
}

/// Moments with speech, from the loudness of the microphone in steps of 1 / `VOICE_HZ`.
/// The room's own noise is measured first, so a fan does not count as talking.
pub fn speech(rms: &[f32]) -> Vec<(f64, f64)> {
    if rms.is_empty() {
        return Vec::new();
    }
    let db: Vec<f32> = rms.iter().map(|v| 20.0 * v.max(1e-6).log10()).collect();
    let mut s = db.clone();
    s.sort_by(f32::total_cmp);
    let (floor, loud) = (s[s.len() / 10], s[s.len() * 95 / 100]);
    // Someone who talks without a break has no quiet tenth, so the loud end sets a limit as well.
    let on = (floor + 9.0).min(loud - 12.0).max(-55.0);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (i, v) in db.iter().enumerate() {
        if *v < on {
            continue;
        }
        let t = i as f64 / VOICE_HZ;
        match out.last_mut() {
            Some(l) if t - l.1 < 0.25 => l.1 = t + 1.0 / VOICE_HZ,
            _ => out.push((t, t + 1.0 / VOICE_HZ)),
        }
    }
    // A knock or a mouse click is not a word.
    out.retain(|s| s.1 - s.0 > 0.09);
    // Words fade in and out below the limit.
    out.iter().map(|s| (s.0 - 0.18, s.1 + 0.3)).collect()
}

/// Stretches without speech, clicks or typing.
pub fn quiet(voice: &[(f64, f64)], log: &Log, duration: f64) -> Vec<(f64, f64)> {
    let mut busy = voice.to_vec();
    busy.extend(log.clicks.iter().map(|c| (c.t - 0.75, c.up + 0.75)));
    busy.extend(log.typing.iter().map(|t| (t.t - 0.35, t.end + 0.5)));
    busy.extend(log.keys.iter().map(|k| (k.t - 0.4, k.t + 0.9)));
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut at = 0.0;
    for b in busy {
        if b.0 - at > SHORTEST {
            out.push((at, b.0));
        }
        at = f64::max(at, b.1);
    }
    if duration - at > SHORTEST {
        out.push((at, duration));
    }
    out
}

/// What to do with each quiet stretch. `moving(a, b)` says whether the picture changes in that time.
pub fn plan(quiet: &[(f64, f64)], log: &Log, moving: impl Fn(f64, f64) -> bool) -> Vec<Span> {
    let step = 1.0 / PICTURE_HZ;
    let pointer = |a: f64, b: f64| {
        let i = log.moves.partition_point(|m| m.0 < a).max(1) - 1;
        let j = log.moves.partition_point(|m| m.0 <= b);
        let near = log.moves.get(i..j).unwrap_or_default();
        near.first().is_some_and(|f| near.iter().any(|m| (m.1 - f.1).abs() + (m.2 - f.2).abs() > 0.004))
    };
    let mut out = Vec::new();
    for &(a, b) in quiet {
        // Split into still and moving stretches, ignoring changes shorter than half a second.
        let n = ((b - a) / step).ceil().max(1.0) as usize;
        let live: Vec<bool> = (0..n).map(|i| a + i as f64 * step).map(|t| pointer(t, (t + step).min(b)) || moving(t, (t + step).min(b))).collect();
        let mut runs: Vec<(usize, usize, bool)> = Vec::new();
        for (i, l) in live.iter().enumerate() {
            match runs.last_mut() {
                Some(r) if r.2 == *l => r.1 = i + 1,
                _ => runs.push((i, i + 1, *l)),
            }
        }
        // A moment of stillness inside a wait belongs to the wait.
        let mut joined: Vec<(usize, usize, bool)> = Vec::new();
        for r in runs {
            match joined.last_mut() {
                Some(p) if p.2 == r.2 || (!r.2 && r.1 - r.0 < 3) => p.1 = r.1,
                _ => joined.push(r),
            }
        }
        for (i, j, l) in joined {
            let (s, e) = (a + i as f64 * step, (a + j as f64 * step).min(b));
            if l {
                let speed = ((e - s) / WAIT).min(FASTEST);
                if speed >= 1.3 {
                    out.push(Span { start: s, end: e, fix: Fix::Speed((speed * 4.0).round() / 4.0) });
                }
            } else if e - s > SHORTEST {
                out.push(Span { start: s + KEEP, end: e - KEEP, fix: Fix::Cut });
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Done {
    pub cut: u32,
    pub sped: u32,
}

/// Apply the plan. Clips the user already sped up or slowed down are left alone.
pub fn apply(clips: &[Clip], plan: &[Span]) -> (Vec<Clip>, Done) {
    let mut out: Vec<Clip> = Vec::new();
    let mut done = Done::default();
    for c in clips {
        if (c.speed - 1.0).abs() > 1e-6 {
            out.push(c.clone());
            continue;
        }
        let first = out.len();
        let mut at = c.start;
        let mut add = |start: f64, end: f64, speed: f64| {
            if end - start > 0.02 {
                let n = out.len() - first;
                let id = if n == 0 { c.id.clone() } else { format!("{}-t{n}", c.id) };
                out.push(Clip { id, start, end, speed, ramp: speed > 1.0 });
            }
        };
        for s in plan.iter().filter(|s| s.end > c.start && s.start < c.end) {
            let (a, b) = (s.start.max(c.start), s.end.min(c.end));
            if b - a < 0.3 {
                continue;
            }
            add(at, a, 1.0);
            match s.fix {
                Fix::Cut => done.cut += 1,
                Fix::Speed(v) => {
                    add(a, b, v);
                    done.sped += 1;
                }
            }
            at = b;
        }
        add(at, c.end, 1.0);
    }
    if out.is_empty() { (clips.to_vec(), Done::default()) } else { (out, done) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::{Click, Shape, Typing};
    use crate::core::model::Edit;

    fn click(t: f64) -> Click {
        Click { t, up: t + 0.1, x: 0.5, y: 0.5, right: false }
    }

    fn voice(parts: &[(f64, f64)], secs: f64, noise: f32) -> Vec<f32> {
        (0..(secs * VOICE_HZ) as usize)
            .map(|i| {
                let t = i as f64 / VOICE_HZ;
                let wobble = 1.0 + 0.3 * (i as f32 * 1.7).sin();
                if parts.iter().any(|p| t >= p.0 && t < p.1) { 0.09 * wobble } else { noise * wobble }
            })
            .collect()
    }

    #[test]
    fn speech_is_found_over_a_noisy_fan_and_never_clipped() {
        for noise in [0.0, 0.0005, 0.008] {
            let s = speech(&voice(&[(1.0, 3.0), (3.1, 4.0), (7.0, 9.0)], 12.0, noise));
            assert_eq!(s.len(), 2, "noise {noise}: {s:?}");
            assert!(s[0].0 < 1.0 && s[0].1 > 4.0 && s[1].0 < 7.0 && s[1].1 > 9.0, "{s:?}");
        }
        // Non-stop talking is all speech, silence is none.
        assert!(speech(&voice(&[(0.0, 10.0)], 10.0, 0.0)).iter().map(|s| s.1 - s.0).sum::<f64>() > 9.9);
        assert!(speech(&voice(&[], 10.0, 0.0004)).is_empty());
    }

    #[test]
    fn a_pause_is_cut_and_a_wait_is_sped_up() {
        let log = Log { clicks: vec![click(1.0), click(20.0)], moves: vec![(0.0, 0.5, 0.5, Shape::Arrow)], ..Log::default() };
        // Loading between 5 and 15, nothing at all before and after it.
        let spans = plan(&quiet(&[], &log, 22.0), &log, |a, b| a < 15.0 && b > 5.0);
        assert!(spans.iter().any(|s| s.fix == Fix::Cut && s.start < 2.5 && s.end > 4.0), "{spans:?}");
        assert!(spans.iter().any(|s| matches!(s.fix, Fix::Speed(v) if v >= 7.0) && s.start > 4.0 && s.end < 16.0), "{spans:?}");
        let (clips, done) = apply(&Edit::whole(22.0).clips, &spans);
        let len = crate::core::timeline::Timeline::new(&clips).duration();
        assert!(len < 9.0, "{len} {clips:?}");
        // Before the wait, after it, and after the last click.
        assert_eq!((done.cut, done.sped), (3, 1));
        assert!(clips.windows(2).all(|w| w[0].end <= w[1].start + 1e-9));
    }

    #[test]
    fn nothing_that_matters_is_touched() {
        let log = Log {
            clicks: vec![click(3.0), click(9.0)],
            typing: vec![Typing { t: 10.0, end: 14.0, at: None }],
            moves: vec![(0.0, 0.5, 0.5, Shape::Arrow)],
            ..Log::default()
        };
        let talk = [(4.0, 6.5), (16.0, 19.0)];
        let spans = plan(&quiet(&talk, &log, 20.0), &log, |_, _| false);
        let hit = |a: f64, b: f64| spans.iter().any(|s| s.start < b && s.end > a);
        assert!(!hit(2.4, 3.6) && !hit(4.0, 6.5) && !hit(8.4, 9.6) && !hit(10.0, 14.0) && !hit(16.0, 19.0), "{spans:?}");
        assert!(hit(0.5, 2.0));
    }

    #[test]
    fn clips_with_their_own_speed_are_left_alone_and_a_dead_recording_survives() {
        let mut e = Edit::whole(20.0);
        e.clips[0].speed = 2.0;
        let all = [Span { start: 0.0, end: 20.0, fix: Fix::Cut }];
        assert_eq!(apply(&e.clips, &all).0, e.clips);
        e.clips[0].speed = 1.0;
        assert_eq!(apply(&e.clips, &all).0, e.clips, "never an empty video");
    }
}
