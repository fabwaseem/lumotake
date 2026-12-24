// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! One recording clock for video, audio, pointer and keys.
//!
//! Every stream stamps its data with the Windows performance counter in 100 ns units.
//! The clock turns that into seconds since the start with paused time removed.

#[derive(Clone, Debug)]
pub struct RecClock {
    start: i64,
    /// Closed pauses as (from, to) in counter time.
    pauses: Vec<(i64, i64)>,
    open: Option<i64>,
}

impl RecClock {
    pub fn new(start: i64) -> Self {
        RecClock { start, pauses: Vec::new(), open: None }
    }

    pub fn pause(&mut self, at: i64) {
        if self.open.is_none() {
            self.open = Some(at);
        }
    }

    pub fn resume(&mut self, at: i64) {
        if let Some(from) = self.open.take() {
            self.pauses.push((from, at.max(from)));
        }
    }

    pub fn paused(&self) -> bool {
        self.open.is_some()
    }

    /// Seconds of recorded time, or `None` before the start or inside a pause.
    pub fn at(&self, qpc: i64) -> Option<f64> {
        if qpc < self.start || self.open.is_some_and(|o| qpc >= o) {
            return None;
        }
        let mut skipped = 0;
        for &(a, b) in &self.pauses {
            if qpc >= b {
                skipped += b - a;
            } else if qpc >= a {
                return None;
            }
        }
        Some((qpc - self.start - skipped) as f64 / 1e7)
    }

    /// Like `at`, but clamps to the nearest recorded moment.
    pub fn elapsed(&self, qpc: i64) -> f64 {
        let end = self.open.map_or(qpc, |o| qpc.min(o));
        let skipped: i64 = self.pauses.iter().map(|&(a, b)| (end.min(b) - a).max(0)).sum();
        ((end - self.start - skipped) as f64 / 1e7).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_are_removed() {
        let mut c = RecClock::new(100_000_000);
        assert_eq!(c.at(99_999_999), None);
        c.pause(120_000_000);
        assert_eq!(c.at(130_000_000), None);
        assert_eq!(c.elapsed(130_000_000), 2.0);
        c.resume(150_000_000);
        assert_eq!(c.at(130_000_000), None);
        assert_eq!(c.at(160_000_000), Some(3.0));
        assert_eq!(c.at(110_000_000), Some(1.0));
        assert_eq!(c.elapsed(160_000_000), 3.0);
    }
}
