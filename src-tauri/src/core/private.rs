// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Finds private information in text read from the picture, and follows it through the recording.
//!
//! Text recognition makes mistakes, so everything here leans to hiding slightly too much, slightly too early.
use super::model::{Cover, Private, Spot};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn with(self, o: Area) -> Area {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Area { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }

    fn overlap(self, o: Area) -> f64 {
        let w = (self.x + self.w).min(o.x + o.w) - self.x.max(o.x);
        let h = (self.y + self.h).min(o.y + o.h) - self.y.max(o.y);
        if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h / (self.w * self.h).min(o.w * o.h).max(1e-12) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub area: Area,
}

pub type Line = Vec<Word>;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub kind: Private,
    pub text: String,
    pub area: Area,
}

struct Rules {
    email: Regex,
    phone: Regex,
    card: Regex,
    iban: Regex,
    key: Regex,
    named: Regex,
    ip: Regex,
}

static RULES: LazyLock<Option<Rules>> = LazyLock::new(|| {
    let r = |s: &str| Regex::new(s).ok();
    Some(Rules {
        // Recognition sometimes adds a space around the dot or the sign, so known endings may have one.
        email: r(r"(?i)[a-z0-9._%+\-]+(?:@|\s?[©®]\s?)[a-z0-9\-]+(?:\.[a-z0-9\-]+)*\.[a-z]{2,}|[a-z0-9._%+\-]+\s?@\s?[a-z0-9\-]+(?:\s?[.,]\s?[a-z0-9\-]+)*\s?[.,]\s?(?:com|org|net|io|dev|app|co|ai|eu|de|uk|fr|es|it|nl|test|example)\b")?,
        phone: r(r"(?:(?:\+|\b00)\s?\d[\d\s().\-]{6,}\d)|(?:\(\d{2,4}\)\s?\d{3,4}[\s.\-]?\d{3,4})|(?:\b\d{3}[\-.]\d{3}[\-.]\d{4}\b)|(?:\b0\d{2,4}[\s\-/]\d{3,4}[\s\-]?\d{3,4}\b)")?,
        card: r(r"\b\d(?:[ \-]?\d){12,18}\b")?,
        iban: r(r"\b[A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){2,7}(?:\s?[A-Z0-9]{1,3})?\b")?,
        key: r(r"\b(?:sk|pk|rk)[_\- ](?:live|test|proj|ant)[_\- ][A-Za-z0-9_\-]{8,}|\bsk-[A-Za-z0-9_\-]{16,}|\b(?:gh[pousr]|github_pat|glpat|npm|whsec|xox[abprs])[_\-][A-Za-z0-9_\-]{8,}|\b(?:AKIA|ASIA)[A-Z0-9]{12,}|\bAIza[A-Za-z0-9_\-]{20,}|\beyJ[A-Za-z0-9_\-]{10,}(?:\.[A-Za-z0-9_\-]+)*|\bSG\.[A-Za-z0-9_\-]{16,}")?,
        named: r(r#"(?i)\b(?:password|passwort|passwd|secret|token|api[ _\-]?key|private[ _\-]?key)\w*["']?\s*[:=]\s*["']?([^\s"']{6,})"#)?,
        ip: r(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b")?,
    })
});

fn digits(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

fn luhn(s: &str) -> bool {
    let d = digits(s);
    let sum: u32 = d.iter().rev().enumerate().map(|(i, v)| if i % 2 == 1 { let x = v * 2; if x > 9 { x - 9 } else { x } } else { *v }).sum();
    (13..=19).contains(&d.len()) && sum.is_multiple_of(10) && d.iter().any(|v| *v != d[0])
}

fn iban(s: &str) -> bool {
    let c: Vec<char> = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if !(15..=34).contains(&c.len()) {
        return false;
    }
    let n = c[4..].iter().chain(&c[..4]).fold(0u32, |n, c| {
        let v = c.to_digit(36).unwrap_or(0);
        (if v > 9 { n * 100 + v } else { n * 10 + v }) % 97
    });
    n == 1
}

/// A long mix of letters and digits that is not a word, a path or a number: probably a key.
fn random(s: &str) -> bool {
    let n = s.len();
    if n < 24 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-+=".contains(&b)) {
        return false;
    }
    let count = |f: fn(&u8) -> bool| s.as_bytes().iter().filter(|b| f(b)).count();
    let (d, l) = (count(u8::is_ascii_digit), count(u8::is_ascii_alphabetic));
    // Names such as "quarterly-report-2026-final" have long runs of letters; keys switch all the time.
    let kind = |b: u8| if b.is_ascii_digit() { 0 } else if b.is_ascii_uppercase() { 1 } else { 2 };
    let switches = s.as_bytes().windows(2).filter(|w| kind(w[0]) != kind(w[1])).count();
    d >= 3 && l >= 3 && switches * 4 >= n
}

/// Everything private in the text of one picture. `own` are words the user wants hidden.
pub fn find(lines: &[Line], own: &[String]) -> Vec<Hit> {
    let Some(r) = RULES.as_ref() else { return Vec::new() };
    let mut out: Vec<Hit> = Vec::new();
    for line in lines {
        let mut s = String::new();
        let mut at = Vec::new();
        for w in line {
            if !s.is_empty() {
                s.push(' ');
            }
            at.push((s.len(), s.len() + w.text.len()));
            s.push_str(&w.text);
        }
        let mut hit = |kind: Private, a: usize, b: usize| {
            let area = line.iter().zip(&at).filter(|(_, p)| p.0 < b && p.1 > a).map(|(w, _)| w.area).reduce(Area::with);
            if let Some(area) = area && !out.iter().any(|h| h.area.overlap(area) > 0.8 && h.area.w >= area.w * 0.98) {
                out.push(Hit { kind, text: s[a..b].to_owned(), area });
            }
        };
        for m in r.email.find_iter(&s) {
            hit(Private::Email, m.start(), m.end());
        }
        for m in r.key.find_iter(&s) {
            hit(Private::Key, m.start(), m.end());
        }
        for m in r.named.captures_iter(&s).filter_map(|c| c.get(1)) {
            hit(Private::Key, m.start(), m.end());
        }
        for m in r.iban.find_iter(&s).filter(|m| iban(m.as_str())) {
            hit(Private::Iban, m.start(), m.end());
        }
        for m in r.card.find_iter(&s).filter(|m| luhn(m.as_str())) {
            hit(Private::Card, m.start(), m.end());
        }
        for m in r.phone.find_iter(&s).filter(|m| (8..=15).contains(&digits(m.as_str()).len())) {
            hit(Private::Phone, m.start(), m.end());
        }
        for m in r.ip.find_iter(&s) {
            let d: Vec<u32> = m.as_str().split('.').filter_map(|v| v.parse().ok()).collect();
            let local = matches!(d[..], [127 | 0 | 10, ..] | [192, 168, ..] | [_, 0, 0, _]);
            if d.len() == 4 && d.iter().all(|v| *v < 256) && !local {
                hit(Private::Address, m.start(), m.end());
            }
        }
        for (w, p) in line.iter().zip(&at) {
            if random(w.text.trim_matches(|c: char| !c.is_ascii_alphanumeric())) {
                hit(Private::Key, p.0, p.1);
            }
        }
        // Own words are compared without case and spaces, because recognition may add or lose a space.
        let mut flat = String::new();
        let mut from = Vec::new();
        for (i, c) in s.char_indices().filter(|(_, c)| !c.is_whitespace()) {
            for l in c.to_lowercase() {
                flat.push(l);
                from.extend(std::iter::repeat_n((i, i + c.len_utf8()), l.len_utf8()));
            }
        }
        for w in own {
            let w: String = w.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
            if w.chars().count() < 2 {
                continue;
            }
            for (i, m) in flat.match_indices(&w) {
                if let (Some(a), Some(b)) = (from.get(i), from.get(i + m.len() - 1)) {
                    hit(Private::Word, a.0, b.1);
                }
            }
        }
    }
    out
}

/// Enough for the owner to recognise it, too little for anyone else.
pub fn hint(kind: Private, text: &str) -> String {
    let t = text.trim();
    let first = |n: usize| t.chars().take(n).collect::<String>();
    match kind {
        Private::Word => t.to_owned(),
        Private::Email => format!("{}...@...", first(2)),
        Private::Key => format!("{}...", first(4)),
        _ => {
            let d: String = t.chars().filter(char::is_ascii_alphanumeric).collect();
            format!("...{}", &d[d.len().saturating_sub(3)..])
        }
    }
}

/// What was read at one moment. `lines` is empty when the picture had not changed.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub t: f64,
    pub hits: Vec<Hit>,
    pub lines: Vec<Line>,
}

struct Track {
    kind: Private,
    text: String,
    seen: Vec<(usize, Area)>,
}

/// While someone types an address, its first letters are not an address yet. This finds them.
fn beginning(look: &Look, text: &str, area: Area) -> Option<Area> {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let whole = plain(text);
    look.lines.iter().flatten().find_map(|w| {
        let near = (w.area.x - area.x).abs() < area.h * 1.2 && (w.area.y - area.y).abs() < area.h * 0.8;
        let p = plain(&w.text);
        (near && !p.is_empty() && whole.starts_with(&p)).then_some(w.area)
    })
}

/// Covers for everything found. Each lasts from the look before it appeared to the look after it went.
pub fn follow(looks: &[Look], duration: f64) -> Vec<Cover> {
    let mut tracks: Vec<Track> = Vec::new();
    for (i, look) in looks.iter().enumerate() {
        for h in &look.hits {
            let best = tracks
                .iter_mut()
                .filter(|t| {
                    let Some((j, a)) = t.seen.last() else { return false };
                    // Reading can fail for a moment. The same place shortly after is the same thing.
                    let recent = *j < i && look.t - looks[*j].t < 1.05;
                    recent && (a.overlap(h.area) > 0.5 || (t.kind == h.kind && t.text == h.text))
                })
                .max_by(|a, b| {
                    let v = |t: &Track| t.seen.last().map_or(0.0, |s| s.1.overlap(h.area)) + f64::from(u8::from(t.text == h.text));
                    v(a).total_cmp(&v(b))
                });
            match best {
                Some(t) => {
                    t.seen.push((i, h.area));
                    // The longest reading is the most complete one.
                    if h.text.len() > t.text.len() {
                        (t.text, t.kind) = (h.text.clone(), h.kind);
                    }
                }
                None => tracks.push(Track { kind: h.kind, text: h.text.clone(), seen: vec![(i, h.area)] }),
            }
        }
    }
    tracks
        .into_iter()
        .enumerate()
        .filter_map(|(n, mut t)| {
            // Back through the typing, and forward through the deleting.
            while let Some(&(i, a)) = t.seen.first() {
                let Some(b) = i.checked_sub(1).and_then(|j| beginning(&looks[j], &t.text, a)) else { break };
                t.seen.insert(0, (i - 1, b));
            }
            while let Some(&(i, a)) = t.seen.last() {
                let Some(b) = looks.get(i + 1).and_then(|l| beginning(l, &t.text, a)) else { break };
                t.seen.push((i + 1, b));
            }
            let (first, last) = (t.seen.first()?.0, t.seen.last()?.0);
            let start = if first == 0 { 0.0 } else { looks[first - 1].t };
            let end = looks.get(last + 1).map_or(duration, |l| l.t);
            let mut path: Vec<Spot> = Vec::new();
            for (i, a) in &t.seen {
                let (px, py) = (a.h * 0.35, a.h * 0.25);
                let (x, y) = ((a.x - px).max(0.0), (a.y - py).max(0.0));
                let s = Spot { t: if path.is_empty() { start } else { looks[*i].t }, x, y, w: (a.x + a.w + px).min(1.0) - x, h: (a.y + a.h + py).min(1.0) - y };
                let same = path.last().is_some_and(|p| (p.x - s.x).abs() + (p.y - s.y).abs() + (p.w - s.w).abs() + (p.h - s.h).abs() < 0.002);
                if !same {
                    // The old place still holds until the look before this one.
                    if let (Some(p), Some(j)) = (path.last().copied(), i.checked_sub(1)) && looks[j].t > p.t {
                        path.push(Spot { t: looks[j].t, ..p });
                    }
                    path.push(s);
                }
            }
            Some(Cover { id: format!("p{n}"), kind: t.kind, hint: hint(t.kind, &t.text), start, end, path, on: true })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f64) -> Line {
        let mut x = 0.1;
        text.split(' ')
            .map(|w| {
                let area = Area { x, y, w: w.len() as f64 * 0.008, h: 0.02 };
                x += (w.len() + 1) as f64 * 0.008;
                Word { text: w.into(), area }
            })
            .collect()
    }

    fn kinds(text: &str) -> Vec<Private> {
        find(&[line(text, 0.5)], &[]).into_iter().map(|h| h.kind).collect()
    }

    #[test]
    fn finds_what_people_forget_to_hide() {
        use Private::*;
        // Assembled here, so that no scanner mistakes this file for a leak.
        let key = |a: &str, b: &str| format!("{a}{b}");
        for (text, kind) in [
            ("Signed in as mina.okafor@northwind.example today".to_owned(), Email),
            ("mina@northwind. com".into(), Email),
            ("Call +49 30 1234 5678 now".into(), Phone),
            ("(555) 010-4477".into(), Phone),
            ("Card 4242 4242 4242 4242".into(), Card),
            ("DE89 3704 0044 0532 0130 00".into(), Iban),
            (key("sk_", "live_4eC39HqLyjWDarjtT1zdp7dc"), Key),
            (key("export TOKEN=", "hunter2hunter2"), Key),
            (key("AKIA", "IOSFODNN7EXAMPLE"), Key),
            (key("gh", "p_16C7e42F292c6912E7710c838347Ae178B4a"), Key),
            ("a9F3k2Lm8Qz7Xc4Vb1Nn6Td5".into(), Key),
            ("Server 203.0.113.24 is up".into(), Address),
        ] {
            assert_eq!(kinds(&text), [kind], "{text}");
        }
    }

    #[test]
    fn ordinary_screens_are_left_alone() {
        for text in [
            "Launch plan 9 tasks, due Friday",
            "Version 10.0.26300.1 build 2026-12-24 09:41:07",
            "http://localhost:3000 127.0.0.1 192.168.1.20",
            "quarterly-report-2026-final-version.pdf",
            "Order 1234 5678 total $1,299.00",
            "meet @ home. Bring snacks",
            "D:\\Work\\Documents\\demo",
            "1234567890123456",
            "useEffect(() => { player.attach(canvas.current) })",
        ] {
            assert_eq!(kinds(text), [], "{text}");
        }
    }

    #[test]
    fn own_words_match_without_case_and_across_odd_spaces() {
        let own = vec!["Acme Corp".to_owned(), "x".into()];
        let f = |t: &str| find(&[line(t, 0.5)], &own).len();
        assert_eq!((f("Invoice for ACME CORP today"), f("AcmeCorp"), f("Acme only, x")), (1, 1, 0));
    }

    #[test]
    fn only_the_private_words_are_covered() {
        let l = line("Signed in as a.b@c.example today", 0.5);
        let h = &find(std::slice::from_ref(&l), &[])[0];
        assert_eq!(h.area, l[3].area);
    }

    fn look(i: usize, text: &str, y: f64) -> Look {
        let lines = vec![line(text, y)];
        Look { t: i as f64 * 0.2, hits: find(&lines, &[]), lines }
    }

    #[test]
    fn typing_is_covered_from_the_first_letter() {
        let full = "mina@northwind.example";
        let looks: Vec<Look> = (0..30).map(|i| look(i, if i < 5 { "" } else { &full[..(i - 4).min(full.len())] }, 0.5)).collect();
        let c = follow(&looks, 6.0);
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].start <= 0.8 + 1e-9 && c[0].end == 6.0, "{c:?}");
        for l in &looks[5..] {
            let s = c[0].at(l.t + 0.1).unwrap();
            let a = l.lines[0][0].area;
            assert!(s.x <= a.x && s.x + s.w >= a.x + a.w, "letters showing at {}", l.t);
        }
    }

    #[test]
    fn scrolling_text_is_covered_everywhere_on_its_way() {
        let y = |i: usize| 0.8 - 0.03 * i.saturating_sub(5) as f64;
        let looks: Vec<Look> = (0..20).map(|i| look(i, if (3..15).contains(&i) { "to mina@northwind.example" } else { "" }, y(i))).collect();
        let c = follow(&looks, 4.0);
        assert_eq!(c.len(), 1, "{c:?}");
        for i in 0..290 {
            let t = 0.5 + i as f64 * 0.01;
            if t >= 14.0 * 0.2 {
                break;
            }
            // Between two looks the text can be anywhere between its two places.
            let (a, b) = ((t / 0.2) as usize, (t / 0.2) as usize + 1);
            if !(3..14).contains(&a) {
                continue;
            }
            let s = c[0].at(t).unwrap();
            assert!(s.y <= y(a).min(y(b)) + 1e-9 && s.y + s.h >= y(a).max(y(b)) + 0.02 - 1e-9, "{t}");
        }
    }

    #[test]
    fn one_missed_reading_does_not_open_a_gap() {
        let looks: Vec<Look> = (0..15).map(|i| look(i, if i == 7 || i == 8 { "" } else { "mina@northwind.example" }, 0.5)).collect();
        let c = follow(&looks, 3.0);
        assert_eq!(c.len(), 1);
        assert!((0..30).all(|i| c[0].at(i as f64 * 0.1).is_some()));
    }

    #[test]
    fn hints_do_not_give_it_away() {
        assert_eq!(hint(Private::Email, "mina@northwind.example"), "mi...@...");
        assert_eq!(hint(Private::Card, "4242 4242 4242 4242"), "...242");
    }
}
