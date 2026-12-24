// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The text of a written guide: a web page and the same as Markdown. Everything from a recording is escaped.
use std::fmt::Write as _;

const CSS: &str = "body{margin:0;background:#fff;color:#1b1d1e;font:17px/1.55 'Segoe UI',system-ui,sans-serif}main{max-width:880px;margin:0 auto;padding:56px 24px 96px}h1{font-size:34px;line-height:1.2;margin:0 0 40px;letter-spacing:-.01em}ol{list-style:none;margin:0;padding:0;counter-reset:s}li{counter-increment:s;margin:0 0 52px}h2{font-size:20px;line-height:1.35;margin:0 0 6px;display:flex;gap:14px}h2:before{content:counter(s);color:#6a7073;min-width:1.2em;font-variant-numeric:tabular-nums}p{margin:0 0 6px 34px;white-space:pre-line}img{display:block;width:100%;height:auto;margin-top:14px;border:1px solid #dfe2e3;border-radius:6px}@media(prefers-color-scheme:dark){body{background:#161819;color:#eceeee}h2:before{color:#9aa1a4}img{border-color:#2d3133}}@media print{main{padding:0}li{break-inside:avoid}}";

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// Text that Markdown would read as markup is escaped.
fn md(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if "\\`*_[]<>#|!".contains(c) {
            o.push('\\');
        }
        o.push(c);
        o
    })
}

pub fn file_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '-' } else { c }).take(80).collect();
    let n = n.trim_matches([' ', '.']).to_owned();
    if n.is_empty() { "Recording".into() } else { n }
}

pub fn pages(name: &str, steps: &[(String, String, String)]) -> (String, String) {
    let mut page = format!("<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{0}</title>\n<style>{CSS}</style>\n<main>\n<h1>{0}</h1>\n<ol>\n", html(name));
    let mut text = format!("# {}\n", md(name));
    for (i, (title, note, pic)) in steps.iter().enumerate() {
        let (n, t) = (i + 1, html(title));
        let p = if note.is_empty() { String::new() } else { format!("<p>{}</p>\n", html(note)) };
        let _ = write!(page, "<li>\n<h2>{t}</h2>\n{p}<img src=\"{pic}\" alt=\"Step {n}: {t}\">\n</li>\n");
        let _ = write!(text, "\n## {n}. {}\n\n", md(title));
        if !note.is_empty() {
            let _ = write!(text, "{}\n\n", md(note));
        }
        let _ = writeln!(text, "![Step {n}: {}]({pic})", md(title));
    }
    page.push_str("</ol>\n</main>\n</html>\n");
    (page, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_a_recording_cannot_add_markup() {
        let evil = "<img src=x onerror=alert(1)>\"'&".to_owned();
        let (page, text) = pages(&evil, &[(evil.clone(), evil.clone(), "images/step-01.jpg".into())]);
        assert!(!page.contains("<img src=x") && !page.contains("onerror=alert(1)>\""), "{page}");
        assert_eq!(page.matches("<img ").count(), 1);
        assert!(text.contains("\\<img src=x"));
        assert_eq!(file_name("a/b:c?. "), "a-b-c-");
        assert_eq!(file_name("..."), "Recording");
    }
}
