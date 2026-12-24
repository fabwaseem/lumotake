// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::core::mix::Mixer;
use crate::core::model::Project;
use crate::db::Db;
use crate::error::{AppError, Result};
use crate::platform::shared::Shared;
use crate::platform::{qpc, synthetic};
use crate::preview::Open;
use crate::recorder::{Monitor, Session};
use crate::settings::Settings;
use crate::store::Library;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Generated devices used by the automated tests. Never present in release builds.
pub struct Rig {
    pub epoch: i64,
    pub _stage: synthetic::Stage,
}

pub struct App {
    pub data: PathBuf,
    pub db: Db,
    pub settings: Mutex<Settings>,
    pub library: Mutex<Library>,
    pub session: Mutex<Option<Session>>,
    /// Set while a recording is being prepared, counted down or saved.
    pub busy: AtomicBool,
    pub cancel_countdown: AtomicBool,
    pub monitor: Monitor,
    pub open: Mutex<Option<Open>>,
    pub mixer: Mutex<Option<Mixer>>,
    /// Newest version of the open project that is not on disk yet.
    pub dirty: Mutex<Option<Project>>,
    /// The project before the last new take, and that take's id.
    pub replaced: Mutex<Option<(Project, String)>>,
    pub job: Mutex<Option<Arc<AtomicBool>>>,
    pub last_export: Mutex<Option<PathBuf>>,
    pub rig: Option<Rig>,
    /// Where preview pictures are handed to the page.
    pub shared: Shared,
}

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute())
}

impl App {
    pub fn start(default_data: PathBuf, videos: PathBuf) -> Result<App> {
        let data = env_dir("LUMOTAKE_DATA_DIR").unwrap_or(default_data);
        std::fs::create_dir_all(&data)?;
        let db = Db::open(&data.join("lumotake.db"))?;
        let mut settings: Settings = db.get("settings")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        settings.sanitize();
        let root = match (&settings.library, std::env::var_os("LUMOTAKE_DATA_DIR")) {
            (Some(l), _) => l.clone(),
            (None, Some(_)) => data.join("library"),
            (None, None) => videos.join("Lumotake"),
        };
        // A missing drive must not stop the app from opening.
        let library = Library::open(root).or_else(|e| {
            tracing::warn!("library folder is not available: {e}");
            Library::open(data.join("library"))
        })?;
        let rig = (cfg!(debug_assertions) && std::env::var_os("LUMOTAKE_TEST_RIG").is_some()).then(|| {
            let epoch = qpc();
            Rig { epoch, _stage: synthetic::Stage::open(epoch, false) }
        });
        let app = App {
            db, settings: Mutex::new(settings), library: Mutex::new(library), session: Mutex::default(),
            busy: AtomicBool::new(false), cancel_countdown: AtomicBool::new(false), monitor: Monitor::default(),
            open: Mutex::default(), mixer: Mutex::default(), dirty: Mutex::default(), replaced: Mutex::default(), job: Mutex::default(), last_export: Mutex::default(), rig, data, shared: Shared::default(),
        };
        app.sync_index()?;
        Ok(app)
    }

    pub fn lib(&self) -> Library {
        self.library.lock().clone()
    }

    pub fn epoch(&self) -> Option<i64> {
        self.rig.as_ref().map(|r| r.epoch)
    }

    /// Match the index to the folders that really exist, and empty old deletions.
    pub fn sync_index(&self) -> Result<()> {
        let lib = self.lib();
        let known = self.db.projects(false)?;
        let ids = lib.ids();
        for id in &ids {
            if !known.iter().any(|k| k.id == *id) {
                match lib.load(id) {
                    Ok(p) => {
                        self.db.put_project(&p)?;
                        self.db.trash(id, None)?;
                    }
                    Err(e) => tracing::warn!("skipped project {id}: {e}"),
                }
            }
        }
        for k in known.iter().filter(|k| !ids.contains(&k.id)) {
            self.db.forget(&k.id)?;
        }
        let month = crate::store::now() - 30 * 86_400_000;
        for t in self.db.projects(true)?.iter().filter(|t| t.trashed_at.is_some_and(|a| a < month)) {
            lib.purge(&t.id)?;
            self.db.forget(&t.id)?;
        }
        Ok(())
    }

    pub fn save_settings(&self, mut s: Settings) -> Result<()> {
        s.sanitize();
        self.db.set("settings", &serde_json::to_string(&s)?)?;
        *self.settings.lock() = s;
        Ok(())
    }

    /// Write pending edits. Called by the autosave thread and before anything that reads files.
    pub fn flush(&self) -> Result<()> {
        let Some(p) = self.dirty.lock().take() else { return Ok(()) };
        if let Err(e) = self.lib().save(&p) {
            // Keep the edits so the next attempt can still save them.
            self.dirty.lock().get_or_insert(p);
            return Err(e);
        }
        self.db.put_project(&p)
    }

    pub fn with_open<T>(&self, id: &str, f: impl FnOnce(&mut Open) -> Result<T>) -> Result<T> {
        let mut o = self.open.lock();
        match o.as_mut() {
            Some(o) if o.project.id == id => f(o),
            _ => Err(AppError::invalid("That project is not open. Go back to the library and open it again.")),
        }
    }
}
