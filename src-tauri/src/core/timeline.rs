// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Maps between source time (the recording) and output time (the finished video).
//!
//! `src/lib/timeline.ts` mirrors this file. `fixtures/timeline.json` is checked by both.
use super::model::Clip;

#[derive(Clone, Debug)]
pub struct Seg {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    pub out_start: f64,
    pub out_len: f64,
    ramp: f64,
}

/// Longest source span a speed ramp takes on each side of a clip.
const RAMP: f64 = 0.8;

/// Output time spent covering `x` seconds from the slow edge of a ramp of length `r`.
fn ramp_out(x: f64, r: f64, q: f64) -> f64 {
    if r <= 0.0 { 0.0 } else { x + (q - 1.0) * x * x / (2.0 * r) }
}

fn ramp_src(o: f64, r: f64, q: f64) -> f64 {
    let a = (q - 1.0) / (2.0 * r);
    if a.abs() < 1e-9 { o } else { ((1.0 + 4.0 * a * o).max(0.0).sqrt() - 1.0) / (2.0 * a) }
}

impl Seg {
    fn new(c: &Clip, out_start: f64) -> Seg {
        let len = (c.end - c.start).max(0.0);
        let q = 1.0 / c.speed;
        let ramp = if c.ramp && (c.speed - 1.0).abs() > 1e-6 { RAMP.min(len * 0.3) } else { 0.0 };
        let out_len = 2.0 * ramp_out(ramp, ramp, q) + (len - 2.0 * ramp) * q;
        Seg { start: c.start, end: c.end, speed: c.speed, out_start, out_len, ramp }
    }

    pub fn out_end(&self) -> f64 {
        self.out_start + self.out_len
    }

    /// Source offset for an output offset, both measured from the clip start.
    fn src_offset(&self, o: f64) -> f64 {
        let (r, q, len) = (self.ramp, 1.0 / self.speed, self.end - self.start);
        let o = o.clamp(0.0, self.out_len);
        let ro = ramp_out(r, r, q);
        if o < ro {
            ramp_src(o, r, q)
        } else if o > self.out_len - ro {
            len - ramp_src(self.out_len - o, r, q)
        } else {
            r + (o - ro) / q
        }
    }

    fn out_offset(&self, x: f64) -> f64 {
        let (r, q, len) = (self.ramp, 1.0 / self.speed, self.end - self.start);
        let x = x.clamp(0.0, len);
        if x < r {
            ramp_out(x, r, q)
        } else if x > len - r {
            self.out_len - ramp_out(len - x, r, q)
        } else {
            ramp_out(r, r, q) + (x - r) * q
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub segs: Vec<Seg>,
}

impl Timeline {
    pub fn new(clips: &[Clip]) -> Timeline {
        let mut segs: Vec<Seg> = Vec::with_capacity(clips.len());
        let mut out = 0.0;
        for c in clips {
            let s = Seg::new(c, out);
            out = s.out_end();
            segs.push(s);
        }
        Timeline { segs }
    }

    pub fn duration(&self) -> f64 {
        self.segs.last().map_or(0.0, Seg::out_end)
    }

    pub fn seg_at(&self, out: f64) -> Option<usize> {
        if self.segs.is_empty() {
            return None;
        }
        Some(self.segs.partition_point(|s| s.out_end() <= out).min(self.segs.len() - 1))
    }

    pub fn src_at(&self, out: f64) -> f64 {
        self.seg_at(out).map_or(0.0, |i| {
            let s = &self.segs[i];
            s.start + s.src_offset(out - s.out_start)
        })
    }

    /// Output time for a source time. Times inside a cut land on the cut.
    pub fn out_at(&self, src: f64) -> f64 {
        for s in &self.segs {
            if src < s.start {
                return s.out_start;
            }
            if src <= s.end {
                return s.out_start + s.out_offset(src - s.start);
            }
        }
        self.duration()
    }

    /// True when the source moment survives the edit.
    pub fn keeps(&self, src: f64) -> bool {
        self.segs.iter().any(|s| src >= s.start && src <= s.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(start: f64, end: f64, speed: f64, ramp: bool) -> Clip {
        Clip { id: String::new(), start, end, speed, ramp }
    }

    #[test]
    fn round_trips_and_is_monotonic() {
        let t = Timeline::new(&[clip(1.0, 4.0, 1.0, false), clip(5.0, 15.0, 4.0, true), clip(15.0, 20.0, 0.5, true)]);
        let mut last = -1.0;
        for i in 0..=2000 {
            let o = t.duration() * i as f64 / 2000.0;
            let s = t.src_at(o);
            assert!(s >= last - 1e-9, "source time went backwards at {o}");
            last = s;
            assert!((t.out_at(s) - o).abs() < 1e-6, "{o} -> {s} -> {}", t.out_at(s));
        }
    }

    #[test]
    fn cut_ranges_collapse() {
        let t = Timeline::new(&[clip(0.0, 2.0, 1.0, false), clip(6.0, 8.0, 2.0, false)]);
        assert_eq!(t.duration(), 3.0);
        assert_eq!(t.out_at(4.0), 2.0);
        assert!(!t.keeps(4.0));
        assert_eq!(t.src_at(2.5), 7.0);
    }

    #[test]
    fn empty_timeline_is_safe() {
        let t = Timeline::new(&[]);
        assert_eq!((t.duration(), t.src_at(3.0), t.out_at(3.0)), (0.0, 0.0, 0.0));
    }

    #[test]
    fn matches_shared_fixture() {
        #[derive(serde::Deserialize)]
        struct Case {
            clips: Vec<Clip>,
            duration: f64,
            points: Vec<(f64, f64)>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../../fixtures/timeline.json")).unwrap();
        for c in cases {
            let t = Timeline::new(&c.clips);
            assert!((t.duration() - c.duration).abs() < 1e-6);
            for (o, s) in c.points {
                assert!((t.src_at(o) - s).abs() < 1e-6);
            }
        }
    }
}
