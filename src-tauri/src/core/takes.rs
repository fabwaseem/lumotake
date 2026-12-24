// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! A recording can be made of several takes. The rest of the app sees one recording; this file maps its
//! time onto the files behind it, and puts a new take in the place of an old part.
use super::events::{Log, Typing};
use super::model::{Clip, Cover, Edit, Media, Sound, Take, Zoom};
use super::scene::{Rect, contain};
use std::collections::HashMap;

/// A take with the moment of the recording at which it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub start: f64,
    pub take: Take,
}

impl Part {
    pub fn end(&self) -> f64 {
        self.start + self.take.len
    }
}

pub fn parts(m: &Media) -> Vec<Part> {
    if m.takes.is_empty() {
        let take = Take { len: m.duration, width: m.width, height: m.height, ..Take::default() };
        return vec![Part { start: 0.0, take }];
    }
    let mut start = 0.0;
    m.takes
        .iter()
        .map(|t| {
            let p = Part { start, take: t.clone() };
            start += t.len;
            p
        })
        .collect()
}

impl Take {
    /// The folder and the moment of the sound at the start of this take.
    pub fn heard(&self) -> (&str, f64) {
        self.sound.as_ref().map_or((&self.dir, self.from), |s| (&s.dir, s.from))
    }

    /// The same take from `k` seconds on.
    fn after(&self, k: f64) -> Take {
        let sound = self.sound.clone().map(|s| Sound { from: s.from + k, ..s });
        Take { from: self.from + k * self.rate, len: self.len - k, sound, ..self.clone() }
    }
}

/// Which part shows moment `t`, and the moment inside its picture file.
pub fn locate(parts: &[Part], t: f64) -> Option<(usize, f64)> {
    let i = parts.partition_point(|p| p.start <= t + 1e-9).max(1) - 1;
    let p = parts.get(i)?;
    // The last picture of a part, not the first one after it.
    Some((i, p.take.from + (t - p.start).clamp(0.0, (p.take.len - 1e-4).max(0.0)) * p.take.rate))
}

/// A take of another shape is shown whole, with bars. This is the window onto it, in parts of its own size.
pub fn window(m: &Media, t: &Take) -> Rect {
    contain(t.width.max(1) as f64, t.height.max(1) as f64, m.width.max(1) as f64, m.height.max(1) as f64)
}

/// One log for the whole recording, from the logs of its takes.
pub fn join(m: &Media, logs: &HashMap<String, Log>) -> Log {
    let mut out = Log::default();
    let ps = parts(m);
    for (i, p) in ps.iter().enumerate() {
        if i > 0 {
            out.joins.push(p.start);
        }
        let Some(log) = logs.get(&p.take.dir) else { continue };
        let (from, to) = (p.take.from, p.take.from + p.take.len * p.take.rate);
        let map = |t: f64| p.start + (t - from) / p.take.rate;
        let w = window(m, &p.take);
        let at = |x: f64, y: f64| ((x - w.x) / w.w, (y - w.y) / w.h);
        let inside = |t: f64| t >= from && t < to;
        // Where the pointer already was when this part begins.
        let first = log.moves.partition_point(|e| e.0 <= from);
        if let Some(e) = log.moves.get(first.saturating_sub(1)) {
            let (x, y) = at(e.1, e.2);
            out.moves.push((p.start, x, y, e.3));
        }
        out.moves.extend(log.moves.iter().filter(|e| e.0 > from && e.0 < to).map(|e| {
            let (x, y) = at(e.1, e.2);
            (map(e.0), x, y, e.3)
        }));
        out.clicks.extend(log.clicks.iter().filter(|c| inside(c.t)).map(|c| {
            let (x, y) = at(c.x, c.y);
            super::events::Click { t: map(c.t), up: map(c.up.min(to)), x, y, right: c.right }
        }));
        out.keys.extend(log.keys.iter().filter(|k| inside(k.t)).cloned().map(|mut k| {
            k.t = map(k.t);
            k
        }));
        out.typing.extend(log.typing.iter().filter(|t| t.end > from && t.t < to).map(|t| Typing {
            t: map(t.t.max(from)),
            end: map(t.end.min(to)),
            at: t.at.map(|p| at(p.0, p.1)),
        }));
    }
    out
}

/// A take and how it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub take: Take,
    pub speed: f64,
    pub ramp: bool,
}

impl Piece {
    pub fn plain(take: Take) -> Vec<Piece> {
        vec![Piece { take, speed: 1.0, ramp: false }]
    }
}

/// How much faster or slower than life a new picture may run to fit an old voice.
const FIT: (f64, f64) = (0.25, 8.0);

/// Lay the picture of `take` under the sound of `from..to`, with the cuts and speeds that part has now.
/// Nothing when the lengths differ too much to look natural.
pub fn under(m: &Media, e: &Edit, take: &Take, from: f64, to: f64) -> Option<Vec<Piece>> {
    let tl = super::timeline::Timeline::new(&e.clips);
    let ps = parts(m);
    let mut old = Vec::new();
    for c in &e.clips {
        for p in &ps {
            let (a, b) = (from.max(c.start).max(p.start), to.min(c.end).min(p.end()));
            if b - a > 1e-3 {
                old.push((a, b, tl.out_at(b - 1e-9) - tl.out_at(a), c, p));
            }
        }
    }
    let total: f64 = old.iter().map(|o| o.2).sum();
    let rate = take.len / total.max(1e-6);
    if total < 0.1 || rate < FIT.0 || rate > FIT.1 {
        return None;
    }
    let mut at = take.from;
    Some(
        old.into_iter()
            .map(|(a, b, out, c, p)| {
                let (dir, start) = p.take.heard();
                let sound = Some(Sound { dir: dir.to_owned(), from: start + a - p.start });
                let t = Take { from: at, len: b - a, rate: out * rate / (b - a), sound, ..take.clone() };
                at += out * rate;
                Piece { take: t, speed: c.speed, ramp: c.ramp }
            })
            .collect(),
    )
}

/// Put `new` where `from..to` was. The old part stays behind the cut, so it can be dragged back out.
/// `zooms` are in the new take's own time.
pub fn replace(m: &mut Media, e: &mut Edit, new: Vec<Piece>, zooms: Vec<Zoom>, from: f64, to: f64) {
    let from = from.clamp(0.0, m.duration);
    let to = to.clamp(from, m.duration);
    let by: f64 = new.iter().map(|p| p.take.len).sum();
    let mut takes = Vec::new();
    let mut placed = false;
    for p in parts(m) {
        if !placed && from < p.end() - 1e-6 {
            let k = (from - p.start).max(0.0);
            if k > 1e-6 {
                takes.push(Take { len: k, ..p.take.clone() });
            }
            takes.extend(new.iter().map(|n| n.take.clone()));
            takes.push(p.take.after(k));
            placed = true;
        } else {
            takes.push(p.take);
        }
    }
    if !placed {
        takes.extend(new.iter().map(|n| n.take.clone()));
    }
    m.takes = takes;
    m.duration += by;

    let mut clips: Vec<Clip> = Vec::new();
    for c in e.clips.drain(..) {
        if c.start < from - 1e-6 {
            clips.push(Clip { end: c.end.min(from), ..c.clone() });
        }
        if c.end > to + 1e-6 {
            let split = c.start < from - 1e-6;
            let id = if split { format!("{}-b", c.id) } else { c.id.clone() };
            clips.push(Clip { id, start: c.start.max(to) + by, end: c.end + by, ..c });
        }
    }
    let mut at = from;
    for (i, n) in new.iter().enumerate() {
        clips.push(Clip { id: format!("take{:.0}-{i}", m.duration * 1000.0), start: at, end: at + n.take.len, speed: n.speed, ramp: n.ramp });
        at += n.take.len;
    }
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    e.clips = clips;

    let mut all: Vec<Zoom> = Vec::new();
    for z in e.zooms.drain(..) {
        if z.start < from {
            all.push(Zoom { end: z.end.min(from), ..z });
        } else if z.end > to {
            all.push(Zoom { start: z.start.max(to) + by, end: z.end + by, ..z });
        }
    }
    let place = |t: f64| {
        let mut at = from;
        for n in &new {
            let end = n.take.from + n.take.len * n.take.rate;
            if t < end {
                return at + (t - n.take.from).max(0.0) / n.take.rate;
            }
            at += n.take.len;
        }
        at
    };
    let count = m.takes.len();
    all.extend(zooms.into_iter().map(|z| Zoom { id: format!("{}-{count}", z.id), start: place(z.start), end: place(z.end), ..z }).filter(|z| z.end - z.start > 0.3));
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    e.zooms = all;

    // Covers stay on the hidden old part too, or dragging it back out would show what they hide.
    let mut covers: Vec<Cover> = Vec::new();
    for c in e.covers.drain(..) {
        if c.start < from {
            covers.push(Cover { end: c.end.min(from), ..c.clone() });
        }
        if c.end > from {
            let mut late = Cover { id: if c.start < from { format!("{}-b", c.id) } else { c.id.clone() }, start: c.start.max(from) + by, end: c.end + by, ..c };
            for s in &mut late.path {
                s.t += by;
            }
            covers.push(late);
        }
    }
    e.covers = covers;
    super::steps::replace(&mut e.steps, from, to, by);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::{Click, Shape};
    use crate::core::model::Spot;
    use crate::core::timeline::Timeline;

    fn media() -> Media {
        Media { width: 1600, height: 900, duration: 10.0, ..Media::default() }
    }

    fn take(dir: &str, len: f64) -> Take {
        Take { dir: dir.into(), len, width: 1600, height: 900, ..Take::default() }
    }

    #[test]
    fn a_new_take_replaces_exactly_the_chosen_part() {
        let (mut m, mut e) = (media(), Edit::whole(10.0));
        replace(&mut m, &mut e, Piece::plain(take("a", 3.0)), vec![], 4.0, 6.0);
        assert_eq!(m.duration, 13.0);
        let tl = Timeline::new(&e.clips);
        assert!((tl.duration() - 11.0).abs() < 1e-9);
        let ps = parts(&m);
        let file = |out: f64| {
            let (i, t) = locate(&ps, tl.src_at(out)).unwrap();
            (ps[i].take.dir.clone(), (t * 1000.0).round() / 1000.0)
        };
        assert_eq!(file(3.9), (String::new(), 3.9));
        assert_eq!(file(4.5), ("a".into(), 0.5));
        assert_eq!(file(6.9), ("a".into(), 2.9));
        assert_eq!(file(7.5), (String::new(), 6.5));
        // And a second one inside the first.
        replace(&mut m, &mut e, Piece::plain(take("b", 1.0)), vec![], tl.src_at(5.0), tl.src_at(6.0));
        let (tl, ps) = (Timeline::new(&e.clips), parts(&m));
        let dir = |out: f64| ps[locate(&ps, tl.src_at(out)).unwrap().0].take.dir.clone();
        assert!((tl.duration() - 11.0).abs() < 1e-9);
        assert_eq!([dir(3.0), dir(4.5), dir(5.5), dir(6.5), dir(8.0)], ["", "a", "b", "a", ""]);
    }

    #[test]
    fn takes_can_go_at_the_very_start_and_end() {
        for (at, first, last) in [(0.0, "a", ""), (10.0, "", "a")] {
            let (mut m, mut e) = (media(), Edit::whole(10.0));
            replace(&mut m, &mut e, Piece::plain(take("a", 2.0)), vec![], at, at);
            let (tl, ps) = (Timeline::new(&e.clips), parts(&m));
            assert!((tl.duration() - 12.0).abs() < 1e-9);
            assert_eq!(ps[locate(&ps, tl.src_at(0.01)).unwrap().0].take.dir, first);
            assert_eq!(ps[locate(&ps, tl.src_at(11.9)).unwrap().0].take.dir, last);
        }
    }

    #[test]
    fn covers_still_hide_the_old_part_behind_the_cut() {
        let (mut m, mut e) = (media(), Edit::whole(10.0));
        let spot = |t: f64| Spot { t, x: 0.1, y: 0.1, w: 0.2, h: 0.1 };
        e.covers.push(Cover { id: "c".into(), start: 3.0, end: 8.0, path: vec![spot(3.0), spot(5.0)], on: true, ..Cover::default() });
        replace(&mut m, &mut e, Piece::plain(take("a", 3.0)), vec![], 4.0, 6.0);
        let hidden = |t: f64| e.covers.iter().any(|c| t >= c.start && t < c.end);
        assert!(hidden(3.5) && !hidden(5.0) && hidden(7.5) && hidden(10.5) && !hidden(11.5));
    }

    #[test]
    fn the_logs_are_joined_with_places_mapped_into_the_new_shape() {
        let (mut m, mut e) = (media(), Edit::whole(10.0));
        // A square take in a wide recording gets bars at the sides.
        replace(&mut m, &mut e, Piece::plain(Take { width: 900, height: 900, ..take("a", 2.0) }), vec![], 5.0, 5.0);
        let log = |x: f64| Log {
            moves: vec![(0.0, x, 0.5, Shape::Arrow), (1.0, x, 0.5, Shape::Arrow), (7.0, x, 0.5, Shape::Arrow)],
            clicks: vec![Click { t: 1.0, up: 1.1, x, y: 0.5, right: false }],
            ..Log::default()
        };
        let j = join(&m, &HashMap::from([(String::new(), log(0.3)), ("a".into(), log(1.0))]));
        assert_eq!(j.joins, [5.0, 7.0]);
        assert_eq!(j.clicks.iter().map(|c| c.t).collect::<Vec<_>>(), [1.0, 6.0]);
        assert!((j.clicks[1].x - 0.78125).abs() < 1e-9, "{}", j.clicks[1].x);
        assert!(j.moves.windows(2).all(|w| w[0].0 <= w[1].0));
        assert_eq!(j.moves.last().map(|p| p.0), Some(9.0));
    }

    #[test]
    fn a_new_picture_goes_under_the_old_voice_without_changing_the_length() {
        let (mut m, mut e) = (media(), Edit::whole(10.0));
        // The part has a cut in it and a stretch at double speed.
        e.clips = vec![
            Clip { id: "a".into(), start: 0.0, end: 5.0, speed: 1.0, ramp: false },
            Clip { id: "b".into(), start: 6.0, end: 8.0, speed: 2.0, ramp: false },
            Clip { id: "c".into(), start: 8.0, end: 10.0, speed: 1.0, ramp: false },
        ];
        let before = Timeline::new(&e.clips);
        let new = under(&m, &e, &take("a", 4.0), 3.0, 8.0).unwrap();
        let zoom: Zoom = serde_json::from_str(r#"{"id":"z","start":1,"end":3,"scale":2,"mode":"follow","x":0.5,"y":0.5,"easeIn":0.8,"easeOut":0.8,"hold":false,"auto":true}"#).unwrap();
        replace(&mut m, &mut e, new, vec![zoom], 3.0, 8.0);
        let (tl, ps) = (Timeline::new(&e.clips), parts(&m));
        assert!((tl.duration() - before.duration()).abs() < 1e-6, "{} {}", tl.duration(), before.duration());
        for i in 0..80 {
            let t = i as f64 * 0.1 + 0.05;
            let p = &ps[locate(&ps, tl.src_at(t)).unwrap().0];
            let (dir, at) = p.take.heard();
            assert!(dir.is_empty(), "the voice is always the old one");
            assert!((at + tl.src_at(t) - p.start - before.src_at(t)).abs() < 1e-6, "voice moved at {t}");
        }
        // The new picture plays from beginning to end, evenly.
        let shown = |out: f64| locate(&ps, tl.src_at(out)).unwrap();
        for out in [3.0, 3.5, 4.5, 5.2, 5.9] {
            let (i, at) = shown(out);
            assert_eq!(ps[i].take.dir, "a");
            assert!((at - (out - 3.0) / 3.0 * 4.0).abs() < 1e-3, "{out}: {at}");
        }
        let z = &e.zooms[0];
        assert!((tl.out_at(z.start) - 3.75).abs() < 1e-6 && (tl.out_at(z.end) - 5.25).abs() < 1e-6, "{z:?}");
        // Far too long for the voice.
        assert!(under(&m, &e, &take("b", 40.0), 0.0, 3.0).is_none());
    }
}
