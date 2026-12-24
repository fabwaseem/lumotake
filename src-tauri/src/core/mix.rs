// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Builds the finished soundtrack from the edit. Preview and export both call `Mixer::render`.
use super::align::RATE;
use super::model::AudioMix;
use super::timeline::Timeline;
use super::wav::Pcm;

const R: f64 = RATE as f64;
/// Overlap-add hop and window for speed changes that keep the pitch.
const HOP: usize = 960;
const WIN: usize = HOP * 2;
const SEARCH: i64 = 480;
/// Fade at a cut so the join does not click.
const FADE: f64 = 0.004;

struct Grain {
    seg: usize,
    /// Next grain to synthesise.
    k: u64,
    src: i64,
    tail: Vec<f32>,
    ready: Vec<f32>,
}

pub struct Mixer {
    tl: Timeline,
    tracks: Vec<(Box<dyn Pcm>, f32)>,
    mute_fast: bool,
    grain: Option<Grain>,
    tmp: Vec<f32>,
}

impl Mixer {
    pub fn new(tl: Timeline, mix: &AudioMix, mic: Option<Box<dyn Pcm>>, system: Option<Box<dyn Pcm>>) -> Mixer {
        let mut tracks = Vec::new();
        for (t, gain, muted) in [(mic, mix.mic, mix.mic_muted), (system, mix.system, mix.system_muted)] {
            if let Some(t) = t.filter(|_| !muted && gain > 0.0) {
                tracks.push((t, gain as f32));
            }
        }
        Mixer { tl, tracks, mute_fast: mix.mute_fast, grain: None, tmp: Vec::new() }
    }

    pub fn frames(&self) -> u64 {
        (self.tl.duration() * R).round() as u64
    }

    pub fn is_silent(&self) -> bool {
        self.tracks.is_empty()
    }

    fn source(&mut self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        self.tmp.resize(out.len(), 0.0);
        for (t, g) in &mut self.tracks {
            t.read(start, &mut self.tmp);
            for (o, s) in out.iter_mut().zip(&self.tmp) {
                *o += s * *g;
            }
        }
    }

    /// Interleaved stereo starting at output frame `start`.
    pub fn render(&mut self, start: u64, out: &mut [f32]) {
        out.fill(0.0);
        if self.tracks.is_empty() {
            return;
        }
        let total = out.len() / 2;
        let mut done = 0;
        while done < total {
            let pos = start + done as u64;
            // Aim for the middle of the sample so rounding never picks the previous clip.
            let t = (pos as f64 + 0.5) / R;
            if t >= self.tl.duration() {
                break;
            }
            let Some(i) = self.tl.seg_at(t) else { break };
            let seg_start = (self.tl.segs[i].out_start * R).round() as u64;
            let seg_end = (self.tl.segs[i].out_end() * R).round() as u64;
            let n = (seg_end.max(pos + 1) - pos).min((total - done) as u64) as usize;
            let off = pos.saturating_sub(seg_start);
            let speed = self.tl.segs[i].speed;
            let mut part = vec![0f32; n * 2];
            if (speed - 1.0).abs() < 1e-6 {
                let src = (self.tl.segs[i].start * R).round() as i64 + off as i64;
                self.source(src, &mut part);
            } else if !self.mute_fast {
                self.stretched(i, off, &mut part);
            }
            self.fade(i, off, seg_end - seg_start, &mut part);
            out[done * 2..(done + n) * 2].copy_from_slice(&part);
            done += n;
        }
        for s in out {
            *s = limit(*s);
        }
    }

    fn fade(&self, i: usize, off: u64, len: u64, part: &mut [f32]) {
        let segs = &self.tl.segs;
        let joined = |a: usize, b: usize| {
            (segs[a].end - segs[b].start).abs() < 1e-6 && segs[a].speed == 1.0 && segs[b].speed == 1.0
        };
        let head = i > 0 && !joined(i - 1, i);
        let tail = i + 1 < segs.len() && !joined(i, i + 1);
        let f = (FADE * R) as u64;
        for (k, s) in part.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let p = off + k as u64;
            let mut g = 1.0f32;
            if head && p < f {
                g = p as f32 / f as f32;
            }
            if tail && p + f > len {
                g = g.min(len.saturating_sub(p) as f32 / f as f32);
            }
            s[0] *= g;
            s[1] *= g;
        }
    }

    fn stretched(&mut self, seg: usize, off: u64, out: &mut [f32]) {
        let need = off / HOP as u64;
        // Continue the running grains when playback is continuous, otherwise restart nearby.
        let mut g = match self.grain.take() {
            Some(g) if g.seg == seg && g.k == need + 1 => g,
            _ => {
                let k = need.saturating_sub(1);
                let mut g = Grain { seg, k, src: self.ideal(seg, k), tail: vec![0.0; HOP * 2], ready: vec![0.0; HOP * 2] };
                self.next_grain(&mut g, true);
                while g.k <= need {
                    self.next_grain(&mut g, false);
                }
                g
            }
        };
        let mut at = (off % HOP as u64) as usize;
        let mut done = 0;
        let n = out.len() / 2;
        while done < n {
            if at == HOP {
                self.next_grain(&mut g, false);
                at = 0;
            }
            let m = (HOP - at).min(n - done);
            out[done * 2..(done + m) * 2].copy_from_slice(&g.ready[at * 2..(at + m) * 2]);
            done += m;
            at += m;
        }
        self.grain = Some(g);
        if at == HOP && let Some(mut g) = self.grain.take() {
            self.next_grain(&mut g, false);
            self.grain = Some(g);
        }
    }

    fn ideal(&self, seg: usize, k: u64) -> i64 {
        let s = &self.tl.segs[seg];
        let o = (s.out_start + k as f64 * HOP as f64 / R).min(s.out_end() - 1e-9);
        (self.tl.src_at(o) * R).round() as i64
    }

    fn next_grain(&mut self, g: &mut Grain, first: bool) {
        let ideal = self.ideal(g.seg, g.k);
        let mut src = ideal;
        if !first {
            // Pick the start that best continues the waveform already playing.
            let mut want = vec![0f32; HOP * 2];
            self.source(g.src + HOP as i64, &mut want);
            let mut area = vec![0f32; (HOP + SEARCH as usize * 2) * 2];
            self.source(ideal - SEARCH, &mut area);
            let mut best = f32::MIN;
            for d in (0..=SEARCH as usize * 2).step_by(6) {
                let (mut dot, mut pow) = (0f32, 1e-6f32);
                for j in (0..HOP).step_by(6) {
                    let a = want[j * 2] + want[j * 2 + 1];
                    let b = area[(d + j) * 2] + area[(d + j) * 2 + 1];
                    dot += a * b;
                    pow += b * b;
                }
                let score = dot / pow.sqrt() - (d as f32 - SEARCH as f32).abs() * 1e-7;
                if score > best {
                    best = score;
                    src = ideal - SEARCH + d as i64;
                }
            }
        }
        let mut w = vec![0f32; WIN * 2];
        self.source(src, &mut w);
        for i in 0..HOP {
            let up = 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / HOP as f32).cos();
            let up = if first { 1.0 } else { up };
            for c in 0..2 {
                g.ready[i * 2 + c] = g.tail[i * 2 + c] + w[i * 2 + c] * up;
                let down = 0.5 + 0.5 * (std::f32::consts::PI * i as f32 / HOP as f32).cos();
                g.tail[i * 2 + c] = w[(HOP + i) * 2 + c] * down;
            }
        }
        g.src = src;
        g.k += 1;
    }
}

/// Transparent below -1.4 dB, then bends smoothly towards full scale.
fn limit(x: f32) -> f32 {
    const T: f32 = 0.85;
    let a = x.abs();
    if a <= T { x } else { x.signum() * (T + (1.0 - T) * ((a - T) / (1.0 - T)).tanh()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::Clip;

    /// A 440 Hz tone with a spike each second.
    struct Tone(u64, bool);
    impl Pcm for Tone {
        fn frames(&self) -> u64 {
            self.0
        }
        fn read(&mut self, start: i64, out: &mut [f32]) {
            for (i, f) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let p = start + i as i64;
                let v = if p < 0 || p >= self.0 as i64 {
                    0.0
                } else if self.1 {
                    (p as f64 * 440.0 * std::f64::consts::TAU / R).sin() as f32 * 0.5
                } else if p % RATE as i64 == 0 {
                    0.8
                } else {
                    0.0
                };
                *f = [v, v];
            }
        }
    }

    fn clip(start: f64, end: f64, speed: f64, ramp: bool) -> Clip {
        Clip { id: String::new(), start, end, speed, ramp }
    }

    fn mixer(clips: &[Clip], tone: bool) -> Mixer {
        let mix = AudioMix { mic: 1.0, ..AudioMix::default() };
        Mixer::new(Timeline::new(clips), &mix, Some(Box::new(Tone(20 * RATE as u64, tone))), None)
    }

    fn all(m: &mut Mixer, chunk: usize) -> Vec<f32> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos < m.frames() {
            let mut b = vec![0f32; chunk * 2];
            m.render(pos, &mut b);
            out.extend(b.iter().step_by(2));
            pos += chunk as u64;
        }
        out
    }

    #[test]
    fn cuts_place_sound_on_the_exact_sample() {
        let mut m = mixer(&[clip(0.5, 2.5, 1.0, false), clip(6.5, 9.0, 1.0, false)], false);
        let a = all(&mut m, 777);
        let hits: Vec<usize> = a.iter().enumerate().filter(|s| *s.1 > 0.5).map(|s| s.0).collect();
        assert_eq!(hits, [24_000, 72_000, 120_000, 168_000]);
    }

    #[test]
    fn speed_keeps_pitch_and_level() {
        for (speed, ramp) in [(2.0, false), (4.0, true), (0.5, false)] {
            let mut m = mixer(&[clip(0.0, 12.0, speed, ramp)], true);
            let a = all(&mut m, 4096);
            let mid = &a[a.len() / 2 - 24_000..a.len() / 2 + 24_000];
            let cross = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((430..=450).contains(&cross), "speed {speed}: {cross} Hz");
            let peak = mid.iter().fold(0f32, |p, s| p.max(s.abs()));
            assert!((0.4..0.6).contains(&peak), "speed {speed}: peak {peak}");
        }
    }

    #[test]
    fn chunk_size_does_not_change_the_result() {
        let clips = [clip(0.0, 3.0, 1.0, false), clip(3.0, 9.0, 3.0, true)];
        let a = all(&mut mixer(&clips, true), 480);
        let b = all(&mut mixer(&clips, true), 5000);
        assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-4));
    }

    #[test]
    fn the_limiter_never_clips() {
        assert_eq!(limit(0.5), 0.5);
        assert!(limit(9.0) <= 1.0 && limit(-9.0) >= -1.0);
    }
}
