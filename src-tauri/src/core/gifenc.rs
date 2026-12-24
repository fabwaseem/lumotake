// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! GIF colour reduction: one palette for the whole clip, ordered dither, and only changed pixels.

pub const CLEAR: u8 = 255;

/// Collects colours from sample frames.
pub struct Histogram(Vec<u32>);

impl Default for Histogram {
    fn default() -> Self {
        Histogram(vec![0; 1 << 15])
    }
}

fn cell(r: u8, g: u8, b: u8) -> usize {
    (r as usize >> 3) << 10 | (g as usize >> 3) << 5 | b as usize >> 3
}

fn level(c: usize, shift: usize) -> u32 {
    let v = (c >> shift & 31) as u32;
    v << 3 | v >> 2
}

impl Histogram {
    pub fn add(&mut self, rgba: &[u8]) {
        for p in rgba.as_chunks::<4>().0 {
            self.0[cell(p[0], p[1], p[2])] += 1;
        }
    }

    /// Median cut to at most 255 colours. The last slot stays free for transparency.
    pub fn palette(&self) -> Palette {
        let cells: Vec<usize> = (0..self.0.len()).filter(|&c| self.0[c] > 0).collect();
        // The square root keeps small interface details from losing to large flat areas.
        let weight = |c: usize| (self.0[c] as f64).sqrt();
        let mut boxes = vec![cells];
        while boxes.len() < 255 {
            let mut pick = None;
            let mut best = 0.0;
            for (i, b) in boxes.iter().enumerate().filter(|b| b.1.len() > 1) {
                let w: f64 = b.iter().map(|&c| weight(c)).sum();
                for shift in [10, 5, 0] {
                    let lo = b.iter().map(|c| c >> shift & 31).min().unwrap_or(0);
                    let hi = b.iter().map(|c| c >> shift & 31).max().unwrap_or(0);
                    let score = (hi - lo) as f64 * w.sqrt();
                    if score > best {
                        best = score;
                        pick = Some((i, shift));
                    }
                }
            }
            let Some((i, shift)) = pick else { break };
            let mut b = boxes.swap_remove(i);
            b.sort_by_key(|c| c >> shift & 31);
            let half: f64 = b.iter().map(|&c| weight(c)).sum::<f64>() / 2.0;
            let mut sum = 0.0;
            let mut cut = b.len() / 2;
            for (k, &c) in b.iter().enumerate() {
                sum += weight(c);
                if sum >= half {
                    cut = (k + 1).min(b.len() - 1);
                    break;
                }
            }
            let tail = b.split_off(cut);
            boxes.push(b);
            boxes.push(tail);
        }
        let mut colors: Vec<[u8; 3]> = boxes
            .iter()
            .filter(|b| !b.is_empty())
            .map(|b| {
                let w: f64 = b.iter().map(|&c| weight(c)).sum();
                [10, 5, 0].map(|s| (b.iter().map(|&c| level(c, s) as f64 * weight(c)).sum::<f64>() / w).round() as u8)
            })
            .collect();
        if colors.is_empty() {
            colors.push([0, 0, 0]);
        }
        Palette::new(colors)
    }
}

pub struct Palette {
    pub colors: Vec<[u8; 3]>,
    lut: Vec<u8>,
}

const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

impl Palette {
    fn new(colors: Vec<[u8; 3]>) -> Palette {
        let lut = (0..1 << 15)
            .map(|c| {
                let (r, g, b) = (level(c, 10) as i32, level(c, 5) as i32, level(c, 0) as i32);
                let dist = |p: &[u8; 3]| {
                    let (dr, dg, db) = (p[0] as i32 - r, p[1] as i32 - g, p[2] as i32 - b);
                    2 * dr * dr + 4 * dg * dg + 3 * db * db
                };
                (0..colors.len()).min_by_key(|&i| dist(&colors[i])).unwrap_or(0) as u8
            })
            .collect();
        Palette { colors, lut }
    }

    /// 256 RGB entries for the file header.
    pub fn bytes(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.colors.iter().flatten().copied().collect();
        v.resize(768, 0);
        v
    }

    pub fn map(&self, rgba: &[u8], width: usize) -> Vec<u8> {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let d = (BAYER[(i / width) & 3][(i % width) & 3] - 7) * 10 / 16;
                let q = |v: u8| (v as i32 + d).clamp(0, 255) as u8;
                self.lut[cell(q(p[0]), q(p[1]), q(p[2]))]
            })
            .collect()
    }
}

#[derive(Debug, PartialEq)]
pub struct Patch {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// The smallest rectangle that turns `prev` into `next`, with unchanged pixels left clear.
pub fn diff(prev: Option<&[u8]>, next: &[u8], width: usize) -> Option<Patch> {
    let height = next.len() / width;
    let Some(prev) = prev else {
        return Some(Patch { x: 0, y: 0, w: width, h: height, px: next.to_vec() });
    };
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for y in 0..height {
        let (a, b) = (&prev[y * width..(y + 1) * width], &next[y * width..(y + 1) * width]);
        if a == b {
            continue;
        }
        let first = (0..width).find(|&x| a[x] != b[x]).unwrap_or(0);
        let last = (0..width).rfind(|&x| a[x] != b[x]).unwrap_or(0);
        (x0, x1) = (x0.min(first), x1.max(last + 1));
        (y0, y1) = (y0.min(y), y + 1);
    }
    if x0 >= x1 {
        return None;
    }
    let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * width + x;
            px.push(if prev[i] == next[i] { CLEAR } else { next[i] });
        }
    }
    Some(Patch { x: x0, y: y0, w: x1 - x0, h: y1 - y0, px })
}

/// GIF delays are whole hundredths, so the error is carried to keep the total length right.
pub fn delay_cs(frame: u64, fps: f64) -> u16 {
    let at = |f: u64| (f as f64 * 100.0 / fps).round() as u64;
    (at(frame + 1) - at(frame)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_colours_survive_exactly_enough() {
        let mut h = Histogram::default();
        let img: Vec<u8> = [[255u8, 255, 255, 255], [16, 16, 16, 255], [200, 40, 30, 255]].concat().repeat(400);
        h.add(&img);
        let p = h.palette();
        assert_eq!(p.colors.len(), 3);
        let m = p.map(&img, 30);
        for (i, px) in m.iter().zip(img.as_chunks::<4>().0) {
            let c = p.colors[*i as usize];
            assert!((0..3).all(|k| (c[k] as i32 - px[k] as i32).abs() <= 8));
        }
    }

    #[test]
    fn palette_never_uses_the_clear_slot() {
        let mut h = Histogram::default();
        let img: Vec<u8> = (0..60_000u32).flat_map(|i| [(i * 7) as u8, (i / 3) as u8, (i / 200) as u8, 255]).collect();
        h.add(&img);
        let p = h.palette();
        assert!(p.colors.len() <= 255 && p.colors.len() > 200);
        assert!(p.map(&img, 200).iter().all(|&i| i != CLEAR));
    }

    #[test]
    fn only_changes_are_stored() {
        let a = vec![1u8; 100];
        assert_eq!(diff(Some(&a), &a, 10), None);
        let mut b = a.clone();
        b[34] = 2;
        b[56] = 3;
        let p = diff(Some(&a), &b, 10).unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (4, 3, 3, 3));
        assert_eq!(p.px, [2, CLEAR, CLEAR, CLEAR, CLEAR, CLEAR, CLEAR, CLEAR, 3]);
    }

    #[test]
    fn delays_add_up() {
        let total: u32 = (0..300).map(|f| delay_cs(f, 30.0) as u32).sum();
        assert_eq!(total, 1000);
    }
}
