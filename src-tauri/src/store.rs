// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Project folders on disk.
use crate::core::events::Log;
use crate::core::model::Project;
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCREEN: &str = "screen.mp4";
pub const WEBCAM: &str = "webcam.mp4";
pub const MIC: &str = "mic.wav";
pub const SYSTEM: &str = "system.wav";
pub const EVENTS: &str = "events.jsonl";
pub const THUMB: &str = "thumb.jpg";
const PROJECT: &str = "project.json";
const MARKER: &str = "recording.json";
const TRASH: &str = ".deleted";

/// Far above any real project, and small enough that a planted file cannot fill the memory.
const MAX_PROJECT: u64 = 64 << 20;
/// About twelve hours of constant pointer movement.
const MAX_EVENTS: u64 = 512 << 20;

fn read_text(p: &Path, limit: u64) -> std::io::Result<String> {
    if fs::metadata(p)?.len() > limit {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the file is too large"));
    }
    fs::read_to_string(p)
}

/// Name of the crash-safe file used while recording.
pub fn raw(name: &str) -> String {
    format!("{name}.part")
}

/// Written when a recording starts and removed when it is safely finished.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub name: String,
    pub started_at: i64,
    pub label: String,
    pub pointer_scale: f64,
    pub width: u32,
    pub height: u32,
    pub pid: u32,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{:x}-{:04x}", now(), (std::process::id() ^ N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37)) & 0xffff)
}

#[derive(Clone, Debug)]
pub struct Library(pub PathBuf);

impl Library {
    pub fn open(root: PathBuf) -> Result<Library> {
        fs::create_dir_all(&root)?;
        Ok(Library(root))
    }

    /// Folder for a project id coming from the interface, which must be a plain name.
    pub fn dir(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(AppError::invalid("That project id is not valid."));
        }
        Ok(self.0.join(id))
    }

    pub fn load(&self, id: &str) -> Result<Project> {
        let dir = self.dir(id)?;
        let text = read_text(&dir.join(PROJECT), MAX_PROJECT).or_else(|_| read_text(&dir.join("project.json.bak"), MAX_PROJECT)).map_err(|_| {
            AppError::invalid("This project's files are missing. If you moved the library folder, set its location in Settings.")
        })?;
        let mut p: Project = serde_json::from_str(&text).or_else(|e| {
            read_text(&dir.join("project.json.bak"), MAX_PROJECT).ok().and_then(|b| serde_json::from_str(&b).ok()).ok_or(e)
        })?;
        p.id = id.to_owned();
        // Folder names come from a file that anything could have changed.
        if p.media.takes.iter().flat_map(|t| [t.dir.as_str(), t.heard().0]).any(|d| !d.is_empty() && self.dir(d).is_err()) {
            return Err(AppError::invalid("This project's list of takes is damaged."));
        }
        let m = &p.media;
        if !(0.0..=172_800.0).contains(&m.duration) || m.width > 16_384 || m.height > 16_384 {
            return Err(AppError::invalid("This project's file is damaged: its length or size is not possible."));
        }
        p.edit.sanitize(p.media.duration);
        Ok(p)
    }

    /// Write beside the old file and swap, keeping the previous version as a backup.
    pub fn save(&self, p: &Project) -> Result<()> {
        let dir = self.dir(&p.id)?;
        let (to, tmp, bak) = (dir.join(PROJECT), dir.join("project.json.tmp"), dir.join("project.json.bak"));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(serde_json::to_string_pretty(p)?.as_bytes())?;
        f.sync_all()?;
        drop(f);
        if to.exists() {
            fs::copy(&to, &bak)?;
        }
        fs::rename(&tmp, &to)?;
        Ok(())
    }

    pub fn log(&self, id: &str) -> Result<Log> {
        Ok(Log::parse(&read_text(&self.dir(id)?.join(EVENTS), MAX_EVENTS).unwrap_or_default()))
    }

    /// The joined log of every take in the project.
    pub fn full_log(&self, p: &Project) -> Result<Log> {
        let dir = self.dir(&p.id)?;
        let mut logs = std::collections::HashMap::new();
        for part in crate::core::takes::parts(&p.media) {
            let text = read_text(&dir.join(&part.take.dir).join(EVENTS), MAX_EVENTS).unwrap_or_default();
            logs.entry(part.take.dir).or_insert_with(|| Log::parse(&text));
        }
        Ok(crate::core::takes::join(&p.media, &logs))
    }

    /// Move a finished recording into another project as one of its takes. Returns the folder name.
    pub fn adopt(&self, id: &str, take: &str) -> Result<String> {
        let name = format!("take-{take}");
        fs::rename(self.dir(take)?, self.dir(id)?.join(&name))?;
        Ok(name)
    }

    pub fn release(&self, id: &str, take: &str) -> Result<()> {
        fs::rename(self.dir(id)?.join(format!("take-{take}")), self.dir(take)?)?;
        Ok(())
    }

    pub fn ids(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(&self.0) else { return Vec::new() };
        rd.flatten()
            .filter(|e| e.path().join(PROJECT).is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| self.dir(n).is_ok())
            .collect()
    }

    /// Recordings that never finished, except one that is running now.
    pub fn unfinished(&self) -> Vec<(String, Marker)> {
        let Ok(rd) = fs::read_dir(&self.0) else { return Vec::new() };
        rd.flatten()
            .filter_map(|e| {
                let id = e.file_name().into_string().ok()?;
                let m: Marker = serde_json::from_str(&read_text(&e.path().join(MARKER), MAX_PROJECT).ok()?).ok()?;
                (m.pid != std::process::id()).then_some((id, m))
            })
            .collect()
    }

    pub fn mark(&self, id: &str, m: &Marker) -> Result<()> {
        fs::write(self.dir(id)?.join(MARKER), serde_json::to_string(m)?)?;
        Ok(())
    }

    pub fn unmark(&self, id: &str) -> Result<()> {
        let f = self.dir(id)?.join(MARKER);
        if f.exists() {
            fs::remove_file(f)?;
        }
        Ok(())
    }

    pub fn trash(&self, id: &str) -> Result<()> {
        let bin = self.0.join(TRASH);
        fs::create_dir_all(&bin)?;
        fs::rename(self.dir(id)?, bin.join(id))?;
        Ok(())
    }

    pub fn restore(&self, id: &str) -> Result<()> {
        let to = self.dir(id)?;
        fs::rename(self.0.join(TRASH).join(id), to)?;
        Ok(())
    }

    /// Permanently remove a deleted project. Only ever touches the deleted folder.
    pub fn purge(&self, id: &str) -> Result<()> {
        self.dir(id)?;
        let d = self.0.join(TRASH).join(id);
        if d.is_dir() {
            fs::remove_dir_all(d)?;
        }
        Ok(())
    }

    /// Remove an unfinished recording the user chose to discard.
    pub fn discard(&self, id: &str) -> Result<()> {
        let d = self.dir(id)?;
        if d.join(MARKER).is_file() {
            fs::remove_dir_all(d)?;
        }
        Ok(())
    }

    pub fn size(&self, id: &str) -> u64 {
        self.dir(id).map_or(0, |d| dir_size(&d))
    }
}

pub fn dir_size(d: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(d) else { return 0 };
    // Asking the file, not the folder: the folder's sizes stay old while a file is being written.
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink())).map(|e| fs::metadata(e.path()).map_or(0, |m| if m.is_dir() { dir_size(&e.path()) } else { m.len() })).sum()
}

/// Copy a folder, reporting bytes. `step` returns false to cancel. A link inside could lead anywhere,
/// even back to itself, so the copy stops there instead of following it.
pub fn copy_dir(from: &Path, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    if fs::symlink_metadata(from)?.is_symlink() {
        let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        return Err(AppError::invalid(format!("\"{name}\" in the library is a link to another place, so nothing was changed. Move the link away and try again.")));
    }
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() || e.file_type()?.is_symlink() {
            copy_dir(&src, &dst, step)?;
        } else {
            let n = fs::copy(&src, &dst)?;
            if !step(n) {
                return Err(AppError::Cancelled);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Edit, Media};

    fn lib(tag: &str) -> Library {
        let d = std::env::temp_dir().join(format!("lumotake-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        Library::open(d).unwrap()
    }

    fn project(id: &str) -> Project {
        Project {
            version: 1, id: id.into(), name: "Demo".into(), created_at: 1, updated_at: 1, sample: false,
            media: Media { duration: 5.0, width: 100, height: 100, ..Media::default() }, edit: Edit::whole(5.0),
        }
    }

    #[test]
    fn ids_cannot_leave_the_library() {
        let l = lib("ids");
        for bad in ["..", "a/b", "a\\b", "", "C:", ".deleted", "a b"] {
            assert!(l.dir(bad).is_err(), "{bad} was accepted");
        }
        assert!(l.dir(&new_id()).is_ok());
        let _ = fs::remove_dir_all(l.0);
    }

    #[test]
    fn a_damaged_project_falls_back_to_the_backup() {
        let l = lib("bak");
        fs::create_dir_all(l.dir("p1").unwrap()).unwrap();
        let mut p = project("p1");
        l.save(&p).unwrap();
        p.name = "Second".into();
        l.save(&p).unwrap();
        fs::write(l.dir("p1").unwrap().join(PROJECT), "{\"version\":1,").unwrap();
        assert_eq!(l.load("p1").unwrap().name, "Demo");
        let _ = fs::remove_dir_all(l.0);
    }

    #[test]
    fn hostile_project_files_are_refused() {
        let l = lib("hostile");
        let dir = l.dir("p1").unwrap();
        fs::create_dir_all(&dir).unwrap();
        for (w, d) in [(100, 1e300), (100, -1.0), (4_000_000_000, 5.0)] {
            let mut p = project("p1");
            (p.media.width, p.media.duration) = (w, d);
            l.save(&p).unwrap();
            assert!(l.load("p1").is_err(), "{w} {d}");
        }
        // A file that claims to be huge is not read. It is sparse, so it takes no room here.
        fs::File::create(dir.join(PROJECT)).unwrap().set_len(MAX_PROJECT + 1).unwrap();
        fs::remove_file(dir.join("project.json.bak")).unwrap();
        assert!(l.load("p1").is_err());
        let mut p = project("p1");
        p.media.takes.push(crate::core::model::Take { dir: "..\\..\\secret".into(), ..Default::default() });
        l.save(&p).unwrap();
        assert!(l.load("p1").is_err());
        let _ = fs::remove_dir_all(l.0);
    }

    #[test]
    fn copying_never_follows_a_link_out_of_the_library() {
        let l = lib("link");
        let (inside, outside) = (l.0.join("p1"), l.0.join("outside"));
        fs::create_dir_all(&inside).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("private.txt"), "x").unwrap();
        // A junction needs no administrator rights, unlike a symbolic link.
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(inside.join("j")).arg(&outside).output().unwrap().status.success());
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, inside.join("j")).unwrap();
        assert_eq!(dir_size(&inside), 0);
        assert!(copy_dir(&inside, &l.0.join("copy"), &mut |_| true).is_err());
        assert!(!l.0.join("copy").join("j").exists());
        assert!(outside.join("private.txt").exists());
        let _ = fs::remove_dir_all(l.0);
    }

    #[test]
    fn deleting_can_be_undone_and_purge_only_hits_deleted() {
        let l = lib("trash");
        fs::create_dir_all(l.dir("p1").unwrap()).unwrap();
        l.save(&project("p1")).unwrap();
        l.purge("p1").unwrap();
        assert!(l.load("p1").is_ok());
        l.trash("p1").unwrap();
        assert!(l.load("p1").is_err());
        l.restore("p1").unwrap();
        assert!(l.load("p1").is_ok());
        l.discard("p1").unwrap();
        assert!(l.load("p1").is_ok(), "discard must not touch finished projects");
        let _ = fs::remove_dir_all(l.0);
    }
}
