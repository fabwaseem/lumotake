// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Looks through a whole recording: for private information, and for time in which nothing happens.
use crate::core::events::Log;
use crate::core::model::{Aspect, Cover, Edit, Fit, Project};
use crate::core::private::{Area, Hit, Look, find, follow};
use crate::core::steps::{Moment, Act, Step, label, moments, title};
use crate::core::tidy::{self, Done, PICTURE_HZ, VOICE_HZ};
use crate::core::{align::RATE, wav::Pcm};
use crate::error::{AppError, Result};
use crate::platform::ocr::Reader;
use crate::preview::{Renderer, sound};
use crate::store;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const STEP: f64 = 0.2;

/// The recording without any styling, and without covers.
pub fn plain(p: &Project) -> Project {
    let mut p = p.clone();
    let mut style = p.edit.style.clone();
    (style.padding, style.radius, style.shadow, style.cursor.visible, style.webcam.visible) = (0.0, 0.0, 0.0, false, false);
    (style.aspect, style.fit, style.motion_blur) = (Aspect::Source, Fit::Fit, false);
    style.keys.visible = false;
    p.edit = Edit { style, ..Edit::whole(p.media.duration) };
    p
}

struct Eyes {
    r: Renderer,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl Eyes {
    fn open(dir: &Path, p: &Project, w: u32, h: u32) -> Result<Eyes> {
        let r = Renderer::open(dir, p, &Log::default())?;
        Ok(Eyes { r, w, h, rgba: vec![0; (w * h * 4) as usize] })
    }

    fn see(&mut self, t: f64) -> Result<Vec<u8>> {
        self.r.pixels(t, self.w, self.h, &mut self.rgba)?;
        Ok(self.rgba.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8) as u8).collect())
    }
}

/// How many pixels inside `a` differ enough to see.
fn changed(old: &[u8], new: &[u8], w: u32, h: u32, a: Area) -> usize {
    let at = |v: f64, n: u32| ((v * n as f64).max(0.0) as usize).min(n as usize);
    let (x0, x1) = (at(a.x, w), at(a.x + a.w, w));
    (at(a.y, h)..at(a.y + a.h, h))
        .map(|y| {
            let row = y * w as usize;
            old[row + x0..row + x1].iter().zip(&new[row + x0..row + x1]).filter(|(a, b)| a.abs_diff(**b) > 20).count()
        })
        .sum()
}

const ALL: Area = Area { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };

/// Find private information everywhere in the recording, also in parts that are cut out now.
pub fn private(dir: &Path, p: &Project, own: &[String], stop: &AtomicBool, tell: &mut dyn FnMut(f64)) -> Result<Vec<Cover>> {
    read_all(dir, &plain(p), own, stop, tell)
}

/// Small text is read far better when enlarged.
fn enlarged(p: &Project) -> (u32, u32) {
    let most = Reader::largest().min(4096) as f64;
    let (mw, mh) = (p.media.width.max(2) as f64, p.media.height.max(2) as f64);
    let k = (most / mw.max(mh)).min(2.0);
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(16);
    (even(mw * k), even(mh * k))
}

fn read_all(dir: &Path, p: &Project, own: &[String], stop: &AtomicBool, tell: &mut dyn FnMut(f64)) -> Result<Vec<Cover>> {
    let reader = Reader::new()?;
    let (w, h) = enlarged(p);
    let mut eyes = Eyes::open(dir, p, w, h)?;
    let n = (p.media.duration / STEP).ceil().max(1.0) as usize;
    let mut looks: Vec<Look> = Vec::with_capacity(n);
    let mut last: Option<Vec<u8>> = None;
    for i in 0..n {
        if stop.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled);
        }
        let t = i as f64 * STEP;
        let pic = eyes.see(t)?;
        let mut look = Look { t, ..Look::default() };
        match &last {
            Some(old) if changed(old, &pic, w, h, ALL) < 6 => look.hits = looks.last().map(|l| l.hits.clone()).unwrap_or_default(),
            old => {
                look.lines = reader.read(&pic, w, h)?;
                look.hits = find(&look.lines, own);
                // Text that did not change is still there, even when it was not recognised this time.
                if let (Some(old), Some(before)) = (old, looks.last()) {
                    let kept: Vec<Hit> = before
                        .hits
                        .iter()
                        .filter(|b| !look.hits.iter().any(|h| h.area.x < b.area.x + b.area.w && b.area.x < h.area.x + h.area.w && (h.area.y - b.area.y).abs() < b.area.h))
                        .filter(|b| changed(old, &pic, w, h, b.area) * 50 < ((b.area.w * w as f64) * (b.area.h * h as f64)) as usize)
                        .cloned()
                        .collect();
                    look.hits.extend(kept);
                }
                last = Some(pic);
            }
        }
        looks.push(look);
        tell((i + 1) as f64 / n as f64);
    }
    Ok(follow(&looks, p.media.duration))
}

/// How long after a click its ring looks best.
const RING: f64 = 0.12;

fn step(i: usize, m: &Moment, name: Option<&str>) -> Step {
    let shot = match m.act {
        Act::Click { typed: false, .. } => m.t + RING,
        Act::Key(_) => m.t + 0.5,
        _ => m.end,
    };
    Step { id: format!("s{i}"), at: m.at, shot, title: title(&m.act, name), note: String::new() }
}

/// Steps whose names are known already, so nothing has to be read.
pub fn named(log: &Log, names: &[&str]) -> Vec<Step> {
    moments(log).iter().enumerate().map(|(i, m)| step(i, m, names.get(i).copied())).collect()
}

/// The steps of the recording, each named after the words on what was used.
pub fn steps(dir: &Path, p: &Project, log: &Log, own: &[String], stop: &AtomicBool, tell: &mut dyn FnMut(f64)) -> Result<Vec<Step>> {
    // Without text recognition the steps are still right, only their names are general.
    let reader = Reader::new().ok();
    let (w, h) = enlarged(p);
    let mut seen = plain(p);
    // What is hidden in the picture must not come back in a name.
    seen.edit.covers = p.edit.covers.clone();
    let mut eyes = Eyes::open(dir, &seen, w, h)?;
    let all = moments(log);
    let mut out: Vec<Step> = Vec::new();
    for (i, m) in all.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled);
        }
        let name = match (&reader, m.place) {
            // Just before, because a click often makes the thing go away.
            (Some(r), Some(at)) => label(&r.read(&eyes.see((m.t - 0.05).max(0.0))?, w, h)?, at, own),
            _ => None,
        };
        out.push(step(i, m, name.as_deref()));
        tell((i + 1) as f64 / all.len() as f64);
    }
    Ok(out)
}

/// Loudness of the voice track, or nothing when there is none in use.
fn loudness(dir: &Path, p: &Project) -> Vec<f32> {
    if !p.media.has_mic || p.edit.audio.mic_muted {
        return Vec::new();
    }
    let mut mic = sound(dir, &p.media, store::MIC);
    let step = (RATE as f64 / VOICE_HZ) as usize;
    let mut buf = vec![0f32; step * 2 * 50];
    let n = (p.media.duration * VOICE_HZ) as usize;
    let mut out = Vec::with_capacity(n + 50);
    while out.len() < n {
        mic.read((out.len() * step) as i64, &mut buf);
        out.extend(buf.chunks(step * 2).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()));
    }
    out.truncate(n);
    out
}

/// Clips without the pauses and with the waits sped up.
pub fn tidy(dir: &Path, p: &Project, log: &Log, stop: &AtomicBool, tell: &mut dyn FnMut(f64)) -> Result<(Vec<crate::core::model::Clip>, Done)> {
    let voice = tidy::speech(&loudness(dir, p));
    let quiet = tidy::quiet(&voice, log, p.media.duration);
    // Pictures are only looked at where nothing else says that something happens.
    let (w, h) = (640, ((640.0 * p.media.height as f64 / p.media.width.max(1) as f64 / 2.0).round() as u32 * 2).clamp(16, 2000));
    let mut eyes = Eyes::open(dir, &plain(p), w, h)?;
    let total: f64 = quiet.iter().map(|q| q.1 - q.0).sum();
    let mut seen = 0.0;
    let mut moves: Vec<f64> = Vec::new();
    for q in &quiet {
        let mut before = eyes.see(q.0)?;
        let mut t = q.0 + 1.0 / PICTURE_HZ;
        while t < q.1 {
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::Cancelled);
            }
            let now = eyes.see(t)?;
            // A blinking text cursor is not worth waiting for; a spinner is.
            if changed(&before, &now, w, h, ALL) > 30 {
                moves.push(t);
            }
            before = now;
            t += 1.0 / PICTURE_HZ;
        }
        seen += q.1 - q.0;
        tell(seen / total.max(1e-6));
    }
    let spans = tidy::plan(&quiet, log, |a, b| {
        let i = moves.partition_point(|m| *m < a);
        moves.get(i).is_some_and(|m| *m <= b + 1e-6)
    });
    Ok(tidy::apply(&p.edit.clips, &spans))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Private, Take};
    use crate::core::{takes, timeline::Timeline};
    use crate::store::Library;

    /// One generated recording for everything that needs a real video file.
    #[test]
    fn hides_tidies_and_joins_a_real_recording() {
        let root = std::env::temp_dir().join(format!("lumotake-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = Library::open(root.clone()).unwrap();
        let mut p = crate::sample::create(&lib).unwrap();
        let dir = lib.dir(&p.id).unwrap();
        let go = AtomicBool::new(false);

        let found = private(&dir, &p, &["Launch plan".into()], &go, &mut |_| {}).unwrap();
        let mail: Vec<_> = found.iter().filter(|c| c.kind == Private::Email).collect();
        assert_eq!(mail.len(), 1, "{found:?}");
        assert!(mail[0].start == 0.0 && mail[0].end >= p.media.duration - 0.01, "{mail:?}");
        assert!(!mail[0].hint.contains("trailhead"));
        assert!(found.iter().any(|c| c.kind == Private::Word));
        assert!(found.iter().all(|c| matches!(c.kind, Private::Email | Private::Word)), "{found:?}");

        // Read the covered picture the same way: nothing of it is left.
        p.edit.covers = found.clone();
        let mut covered = plain(&p);
        covered.edit.covers = found;
        assert_eq!(read_all(&dir, &covered, &["Launch plan".into()], &go, &mut |_| {}).unwrap(), []);

        // Dead time goes, every click stays.
        let log = lib.full_log(&p).unwrap();
        let (clips, done) = tidy(&dir, &p, &log, &go, &mut |_| {}).unwrap();
        let tl = Timeline::new(&clips);
        eprintln!("tidy: {done:?} {:.2} s", tl.duration());
        assert!(done.cut + done.sped > 0 && tl.duration() < p.media.duration);
        assert!(log.clicks.iter().all(|c| clips.iter().any(|k| c.t > k.start && c.t < k.end && k.speed == 1.0)));

        // A second recording takes the place of 4 to 6 seconds.
        let t = crate::sample::create(&lib).unwrap();
        let name = lib.adopt(&p.id, &t.id).unwrap();
        let names = steps(&dir, &p, &log, &[], &go, &mut |_| {}).unwrap();
        eprintln!("steps: {:?}", names.iter().map(|s| (s.at, &s.title)).collect::<Vec<_>>());
        assert_eq!(names[0].title, "Click \"Add a task\"");
        assert_eq!(names[3].title, "Click \"Write the release notes\"", "a check box is named by the text beside it");
        assert!(names.iter().any(|s| s.title.starts_with("Fill in")) && names.iter().any(|s| s.title == "Click \"Save\""));
        p.edit.steps = names.clone();
        let out = root.join("out");
        std::fs::create_dir(&out).unwrap();
        let g = crate::guide::write(&dir, &p, &log, &out, &go, &mut |_| {}).unwrap();
        let page = std::fs::read_to_string(g.join("index.html")).unwrap();
        assert_eq!(page.matches("<img ").count(), names.len());
        assert!(g.join(format!("images/step-{:02}.jpg", names.len())).is_file());

        let take = Take { dir: name, len: 3.0, width: t.media.width, height: t.media.height, ..Take::default() };
        let before = p.clone();
        takes::replace(&mut p.media, &mut p.edit, takes::Piece::plain(take), vec![], 4.0, 6.0);
        let mut joined = Eyes::open(&dir, &{ let mut q = plain(&p); q.edit.clips = p.edit.clips.clone(); q }, 640, 360).unwrap();
        let mut old = Eyes::open(&dir, &plain(&before), 640, 360).unwrap();
        for (now, then) in [(3.0, 3.0), (4.5, 0.5), (6.5, 2.5), (8.0, 7.0), (12.0, 11.0), (4.5, 0.5)] {
            let (a, b) = (joined.see(now).unwrap(), old.see(then).unwrap());
            assert!(changed(&a, &b, 640, 360, ALL) < 40, "{now} should look like {then}");
        }
        drop((joined, old));
        lib.release(&p.id, &t.id).unwrap();
        assert_eq!(lib.load(&t.id).unwrap().id, t.id);
        let _ = std::fs::remove_dir_all(root);
    }
}
