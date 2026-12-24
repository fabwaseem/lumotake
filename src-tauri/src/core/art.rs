// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Draws the pointer, and key badges as bitmaps the GPU can place.
use super::events::Shape;
use std::sync::LazyLock;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied RGBA.
    pub px: Vec<u8>,
}

/// Pointer images are drawn on a 32 unit square, the size Windows uses at 100% scaling.
const BOX: f32 = 32.0;
const CURSOR_PX: u32 = 384;

struct Glyph {
    outline: &'static str,
    detail: &'static str,
    hot: (f32, f32),
}

fn glyph(shape: Shape) -> Glyph {
    let g = |outline, detail, hot| Glyph { outline, detail, hot };
    match shape {
        Shape::Arrow | Shape::Hidden => g(
            "M8 5 L8 23.4 L12.3 19.4 L15.1 26 L18.3 24.6 L15.5 18.2 L21.4 18.2 Z",
            "",
            (8.0, 5.0),
        ),
        Shape::Hand => g(
            "M12.2 6 C12.2 3.6 15.8 3.6 15.8 6 L15.8 12.6 C16.2 11.2 19 11.3 19.1 13.2 C19.8 12.2 22.2 12.5 22.3 14.3 \
             C23.2 13.6 25.2 14.1 25.2 16 L25.2 20.6 C25.2 25 22.6 27.6 18.6 27.6 L17 27.6 C14.2 27.6 12.6 26.4 11.2 24.2 \
             L7.4 18.4 C6.2 16.4 8.8 14.8 10.2 16.4 L12.2 18.6 Z",
            "M15.8 12.8 L15.8 17.2 M19.1 13.6 L19.1 17.4 M22.3 14.8 L22.3 17.8",
            (14.0, 4.4),
        ),
        Shape::Text => g(
            "M11.6 6 L14.6 6 L16 7.2 L17.4 6 L20.4 6 L20.4 8 L18 8 L17.1 9 L17.1 23 L18 24 L20.4 24 L20.4 26 L17.4 26 \
             L16 24.8 L14.6 26 L11.6 26 L11.6 24 L14 24 L14.9 23 L14.9 9 L14 8 L11.6 8 Z",
            "",
            (16.0, 16.0),
        ),
        Shape::Cross => g(
            "M15 5 L17 5 L17 15 L27 15 L27 17 L17 17 L17 27 L15 27 L15 17 L5 17 L5 15 L15 15 Z",
            "",
            (16.0, 16.0),
        ),
        Shape::SizeWe | Shape::SizeNs | Shape::SizeNwse | Shape::SizeNesw => g(
            "M4 16 L10 10 L10 14.6 L22 14.6 L22 10 L28 16 L22 22 L22 17.4 L10 17.4 L10 22 Z",
            "",
            (16.0, 16.0),
        ),
        Shape::Move => g(
            "M16 3 L20.4 7.6 L17.3 7.6 L17.3 14.7 L24.4 14.7 L24.4 11.6 L29 16 L24.4 20.4 L24.4 17.3 L17.3 17.3 \
             L17.3 24.4 L20.4 24.4 L16 29 L11.6 24.4 L14.7 24.4 L14.7 17.3 L7.6 17.3 L7.6 20.4 L3 16 L7.6 11.6 \
             L7.6 14.7 L14.7 14.7 L14.7 7.6 L11.6 7.6 Z",
            "",
            (16.0, 16.0),
        ),
        Shape::No => g("M16 6 C29.4 6 29.4 26 16 26 C2.6 26 2.6 6 16 6 Z", "M9.4 9.4 L22.6 22.6", (16.0, 16.0)),
    }
}

/// Reads the small part of SVG path syntax used above: absolute M, L, C and Z.
fn parse(d: &str) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut it = d.split_whitespace().peekable();
    fn split(tok: &str) -> (Option<char>, Option<f32>) {
        match tok.chars().next() {
            Some(c) if c.is_ascii_alphabetic() => (Some(c), tok[1..].parse().ok()),
            _ => (None, tok.parse().ok()),
        }
    }
    let mut cmd = 'M';
    while let Some(tok) = it.next() {
        let (c, first) = split(tok);
        cmd = c.unwrap_or(cmd);
        if cmd == 'Z' {
            pb.close();
            continue;
        }
        let need = if cmd == 'C' { 6 } else { 2 };
        let mut n = [first?, 0.0, 0.0, 0.0, 0.0, 0.0];
        for v in n.iter_mut().take(need).skip(1) {
            *v = it.next()?.parse().ok()?;
        }
        match cmd {
            'M' => pb.move_to(n[0], n[1]),
            'L' => pb.line_to(n[0], n[1]),
            _ => pb.cubic_to(n[0], n[1], n[2], n[3], n[4], n[5]),
        }
    }
    pb.finish()
}

pub fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

fn grey(v: u8, a: u8) -> Paint<'static> {
    paint(Color::from_rgba8(v, v, v, a))
}

/// The pointer image and its hotspot as fractions of the image.
pub fn cursor(shape: Shape) -> (Bitmap, (f64, f64)) {
    let g = glyph(shape);
    let s = CURSOR_PX as f32 / BOX;
    let turn = match shape {
        Shape::SizeNs => 90.0,
        Shape::SizeNwse => 45.0,
        Shape::SizeNesw => -45.0,
        _ => 0.0,
    };
    let tf = Transform::from_rotate_at(turn, 16.0, 16.0).post_scale(s, s);
    let hot = ((g.hot.0 / BOX) as f64, (g.hot.1 / BOX) as f64);
    let blank = || Bitmap { w: CURSOR_PX, h: CURSOR_PX, px: vec![0; (CURSOR_PX * CURSOR_PX * 4) as usize] };
    let (Some(mut pm), Some(mut shade), Some(path)) =
        (Pixmap::new(CURSOR_PX, CURSOR_PX), Pixmap::new(CURSOR_PX, CURSOR_PX), parse(g.outline))
    else {
        return (blank(), hot);
    };
    let edge = |w: f32| Stroke { width: w, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Stroke::default() };
    let drop = tf.post_translate(0.0, 0.9 * s);
    shade.fill_path(&path, &grey(0, 110), FillRule::Winding, drop, None);
    shade.stroke_path(&path, &grey(0, 110), &edge(1.6), drop, None);
    for _ in 0..3 {
        blur(shade.data_mut(), CURSOR_PX as usize, (0.75 * s) as usize);
    }
    pm.data_mut().copy_from_slice(shade.data());
    let detail = parse(g.detail);
    if shape == Shape::No {
        for (c, w) in [(18, 5.0), (250, 2.6)] {
            pm.stroke_path(&path, &grey(c, 255), &edge(w), tf, None);
            if let Some(d) = &detail {
                pm.stroke_path(d, &grey(c, 255), &edge(w), tf, None);
            }
        }
    } else {
        pm.stroke_path(&path, &grey(18, 255), &edge(2.2), tf, None);
        pm.fill_path(&path, &grey(252, 255), FillRule::Winding, tf, None);
        if let Some(d) = &detail {
            pm.stroke_path(d, &grey(18, 255), &edge(1.0), tf, None);
        }
    }
    (Bitmap { w: CURSOR_PX, h: CURSOR_PX, px: pm.take() }, hot)
}

/// Separable box blur on premultiplied RGBA.
fn blur(px: &mut [u8], w: usize, r: usize) {
    let h = px.len() / 4 / w;
    let mut line = vec![0u32; w.max(h) * 4];
    let mut pass = |n: usize, at: &dyn Fn(usize) -> usize, px: &mut [u8]| {
        for i in 0..n {
            for c in 0..4 {
                line[i * 4 + c] = px[at(i) + c] as u32;
            }
        }
        let mut sum = [0u32; 4];
        for i in 0..n + r {
            for c in 0..4 {
                if i < n {
                    sum[c] += line[i * 4 + c];
                }
                if i > 2 * r {
                    sum[c] -= line[(i - 2 * r - 1) * 4 + c];
                }
                if i >= r {
                    px[at(i - r) + c] = (sum[c] / (2 * r as u32 + 1)) as u8;
                }
            }
        }
    };
    for y in 0..h {
        pass(w, &|x| (y * w + x) * 4, px);
    }
    for x in 0..w {
        pass(h, &|y| (y * w + x) * 4, px);
    }
}

static FONT: LazyLock<Option<fontdue::Font>> = LazyLock::new(|| {
    let bytes: &[u8] = include_bytes!("../../assets/hanken-grotesk/HankenGrotesk-SemiBold.ttf");
    fontdue::Font::from_bytes(bytes, fontdue::FontSettings { scale: 80.0, ..Default::default() }).ok()
});

pub fn measure(text: &str, px: f32) -> f32 {
    FONT.as_ref().map_or(0.0, |f| text.chars().map(|c| f.metrics(c, px).advance_width).sum())
}

/// Draws text with its baseline at `y`.
pub fn text(pm: &mut Pixmap, s: &str, mut x: f32, y: f32, px: f32, rgb: [f32; 3], alpha: f32) {
    let Some(font) = FONT.as_ref() else { return };
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    for c in s.chars() {
        let (m, cov) = font.rasterize(c, px);
        let left = (x + m.xmin as f32).round() as i32;
        let top = (y - m.ymin as f32 - m.height as f32).round() as i32;
        for (i, &a) in cov.iter().enumerate() {
            let (dx, dy) = (left + (i % m.width) as i32, top + (i / m.width) as i32);
            if a == 0 || dx < 0 || dy < 0 || dx >= w || dy >= h {
                continue;
            }
            let k = ((dy * w + dx) * 4) as usize;
            let a = a as f32 / 255.0 * alpha;
            let d = &mut pm.data_mut()[k..k + 4];
            for (c, v) in d.iter_mut().enumerate() {
                let ink = rgb.get(c).map_or(255.0, |v| v * 255.0);
                *v = (ink * a + *v as f32 * (1.0 - a)).round() as u8;
            }
        }
        x += m.advance_width;
    }
}

pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.4477;
    let (x2, y2) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x2 - r, y);
    p.cubic_to(x2 - k, y, x2, y + k, x2, y + r);
    p.line_to(x2, y2 - r);
    p.cubic_to(x2, y2 - k, x2 - k, y2, x2 - r, y2);
    p.line_to(x + r, y2);
    p.cubic_to(x + k, y2, x, y2 - k, x, y2 - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

/// Splits "Ctrl++" style labels without losing the plus key itself.
fn caps(label: &str) -> Vec<&str> {
    let (head, tail) = match label.strip_suffix("++") {
        Some(h) => (h, Some("+")),
        None if label == "+" => ("", Some("+")),
        None => (label, None),
    };
    head.split('+').filter(|s| !s.is_empty()).chain(tail).collect()
}

/// A row of key caps, `h` pixels tall.
pub fn badge(label: &str, h: u32) -> Bitmap {
    let hf = h.max(8) as f32;
    let (pad, gap, px) = (hf * 0.14, hf * 0.1, hf * 0.4);
    let cap_h = hf - pad * 2.0;
    let caps = caps(label);
    let widths: Vec<f32> = caps.iter().map(|c| (measure(c, px) + hf * 0.36).max(cap_h)).collect();
    let w = pad * 2.0 + widths.iter().sum::<f32>() + gap * caps.len().saturating_sub(1) as f32;
    let (wi, hi) = (w.ceil().max(1.0) as u32, hf as u32);
    let Some(mut pm) = Pixmap::new(wi, hi) else { return Bitmap { w: 1, h: 1, px: vec![0; 4] } };
    if let Some(p) = round_rect(0.0, 0.0, wi as f32, hf, hf * 0.24) {
        pm.fill_path(&p, &paint(Color::from_rgba8(18, 19, 21, 225)), FillRule::Winding, Transform::identity(), None);
    }
    let mut x = pad;
    for (c, cw) in caps.iter().zip(widths) {
        if let Some(p) = round_rect(x, pad, cw, cap_h, hf * 0.14) {
            pm.fill_path(&p, &paint(Color::from_rgba8(62, 65, 70, 255)), FillRule::Winding, Transform::identity(), None);
        }
        text(&mut pm, c, x + (cw - measure(c, px)) / 2.0, hf / 2.0 + px * 0.35, px, [0.97; 3], 1.0);
        x += cw + gap;
    }
    Bitmap { w: wi, h: hi, px: pm.take() }
}

/// The name of a step on a dark plate.
pub fn title(label: &str, h: u32) -> Bitmap {
    let hf = h.max(8) as f32;
    let px = hf * 0.44;
    let mut label = label.to_owned();
    if label.chars().count() > 60 {
        label = format!("{}...", label.chars().take(57).collect::<String>().trim_end());
    }
    let (wi, hi) = ((measure(&label, px) + hf * 0.8).ceil().max(1.0) as u32, hf as u32);
    let Some(mut pm) = Pixmap::new(wi, hi) else { return Bitmap { w: 1, h: 1, px: vec![0; 4] } };
    if let Some(p) = round_rect(0.0, 0.0, wi as f32, hf, hf * 0.16) {
        pm.fill_path(&p, &paint(Color::from_rgba8(18, 19, 21, 232)), FillRule::Winding, Transform::identity(), None);
    }
    text(&mut pm, &label, hf * 0.4, hf / 2.0 + px * 0.35, px, [0.97; 3], 1.0);
    Bitmap { w: wi, h: hi, px: pm.take() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pointer_draws_with_its_hotspot_inside() {
        for s in [
            Shape::Arrow, Shape::Hand, Shape::Text, Shape::Cross, Shape::SizeWe, Shape::SizeNs, Shape::SizeNwse,
            Shape::SizeNesw, Shape::Move, Shape::No,
        ] {
            let (b, hot) = cursor(s);
            assert!(b.px.iter().skip(3).step_by(4).filter(|&&a| a == 255).count() > 2000, "{s:?} is blank");
            assert!((0.0..1.0).contains(&hot.0) && (0.0..1.0).contains(&hot.1));
        }
    }

    #[test]
    fn plus_key_keeps_its_cap() {
        assert_eq!(caps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(caps("Ctrl+Shift+P"), ["Ctrl", "Shift", "P"]);
        assert!(badge("Ctrl+Shift+P", 64).w > badge("Ctrl+P", 64).w);
    }
}
