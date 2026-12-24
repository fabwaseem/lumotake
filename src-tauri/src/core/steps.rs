// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Splits a recording into the steps a viewer would follow, and names each one after what was used.
use super::events::Log;
use super::private::{self, Area, Line};
use super::timeline::Timeline;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub id: String,
    /// Where it begins, in source time. It lasts until the next one.
    pub at: f64,
    /// The moment that shows it best, for the written guide.
    pub shot: f64,
    pub title: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Click { right: bool, typed: bool },
    Type,
    Key(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub at: f64,
    pub t: f64,
    pub end: f64,
    pub act: Act,
    pub place: Option<(f64, f64)>,
}

/// The pointer's way to a button belongs to the step that presses it.
const LEAD: f64 = 1.2;

/// Everything a viewer would call an action, in order.
pub fn moments(log: &Log) -> Vec<Moment> {
    #[allow(clippy::type_complexity)]
    let mut all: Vec<(f64, f64, Act, Option<(f64, f64)>)> = Vec::new();
    all.extend(log.clicks.iter().map(|c| (c.t, c.up, Act::Click { right: c.right, typed: false }, Some((c.x, c.y)))));
    all.extend(log.typing.iter().map(|t| (t.t, t.end, Act::Type, t.at)));
    all.extend(log.keys.iter().filter(|k| !k.special).map(|k| (k.t, k.t + 0.3, Act::Key(k.label.clone()), None)));
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Moment> = Vec::new();
    let mut end = 0.0f64;
    for (t, till, act, place) in all {
        let gap = t - end;
        if let Some(last) = out.last_mut() {
            let near = last.place.zip(place).is_none_or(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02);
            let merge = match (&mut last.act, &act) {
                // A double click is one action.
                (Act::Click { right: false, typed: false }, Act::Click { right: false, .. }) => gap < 0.5 && near,
                // Clicking into a box and filling it in is one action.
                (Act::Click { right: false, typed }, Act::Type) if gap < 4.0 => {
                    *typed = true;
                    true
                }
                (Act::Type | Act::Click { typed: true, .. }, Act::Type) => gap < 2.5,
                (Act::Key(a), Act::Key(b)) => gap < 1.0 && a == b,
                _ => false,
            };
            if merge {
                end = end.max(till);
                last.end = end;
                continue;
            }
        }
        let at = if out.is_empty() { 0.0 } else { (t - LEAD).max((end + 0.35).min(t - 0.05)).max(0.0) };
        out.push(Moment { at, t, end: till, act, place });
        end = end.max(till);
    }
    out
}

/// The words on the thing that was used: those under the pointer, or else right beside it.
pub fn label(lines: &[Line], at: (f64, f64), own: &[String]) -> Option<String> {
    // Recognition joins everything on one height into a line, so wide gaps split it again.
    let mut parts: Vec<(Area, String)> = Vec::new();
    for l in lines {
        let mut last: Option<(Area, String)> = None;
        for w in l {
            match &mut last {
                Some((a, s)) if w.area.x - (a.x + a.w) < a.h.max(w.area.h) * 0.6 => {
                    s.push(' ');
                    s.push_str(&w.text);
                    *a = a.with(w.area);
                }
                _ => parts.extend(last.replace((w.area, w.text.clone()))),
            }
        }
        parts.extend(last);
    }
    // An empty check box is often read as the letter o.
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count();
    parts.retain(|p| letters(&p.1) > 1);
    let score = |a: &Area| {
        let dx = (a.x - at.0).max(at.0 - a.x - a.w).max(0.0);
        let dy = (a.y - at.1).max(at.1 - a.y - a.h).max(0.0);
        // Labels stand beside what they name far more often than above it.
        (dx < 0.05 && dy < a.h * 0.8).then_some(dx + dy * 4.0)
    };
    let (_, text) = parts.iter().filter_map(|(a, s)| score(a).map(|d| (d, s))).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let clean = text.trim_matches(|c: char| !c.is_alphanumeric() && !"?!)".contains(c));
    if private::find(lines, own).iter().any(|h| clean.contains(h.text.as_str())) {
        return None;
    }
    let short: String = clean.chars().take(42).collect();
    Some(if short.len() < clean.len() { format!("{}...", short.trim_end()) } else { short })
}

pub fn title(act: &Act, label: Option<&str>) -> String {
    match (act, label) {
        (Act::Click { typed: true, .. } | Act::Type, Some(l)) => format!("Fill in \"{l}\""),
        (Act::Click { typed: true, .. } | Act::Type, None) => "Type the text".into(),
        (Act::Click { right: true, .. }, Some(l)) => format!("Right-click \"{l}\""),
        (Act::Click { right: true, .. }, None) => "Right-click here".into(),
        (Act::Click { .. }, Some(l)) => format!("Click \"{l}\""),
        (Act::Click { .. }, None) => "Click here".into(),
        (Act::Key(k), _) => format!("Press {k}"),
    }
}

/// A step that is still in the finished video, in its time.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown<'a> {
    pub step: &'a Step,
    pub start: f64,
    pub end: f64,
    pub shot: f64,
}

/// Steps without the ones that were cut out completely.
pub fn shown<'a>(steps: &'a [Step], tl: &Timeline) -> Vec<Shown<'a>> {
    let total = tl.duration();
    let mut out: Vec<Shown<'a>> = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        let start = tl.out_at(s.at);
        let end = steps.get(i + 1).map_or(total, |n| tl.out_at(n.at));
        if end - start > 0.05 {
            out.push(Shown { step: s, start, end, shot: tl.out_at(s.shot).clamp(start, end - 0.02) });
        }
    }
    out
}

/// Steps after `by` seconds were put in at `from` in the place of `from..to`.
pub fn replace(steps: &mut Vec<Step>, from: f64, to: f64, by: f64) {
    // The step being done again keeps its name. Others inside the old part are gone with it.
    let own = steps.iter().filter(|s| s.at <= from + 0.05).count().max(1) - 1;
    let mut i = 0;
    steps.retain(|s| {
        let keep = i <= own || s.at >= to - 0.05;
        i += 1;
        keep
    });
    for (i, s) in steps.iter_mut().enumerate() {
        if i == own {
            if s.shot >= from {
                // Relative to the step, as far as the new take has it.
                s.shot = from + (s.shot - from).min((by - 0.05).max(0.0));
            }
        } else if i > own {
            s.at = s.at.max(to) + by;
            s.shot = s.shot.max(s.at - by) + by;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::Edit;
    use crate::core::private::Word;
    use crate::core::{demo, events};

    fn step(at: f64) -> Step {
        Step { id: at.to_string(), at, shot: at + 1.0, title: format!("at {at}"), note: String::new() }
    }

    fn words(text: &str, x: f64, y: f64) -> Line {
        let mut at = x;
        text.split(' ')
            .map(|w| {
                let area = Area { x: at, y, w: w.len() as f64 * 0.008, h: 0.02 };
                at += w.len() as f64 * 0.008 + 0.006;
                Word { text: w.into(), area }
            })
            .collect()
    }

    #[test]
    fn a_demo_becomes_the_steps_a_person_would_write_down() {
        let mut log = Log::default();
        for e in demo::events(demo::LENGTH) {
            log.push(e);
        }
        let m = moments(&log);
        let kinds: Vec<_> = m.iter().map(|m| title(&m.act, None)).collect();
        assert_eq!(kinds, ["Click here", "Type the text", "Click here", "Click here", "Press Ctrl+K"], "{m:?}");
        assert!(m.windows(2).all(|w| w[0].t < w[1].at && w[1].at < w[1].t), "{m:?}");
    }

    #[test]
    fn a_double_click_is_one_step() {
        let c = |t: f64| events::Click { t, up: t + 0.05, x: 0.5, y: 0.5, right: false };
        assert_eq!(moments(&Log { clicks: vec![c(1.0), c(1.2), c(3.0)], ..Log::default() }).len(), 2);
    }

    #[test]
    fn names_come_from_the_thing_that_was_used() {
        let lines = vec![
            [words("Launch plan", 0.2, 0.1), words("Add a task", 0.8, 0.1)].concat(),
            [words("o", 0.226, 0.4), words("Write the readme", 0.26, 0.4)].concat(),
            words("mina@northwind.example", 0.26, 0.6),
        ];
        assert_eq!(label(&lines, (0.82, 0.11), &[]).as_deref(), Some("Add a task"));
        // A check box has no text of its own. The text beside it names it.
        assert_eq!(label(&lines, (0.23, 0.41), &[]).as_deref(), Some("Write the readme"));
        assert_eq!(label(&lines, (0.5, 0.8), &[]), None);
        assert_eq!(label(&lines, (0.3, 0.61), &[]), None, "private text never becomes a name");
    }

    #[test]
    fn steps_that_were_cut_out_are_not_shown() {
        let mut e = Edit::whole(10.0);
        e.clips[0].start = 5.0;
        let steps = [step(0.0), step(3.0), step(6.0)];
        let tl = Timeline::new(&e.clips);
        let s = shown(&steps, &tl);
        assert_eq!(s.iter().map(|s| (s.step.at, s.start, s.end)).collect::<Vec<_>>(), [(3.0, 0.0, 1.0), (6.0, 1.0, 5.0)]);
    }

    #[test]
    fn a_new_take_keeps_every_name_and_moves_what_follows() {
        let mut s = vec![step(0.0), step(3.0), step(6.0)];
        replace(&mut s, 3.0, 6.0, 5.0);
        assert_eq!(s.iter().map(|s| (s.title.as_str(), s.at)).collect::<Vec<_>>(), [("at 0", 0.0), ("at 3", 3.0), ("at 6", 11.0)]);
        assert_eq!(s[1].shot, 4.0);
        assert_eq!(s[2].shot, 12.0);
        // Two steps replaced by one take leave one name.
        let mut s = vec![step(0.0), step(3.0), step(4.0), step(6.0)];
        replace(&mut s, 3.0, 6.0, 1.0);
        assert_eq!(s.iter().map(|s| s.at).collect::<Vec<_>>(), [0.0, 3.0, 7.0]);
    }
}
