// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Keeps an audio file locked to the recording clock.
//!
//! Sound cards run on their own crystal, and loopback capture sends nothing while the PC is
//! silent. Each packet carries the time it was captured, so the writer can fill gaps with
//! silence and stretch packets by a tiny amount to cancel drift.

pub const RATE: u32 = 48_000;

/// A jump larger than this is a gap or a repeat, not drift.
const JUMP: f64 = 0.040;
/// Most a packet may be stretched. 0.4% is not audible.
const MAX_STRETCH: f64 = 0.004;

#[derive(Default)]
pub struct Aligner {
    written: u64,
    error: f64,
    started: bool,
}

pub struct Fix {
    /// Frames of silence to write first.
    pub silence: usize,
    /// Frames to drop from the front of the packet.
    pub skip: usize,
    /// Frames the rest of the packet should become.
    pub len: usize,
}

impl Aligner {
    pub fn written(&self) -> u64 {
        self.written
    }

    /// `t` is the recording time of the first frame in a packet of `n` frames.
    pub fn place(&mut self, t: f64, n: usize) -> Fix {
        let want = t * RATE as f64;
        let err = want - self.written as f64;
        let jump = JUMP * RATE as f64;
        let mut fix = Fix { silence: 0, skip: 0, len: n };
        if !self.started || err.abs() > jump {
            self.started = true;
            self.error = 0.0;
            if err > 0.0 {
                fix.silence = err.round() as usize;
            } else {
                fix.skip = (-err).round().min(n as f64) as usize;
                fix.len = n - fix.skip;
            }
        } else {
            // Packet timestamps jitter, so only the smoothed error is corrected.
            self.error += (err - self.error) * 0.05;
            let limit = (n as f64 * MAX_STRETCH).max(1.0);
            let step = (self.error * 0.1).clamp(-limit, limit).trunc();
            fix.len = (n as f64 + step).max(1.0) as usize;
        }
        self.written += (fix.silence + fix.len) as u64;
        fix
    }
}

/// Linear resample of interleaved stereo to exactly `len` frames.
pub fn stretch(input: &[f32], len: usize, out: &mut Vec<f32>) {
    let n = input.len() / 2;
    if n == 0 || len == 0 {
        return;
    }
    if n == len {
        out.extend_from_slice(input);
        return;
    }
    let step = n as f64 / len as f64;
    for i in 0..len {
        let p = i as f64 * step;
        let a = (p as usize).min(n - 1);
        let b = (a + 1).min(n - 1);
        let f = (p - a as f64) as f32;
        for ch in 0..2 {
            out.push(input[a * 2 + ch] * (1.0 - f) + input[b * 2 + ch] * f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two hours of 10 ms packets from a clock that is wrong by `ppm`.
    fn worst_error(ppm: f64, jitter: f64) -> f64 {
        let mut a = Aligner::default();
        let real = 0.01 * (1.0 - ppm / 1e6);
        let mut worst: f64 = 0.0;
        for i in 0..720_000u64 {
            let noise = if i % 2 == 0 { jitter } else { -jitter };
            let t = 0.02 + i as f64 * real;
            a.place(t + noise, 480);
            if i > 1000 {
                worst = worst.max((a.written() as f64 / RATE as f64 - (t + real)).abs());
            }
        }
        worst
    }

    #[test]
    fn two_hours_of_drift_stay_in_sync() {
        for ppm in [-200.0, -40.0, 0.0, 40.0, 200.0] {
            let e = worst_error(ppm, 0.001);
            assert!(e < 0.006, "{ppm} ppm drifted {:.1} ms", e * 1000.0);
        }
    }

    #[test]
    fn gaps_become_silence() {
        let mut a = Aligner::default();
        assert_eq!(a.place(0.5, 480).silence, 24_000);
        let f = a.place(2.0, 480);
        assert_eq!(f.silence, 96_000 - 24_480);
        assert_eq!(a.written(), 96_480);
    }

    #[test]
    fn repeats_are_dropped() {
        let mut a = Aligner::default();
        a.place(0.0, 4800);
        let f = a.place(0.05, 4800);
        assert_eq!((f.skip, f.len), (2400, 2400));
    }
}
