// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Decides what may be stored about the keyboard. Plain typing is reduced to "typing happened".

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyFact {
    Shortcut(String),
    Special(String),
    Typing,
}

#[derive(Default, Clone, Debug)]
pub struct KeyFilter {
    ctrl: bool,
    alt: bool,
    alt_gr: bool,
    shift: bool,
    win: bool,
    held: Option<u16>,
}

const CTRL: [u16; 3] = [0x11, 0xA2, 0xA3];
const SHIFT: [u16; 3] = [0x10, 0xA0, 0xA1];
const ALT: [u16; 3] = [0x12, 0xA4, 0xA5];
const WIN: [u16; 2] = [0x5B, 0x5C];

impl KeyFilter {
    /// `extended` marks the right-hand Alt and Ctrl keys.
    pub fn key(&mut self, vk: u16, down: bool, extended: bool) -> Option<KeyFact> {
        if CTRL.contains(&vk) {
            self.ctrl = down;
            return None;
        }
        if ALT.contains(&vk) {
            self.alt = down;
            // Windows sends AltGr as left Ctrl plus right Alt.
            self.alt_gr = down && (extended || vk == 0xA5) && self.ctrl;
            return None;
        }
        if SHIFT.contains(&vk) {
            self.shift = down;
            return None;
        }
        if WIN.contains(&vk) {
            self.win = down;
            return None;
        }
        if !down {
            if self.held == Some(vk) {
                self.held = None;
            }
            return None;
        }
        let repeat = self.held == Some(vk);
        self.held = Some(vk);

        let special = special_name(vk);
        let modified = self.win || ((self.ctrl || self.alt) && !self.alt_gr);
        if modified {
            let name = special.map(str::to_owned).or_else(|| plain_name(vk))?;
            return (!repeat).then(|| {
                let mut s = String::new();
                for (on, n) in [(self.ctrl, "Ctrl"), (self.win, "Win"), (self.alt, "Alt"), (self.shift, "Shift")] {
                    if on {
                        s.push_str(n);
                        s.push('+');
                    }
                }
                KeyFact::Shortcut(s + &name)
            });
        }
        match special {
            // Editing keys are part of typing.
            Some("Space" | "Backspace" | "Delete") => Some(KeyFact::Typing),
            Some(n) if !repeat => {
                Some(KeyFact::Special(if self.shift { format!("Shift+{n}") } else { n.to_owned() }))
            }
            Some(_) => None,
            None => plain_name(vk).map(|_| KeyFact::Typing),
        }
    }
}

fn plain_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x60..=0x69 => char::from(b'0' + (vk - 0x60) as u8).to_string(),
        0x6A => "*".into(),
        0x6B | 0xBB => "+".into(),
        0x6D | 0xBD => "-".into(),
        0x6E | 0xBE => ".".into(),
        0x6F | 0xBF => "/".into(),
        0xBA => ";".into(),
        0xBC => ",".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC | 0xE2 => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => return None,
    })
}

fn special_name(vk: u16) -> Option<&'static str> {
    const F: [&str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
    Some(match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "PrintScreen",
        0x2E => "Delete",
        0x70..=0x7B => F[(vk - 0x70) as usize],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(f: &mut KeyFilter, vk: u16) -> Option<KeyFact> {
        let r = f.key(vk, true, false);
        f.key(vk, false, false);
        r
    }

    #[test]
    fn a_typed_password_leaves_no_characters() {
        let mut f = KeyFilter::default();
        f.key(0xA0, true, false);
        assert_eq!(press(&mut f, 0x50), Some(KeyFact::Typing));
        f.key(0xA0, false, false);
        for vk in [0x41, 0x53, 0x31, 0xBA, 0x20, 0x08, 0xDE, 0x65] {
            assert_eq!(press(&mut f, vk), Some(KeyFact::Typing));
        }
    }

    #[test]
    fn alt_gr_characters_count_as_typing() {
        let mut f = KeyFilter::default();
        f.key(0xA2, true, false);
        f.key(0xA5, true, true);
        assert_eq!(press(&mut f, 0x45), Some(KeyFact::Typing));
        f.key(0xA5, false, true);
        f.key(0xA2, false, false);
        assert_eq!(press(&mut f, 0x45), Some(KeyFact::Typing));
    }

    #[test]
    fn shortcuts_are_named_once() {
        let mut f = KeyFilter::default();
        f.key(0xA2, true, false);
        f.key(0xA0, true, false);
        assert_eq!(f.key(0x50, true, false), Some(KeyFact::Shortcut("Ctrl+Shift+P".into())));
        assert_eq!(f.key(0x50, true, false), None);
        f.key(0x50, false, false);
        f.key(0xA0, false, false);
        f.key(0xA2, false, false);
        assert_eq!(press(&mut f, 0x0D), Some(KeyFact::Special("Enter".into())));
    }
}
