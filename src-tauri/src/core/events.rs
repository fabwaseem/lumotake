// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The pointer and key log written next to the video, one JSON object per line.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    Arrow,
    Hand,
    Text,
    Cross,
    SizeWe,
    SizeNs,
    SizeNwse,
    SizeNesw,
    Move,
    No,
    /// The program hid the pointer.
    Hidden,
}

/// Positions are fractions of the captured area and may fall outside 0..1.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "k", rename_all = "camelCase")]
pub enum Event {
    Move { t: f64, x: f64, y: f64, #[serde(default)] s: Shape },
    Click { t: f64, x: f64, y: f64, #[serde(default)] right: bool, down: bool },
    /// A shortcut such as "Ctrl+S". Plain typing never gets here.
    Key { t: f64, label: String, #[serde(default)] special: bool },
    /// The user typed something between two moments. No keys, no count.
    Typing { t: f64, end: f64, #[serde(default)] x: Option<f64>, #[serde(default)] y: Option<f64> },
}

#[derive(Clone, Debug, Default)]
pub struct Log {
    pub moves: Vec<(f64, f64, f64, Shape)>,
    pub clicks: Vec<Click>,
    pub keys: Vec<Key>,
    pub typing: Vec<Typing>,
    /// Moments where one take ends and another begins.
    pub joins: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub t: f64,
    pub up: f64,
    pub x: f64,
    pub y: f64,
    pub right: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub t: f64,
    pub label: String,
    pub special: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typing {
    pub t: f64,
    pub end: f64,
    pub at: Option<(f64, f64)>,
}

impl Log {
    /// Reads a log and skips lines that are damaged, such as a last line cut off by a crash.
    pub fn parse(text: &str) -> Log {
        let mut log = Log::default();
        for ev in text.lines().filter_map(|l| serde_json::from_str::<Event>(l).ok()) {
            log.push(ev);
        }
        log.moves.sort_by(|a, b| a.0.total_cmp(&b.0));
        log
    }

    pub fn push(&mut self, ev: Event) {
        match ev {
            Event::Move { t, x, y, s } => self.moves.push((t, x, y, s)),
            Event::Click { t, x, y, right, down: true } => self.clicks.push(Click { t, up: t + 0.08, x, y, right }),
            Event::Click { t, right, down: false, .. } => {
                if let Some(c) = self.clicks.iter_mut().rev().find(|c| c.right == right) {
                    c.up = t.max(c.t + 0.04);
                }
            }
            Event::Key { t, label, special } => self.keys.push(Key { t, label, special }),
            Event::Typing { t, end, x, y } => self.typing.push(Typing { t, end, at: x.zip(y) }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_log_keeps_every_whole_line() {
        let text = "{\"k\":\"move\",\"t\":1,\"x\":0.5,\"y\":0.5}\n{\"k\":\"click\",\"t\":2,\"x\":0.1,\"y\":0.2,\"down\":true}\n{\"k\":\"click\",\"t\":2.3,\"x\":0.1,\"y\":0.2,\"down\":false}\n{\"k\":\"move\",\"t\":3,\"x\":0.";
        let log = Log::parse(text);
        assert_eq!(log.moves.len(), 1);
        assert_eq!(log.clicks[0].up, 2.3);
    }
}
