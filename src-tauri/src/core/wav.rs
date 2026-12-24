// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! A stereo 16-bit WAV that can be read back even if the app died while writing it.
use super::align::RATE;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

const HEADER: u64 = 44;

pub struct WavWriter {
    out: BufWriter<File>,
    frames: u64,
    since_flush: u32,
}

fn header(frames: u64) -> [u8; HEADER as usize] {
    let data = (frames * 4).min(u32::MAX as u64 - 36) as u32;
    let mut h = [0u8; HEADER as usize];
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

impl WavWriter {
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(&header(0))?;
        Ok(WavWriter { out, frames: 0, since_flush: 0 })
    }

    pub fn write(&mut self, stereo: &[f32]) -> io::Result<()> {
        let mut buf = Vec::with_capacity(stereo.len() * 2);
        for s in stereo {
            buf.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        self.out.write_all(&buf)?;
        self.advance((stereo.len() / 2) as u64)
    }

    pub fn silence(&mut self, frames: u64) -> io::Result<()> {
        io::copy(&mut io::repeat(0).take(frames * 4), &mut self.out)?;
        self.advance(frames)
    }

    fn advance(&mut self, frames: u64) -> io::Result<()> {
        self.frames += frames;
        self.since_flush = self.since_flush.saturating_add(frames.min(u32::MAX as u64) as u32);
        if self.since_flush > RATE / 2 {
            self.since_flush = 0;
            self.out.flush()?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<u64> {
        self.out.flush()?;
        let mut f = self.out.into_inner().map_err(|e| e.into_error())?;
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&header(self.frames))?;
        f.sync_all()?;
        Ok(self.frames)
    }
}

/// Random access to stereo 48 kHz audio.
pub trait Pcm: Send {
    fn frames(&self) -> u64;
    /// Fill `out` with interleaved stereo from `start`. Anything outside the file is silence.
    fn read(&mut self, start: i64, out: &mut [f32]);
}

pub struct WavReader {
    file: File,
    frames: u64,
    buf: Vec<u8>,
}

impl WavReader {
    /// Length comes from the file size, so an unfinished header does not matter.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut tag = [0u8; 4];
        file.read_exact(&mut tag)?;
        if &tag != b"RIFF" {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a WAV file"));
        }
        let frames = file.metadata()?.len().saturating_sub(HEADER) / 4;
        Ok(WavReader { file, frames, buf: Vec::new() })
    }
}

/// Loudest sample in each of `buckets` equal slices, 0 to 255.
pub fn peaks(src: &mut dyn Pcm, buckets: usize) -> Vec<u8> {
    let mut out = vec![0u8; buckets];
    let frames = src.frames();
    if buckets == 0 || frames == 0 {
        return out;
    }
    let mut block = vec![0f32; 2 * 65_536];
    let mut pos = 0u64;
    while pos < frames {
        src.read(pos as i64, &mut block);
        let n = (frames - pos).min(65_536) as usize;
        for i in 0..n {
            let b = ((pos + i as u64) * buckets as u64 / frames) as usize;
            let v = (block[i * 2].abs().max(block[i * 2 + 1].abs()).min(1.0) * 255.0) as u8;
            out[b] = out[b].max(v);
        }
        pos += n as u64;
    }
    out
}

/// The sound of several takes as one track. A take without this track is silent.
pub struct Joined {
    /// Start in the recording, start in the file and length, all in frames.
    pub parts: Vec<(i64, i64, i64, Option<WavReader>)>,
}

impl Pcm for Joined {
    fn frames(&self) -> u64 {
        self.parts.last().map_or(0, |p| (p.0 + p.2) as u64)
    }

    fn read(&mut self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        let end = start + (out.len() / 2) as i64;
        for (at, from, len, file) in &mut self.parts {
            let (a, b) = (start.max(*at), end.min(*at + *len));
            if let Some(f) = file.as_mut().filter(|_| b > a) {
                f.read(a - *at + *from, &mut out[((a - start) * 2) as usize..((b - start) * 2) as usize]);
            }
        }
    }
}

impl Pcm for WavReader {
    fn frames(&self) -> u64 {
        self.frames
    }

    fn read(&mut self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        let n = (out.len() / 2) as i64;
        let a = start.max(0);
        let b = (start + n).min(self.frames as i64);
        if b <= a {
            return;
        }
        self.buf.resize(((b - a) * 4) as usize, 0);
        let ok = self.file.seek(SeekFrom::Start(HEADER + a as u64 * 4)).and_then(|_| self.file.read_exact(&mut self.buf));
        if ok.is_err() {
            return;
        }
        let off = ((a - start) * 2) as usize;
        for (o, s) in out[off..].iter_mut().zip(self.buf.as_chunks::<2>().0) {
            *o = i16::from_le_bytes(*s) as f32 / 32768.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_file_is_readable() {
        let dir = std::env::temp_dir().join(format!("lumotake-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.wav");
        let mut w = WavWriter::create(&p).unwrap();
        w.silence(100).unwrap();
        w.write(&[0.5, -0.5].repeat(48_000)).unwrap();
        // No finish(): this is what a crash leaves behind.
        std::mem::forget(w);
        let mut r = WavReader::open(&p).unwrap();
        assert!(r.frames() >= 40_000);
        let mut b = [9.0f32; 8];
        r.read(98, &mut b);
        assert_eq!(b[..4], [0.0; 4]);
        assert!((b[4] - 0.5).abs() < 1e-3 && (b[5] + 0.5).abs() < 1e-3);
        r.read(-3, &mut b);
        assert_eq!(b, [0.0; 8]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn takes_play_one_after_the_other() {
        let dir = std::env::temp_dir().join(format!("lumotake-join-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, v: f32| {
            let p = dir.join(name);
            let mut w = WavWriter::create(&p).unwrap();
            w.write(&vec![v; 200]).unwrap();
            w.finish().unwrap();
            WavReader::open(&p).ok()
        };
        let mut j = Joined { parts: vec![(0, 0, 50, make("a.wav", 0.25)), (50, 0, 20, None), (70, 10, 30, make("b.wav", 0.5))] };
        assert_eq!(j.frames(), 100);
        let mut b = [9.0f32; 240];
        j.read(-10, &mut b);
        let at = |i: i64| (b[((i + 10) * 2) as usize] * 100.0).round() / 100.0;
        assert_eq!([at(-1), at(0), at(49), at(50), at(69), at(70), at(99), at(100)], [0.0, 0.25, 0.25, 0.0, 0.0, 0.5, 0.5, 0.0]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
