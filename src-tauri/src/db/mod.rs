// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Index of projects, settings and saved styles. The project folders stay the source of truth,
//! so a lost database is rebuilt by scanning them.
use crate::core::model::Project;
use crate::error::Result;
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

const MIGRATIONS: [&str; 1] = ["
CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  duration REAL NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0, trashed_at INTEGER
);
CREATE INDEX projects_updated ON projects(updated_at DESC);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE styles (id TEXT PRIMARY KEY, name TEXT NOT NULL, style TEXT NOT NULL, created_at INTEGER NOT NULL);
"];

pub struct Db(Mutex<Connection>);

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub sample: bool,
    pub trashed_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedStyle {
    pub id: String,
    pub name: String,
    pub style: crate::core::model::Style,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Self::setup(Connection::open(path)?)
    }

    fn setup(mut c: Connection) -> Result<Db> {
        c.pragma_update(None, "journal_mode", "WAL")?;
        c.pragma_update(None, "synchronous", "NORMAL")?;
        let at: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?.max(0) as usize;
        for (i, m) in MIGRATIONS.iter().enumerate().skip(at) {
            let tx = c.transaction()?;
            tx.execute_batch(m)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Db(Mutex::new(c)))
    }

    pub fn put_project(&self, p: &Project) -> Result<()> {
        self.0.lock().execute(
            "INSERT INTO projects (id,name,created_at,updated_at,duration,width,height,sample) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET name=?2, updated_at=?4, duration=?5, width=?6, height=?7",
            params![p.id, p.name, p.created_at, p.updated_at, p.media.duration, p.media.width, p.media.height, p.sample],
        )?;
        Ok(())
    }

    pub fn projects(&self, trashed: bool) -> Result<Vec<Summary>> {
        let c = self.0.lock();
        let mut q = c.prepare_cached(
            "SELECT id,name,created_at,updated_at,duration,width,height,sample,trashed_at FROM projects
             WHERE (trashed_at IS NOT NULL) = ?1 ORDER BY created_at DESC",
        )?;
        let rows = q.query_map([trashed], |r| {
            Ok(Summary {
                id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, updated_at: r.get(3)?, duration: r.get(4)?,
                width: r.get(5)?, height: r.get(6)?, sample: r.get(7)?, trashed_at: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn trash(&self, id: &str, at: Option<i64>) -> Result<()> {
        self.0.lock().execute("UPDATE projects SET trashed_at=?2 WHERE id=?1", params![id, at])?;
        Ok(())
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        self.0.lock().execute("DELETE FROM projects WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().execute("INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", [key, value])?;
        Ok(())
    }

    pub fn styles(&self) -> Result<Vec<SavedStyle>> {
        let c = self.0.lock();
        let mut q = c.prepare_cached("SELECT id,name,style FROM styles ORDER BY created_at")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (id, name, style) = r?;
            if let Ok(style) = serde_json::from_str(&style) {
                out.push(SavedStyle { id, name, style });
            }
        }
        Ok(out)
    }

    pub fn put_style(&self, s: &SavedStyle, at: i64) -> Result<()> {
        self.0.lock().execute(
            "INSERT INTO styles VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET name=?2, style=?3",
            params![s.id, s.name, serde_json::to_string(&s.style)?, at],
        )?;
        Ok(())
    }

    pub fn delete_style(&self, id: &str) -> Result<()> {
        self.0.lock().execute("DELETE FROM styles WHERE id=?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Edit, Media, Style};

    #[test]
    fn projects_can_be_trashed_and_restored() {
        let db = Db::setup(Connection::open_in_memory().unwrap()).unwrap();
        let p = Project {
            version: 1, id: "a".into(), name: "Demo".into(), created_at: 1, updated_at: 1, sample: false,
            media: Media::default(), edit: Edit::whole(3.0),
        };
        db.put_project(&p).unwrap();
        db.trash("a", Some(5)).unwrap();
        assert!(db.projects(false).unwrap().is_empty());
        // Saving again must not bring a deleted project back.
        db.put_project(&p).unwrap();
        assert_eq!(db.projects(true).unwrap().len(), 1);
        db.trash("a", None).unwrap();
        assert_eq!(db.projects(false).unwrap()[0].name, "Demo");
    }

    #[test]
    fn styles_and_settings_round_trip() {
        let db = Db::setup(Connection::open_in_memory().unwrap()).unwrap();
        db.set("k", "1").unwrap();
        db.set("k", "2").unwrap();
        assert_eq!(db.get("k").unwrap().as_deref(), Some("2"));
        let s = SavedStyle { id: "s".into(), name: "Brand".into(), style: Style::default() };
        db.put_style(&s, 1).unwrap();
        assert_eq!(db.styles().unwrap(), [s]);
    }
}
