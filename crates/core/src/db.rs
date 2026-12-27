use crate::error::Result;
use crate::model::{
    AppSettings, ArtifactInfo, CleanEntryResult, CleanupHistoryEntry, CleanupHistoryRecord,
    DeleteMode, Exclusion, Item, ItemKind, ProjectFilter, ProjectRecord, Safety, ScanRoot,
};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;

            CREATE TABLE IF NOT EXISTS scan_roots (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                enabled INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS exclusions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                pattern TEXT NOT NULL UNIQUE
            );

            CREATE TABLE IF NOT EXISTS projects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                root_path TEXT NOT NULL,
                name TEXT NOT NULL,
                target_path TEXT NOT NULL UNIQUE,
                shared_projects_json TEXT NOT NULL DEFAULT '[]',
                is_tauri INTEGER NOT NULL DEFAULT 0,
                is_workspace INTEGER NOT NULL DEFAULT 0,
                is_orphan INTEGER NOT NULL DEFAULT 0,
                has_target INTEGER NOT NULL DEFAULT 1,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                last_modified INTEGER NOT NULL DEFAULT 0,
                last_seen INTEGER NOT NULL DEFAULT 0,
                in_use INTEGER NOT NULL DEFAULT 0,
                in_use_reason TEXT,
                safety TEXT NOT NULL DEFAULT 'slowRebuild',
                artifacts_json TEXT NOT NULL DEFAULT '[]'
            );

            CREATE TABLE IF NOT EXISTS items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                bytes INTEGER NOT NULL DEFAULT 0,
                modified INTEGER NOT NULL DEFAULT 0,
                safety TEXT NOT NULL,
                in_use INTEGER NOT NULL DEFAULT 0,
                in_use_reason TEXT,
                note TEXT NOT NULL DEFAULT '',
                profile TEXT,
                target_triple TEXT
            );

            CREATE TABLE IF NOT EXISTS cleanups (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                started_at INTEGER NOT NULL,
                freed_bytes INTEGER NOT NULL DEFAULT 0,
                delete_mode TEXT NOT NULL DEFAULT 'permanent'
            );

            CREATE TABLE IF NOT EXISTS cleanup_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                cleanup_id INTEGER NOT NULL REFERENCES cleanups(id) ON DELETE CASCADE,
                path TEXT NOT NULL,
                bytes INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                message TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        // Lightweight migration for existing databases created before `has_target` was added.
        let _ = conn.execute(
            "ALTER TABLE projects ADD COLUMN has_target INTEGER NOT NULL DEFAULT 1",
            [],
        );
        Ok(())
    }

    // --- Settings ---

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn load_settings(&self, cargo_home: PathBuf, rustup_home: PathBuf) -> Result<AppSettings> {
        let theme = self
            .get_setting("theme")?
            .unwrap_or_else(|| "system".to_string());
        let delete_mode = self
            .get_setting("delete_mode")?
            .map(|s| DeleteMode::from_db_str(&s))
            .unwrap_or(DeleteMode::Permanent);
        let first_run_complete = self
            .get_setting("first_run_complete")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(false);
        let close_to_tray = self
            .get_setting("close_to_tray")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(true);
        let auto_watch = self
            .get_setting("auto_watch")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(true);
        Ok(AppSettings {
            theme,
            delete_mode,
            first_run_complete,
            close_to_tray,
            auto_watch,
            cargo_home,
            rustup_home,
        })
    }

    // --- Scan roots ---

    pub fn list_scan_roots(&self) -> Result<Vec<ScanRoot>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT id, path, enabled FROM scan_roots ORDER BY path")?;
        let rows = stmt.query_map([], |row| {
            Ok(ScanRoot {
                id: row.get(0)?,
                path: PathBuf::from(row.get::<_, String>(1)?),
                enabled: row.get::<_, i64>(2)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_scan_root(&self, path: &Path) -> Result<ScanRoot> {
        let p = path.to_string_lossy().to_string();
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT OR IGNORE INTO scan_roots (path, enabled) VALUES (?1, 1)",
            params![p],
        )?;
        let mut stmt = conn.prepare("SELECT id, path, enabled FROM scan_roots WHERE path = ?1")?;
        let root = stmt.query_row(params![p], |row| {
            Ok(ScanRoot {
                id: row.get(0)?,
                path: PathBuf::from(row.get::<_, String>(1)?),
                enabled: row.get::<_, i64>(2)? != 0,
            })
        })?;
        Ok(root)
    }

    pub fn remove_scan_root(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM scan_roots WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_scan_root_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE scan_roots SET enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    // --- Exclusions ---

    pub fn list_exclusions(&self) -> Result<Vec<Exclusion>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT id, pattern FROM exclusions ORDER BY pattern")?;
        let rows = stmt.query_map([], |row| {
            Ok(Exclusion {
                id: row.get(0)?,
                pattern: row.get(1)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_exclusion(&self, pattern: &str) -> Result<Exclusion> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT OR IGNORE INTO exclusions (pattern) VALUES (?1)",
            params![pattern.trim()],
        )?;
        let mut stmt =
            conn.prepare("SELECT id, pattern FROM exclusions WHERE pattern = ?1")?;
        let ex = stmt.query_row(params![pattern.trim()], |row| {
            Ok(Exclusion {
                id: row.get(0)?,
                pattern: row.get(1)?,
            })
        })?;
        Ok(ex)
    }

    pub fn remove_exclusion(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM exclusions WHERE id = ?1", params![id])?;
        Ok(())
    }

    // --- Projects & Items ---

    pub fn replace_scan_results(
        &self,
        projects: &mut [ProjectRecord],
        cache_items: &mut [Item],
    ) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM items", [])?;
        tx.execute("DELETE FROM projects", [])?;

        for proj in projects.iter_mut() {
            let shared_json = serde_json::to_string(&proj.shared_projects)?;
            let artifacts_json = serde_json::to_string(&proj.artifacts)?;
            tx.execute(
                r#"INSERT INTO projects (
                    root_path, name, target_path, shared_projects_json,
                    is_tauri, is_workspace, is_orphan, has_target, total_bytes,
                    last_modified, last_seen, in_use, in_use_reason, safety, artifacts_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"#,
                params![
                    proj.root_path.to_string_lossy().to_string(),
                    proj.name,
                    proj.target_path.to_string_lossy().to_string(),
                    shared_json,
                    proj.is_tauri as i64,
                    proj.is_workspace as i64,
                    proj.is_orphan as i64,
                    proj.has_target as i64,
                    proj.total_bytes as i64,
                    proj.last_modified as i64,
                    proj.last_seen as i64,
                    proj.in_use as i64,
                    proj.in_use_reason,
                    proj.safety.as_str(),
                    artifacts_json,
                ],
            )?;
            let proj_id = tx.last_insert_rowid() as u64;
            proj.id = proj_id;

            for item in proj.items.iter_mut() {
                tx.execute(
                    r#"INSERT OR REPLACE INTO items (
                        project_id, kind, path, bytes, modified, safety,
                        in_use, in_use_reason, note, profile, target_triple
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"#,
                    params![
                        proj_id as i64,
                        item.kind.as_str(),
                        item.path.to_string_lossy().to_string(),
                        item.bytes as i64,
                        item.last_modified as i64,
                        item.safety.as_str(),
                        item.in_use as i64,
                        item.in_use_reason,
                        item.note,
                        item.profile,
                        item.target_triple,
                    ],
                )?;
                item.id = tx.last_insert_rowid() as u64;
                item.project_id = Some(proj_id);
            }
        }

        for item in cache_items.iter_mut() {
            tx.execute(
                r#"INSERT OR REPLACE INTO items (
                    project_id, kind, path, bytes, modified, safety,
                    in_use, in_use_reason, note, profile, target_triple
                ) VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"#,
                params![
                    item.kind.as_str(),
                    item.path.to_string_lossy().to_string(),
                    item.bytes as i64,
                    item.last_modified as i64,
                    item.safety.as_str(),
                    item.in_use as i64,
                    item.in_use_reason,
                    item.note,
                    item.profile,
                    item.target_triple,
                ],
            )?;
            item.id = tx.last_insert_rowid() as u64;
            item.project_id = None;
        }

        tx.commit()?;
        Ok(())
    }

    /// Merges freshly scanned projects for a single root directory into the database
    /// without removing or rescanning projects discovered under other scan roots.
    pub fn upsert_projects_for_root(
        &self,
        root_path: &Path,
        projects: &mut [ProjectRecord],
    ) -> Result<()> {
        let root_prefix = {
            let s = crate::safety::strip_verbatim_prefix(root_path)
                .to_string_lossy()
                .to_string();
            let sep = std::path::MAIN_SEPARATOR_STR;
            if s.ends_with(sep) { s } else { format!("{s}{sep}") }
        };

        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;

        // Remove stale entries that belonged strictly to this root before reinserting fresh ones.
        tx.execute(
            "DELETE FROM projects WHERE LOWER(root_path) = LOWER(?1) OR LOWER(root_path) LIKE LOWER(?2) || '%'",
            params![
                crate::safety::strip_verbatim_prefix(root_path).to_string_lossy().to_string(),
                root_prefix,
            ],
        )?;

        for proj in projects.iter_mut() {
            upsert_project_tx(&tx, proj)?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Updates or inserts a single project record (used by the live folder watcher).
    pub fn upsert_single_project(&self, proj: &mut ProjectRecord) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        upsert_project_tx(&tx, proj)?;
        tx.commit()?;
        Ok(())
    }

    /// Removes projects belonging to a deleted or disabled scan root.
    pub fn remove_projects_under_root(&self, root_path: &Path) -> Result<()> {
        let root_clean = crate::safety::strip_verbatim_prefix(root_path)
            .to_string_lossy()
            .to_string();
        let sep = std::path::MAIN_SEPARATOR_STR;
        let root_prefix = if root_clean.ends_with(sep) {
            root_clean.clone()
        } else {
            format!("{root_clean}{sep}")
        };
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "DELETE FROM projects WHERE LOWER(root_path) = LOWER(?1) OR LOWER(root_path) LIKE LOWER(?2) || '%'",
            params![root_clean, root_prefix],
        )?;
        Ok(())
    }

    pub fn list_projects(&self, filter: &ProjectFilter) -> Result<Vec<ProjectRecord>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            r#"SELECT id, root_path, name, target_path, shared_projects_json,
                      is_tauri, is_workspace, is_orphan, has_target, total_bytes,
                      last_modified, last_seen, in_use, in_use_reason, safety, artifacts_json
               FROM projects"#,
        )?;
        let rows = stmt.query_map([], |row| {
            let shared_json: String = row.get(4)?;
            let artifacts_json: String = row.get(15)?;
            let shared_projects: Vec<PathBuf> =
                serde_json::from_str(&shared_json).unwrap_or_default();
            let artifacts: Vec<ArtifactInfo> =
                serde_json::from_str(&artifacts_json).unwrap_or_default();
            Ok(ProjectRecord {
                id: row.get::<_, i64>(0)? as u64,
                root_path: PathBuf::from(row.get::<_, String>(1)?),
                name: row.get(2)?,
                target_path: PathBuf::from(row.get::<_, String>(3)?),
                shared_projects,
                is_tauri: row.get::<_, i64>(5)? != 0,
                is_workspace: row.get::<_, i64>(6)? != 0,
                is_orphan: row.get::<_, i64>(7)? != 0,
                has_target: row.get::<_, i64>(8)? != 0,
                total_bytes: row.get::<_, i64>(9)? as u64,
                last_modified: row.get::<_, i64>(10)? as u64,
                last_seen: row.get::<_, i64>(11)? as u64,
                in_use: row.get::<_, i64>(12)? != 0,
                in_use_reason: row.get(13)?,
                safety: Safety::from_db_str(&row.get::<_, String>(14)?),
                items: Vec::new(),
                artifacts,
            })
        })?;

        let mut projects = Vec::new();
        for r in rows {
            projects.push(r?);
        }

        // Load items grouped by project_id
        let mut item_stmt = conn.prepare(
            r#"SELECT id, project_id, kind, path, bytes, modified, safety,
                      in_use, in_use_reason, note, profile, target_triple
               FROM items WHERE project_id IS NOT NULL ORDER BY bytes DESC"#,
        )?;
        let item_rows = item_stmt.query_map([], map_item_row)?;
        let mut all_items = Vec::new();
        for r in item_rows {
            all_items.push(r?);
        }

        for proj in &mut projects {
            proj.items = all_items
                .iter()
                .filter(|i| i.project_id == Some(proj.id))
                .cloned()
                .collect();
        }

        // Apply filters
        if let Some(ref q) = filter.query {
            let ql = q.trim().to_lowercase();
            if !ql.is_empty() {
                projects.retain(|p| {
                    p.name.to_lowercase().contains(&ql)
                        || p.root_path.to_string_lossy().to_lowercase().contains(&ql)
                        || p.target_path.to_string_lossy().to_lowercase().contains(&ql)
                });
            }
        }
        if let Some(s) = filter.safety {
            projects.retain(|p| p.safety == s || p.items.iter().any(|i| i.safety == s));
        }
        if filter.only_tauri {
            projects.retain(|p| p.is_tauri);
        }
        if filter.only_orphan {
            projects.retain(|p| p.is_orphan);
        }
        if filter.hide_in_use {
            projects.retain(|p| !p.in_use);
        }

        // Apply sort
        let sort_by = filter.sort_by.as_deref().unwrap_or("size");
        let desc = filter.sort_desc;
        projects.sort_by(|a, b| {
            let ord = match sort_by {
                "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                "modified" => a.last_modified.cmp(&b.last_modified),
                "safety" => a.safety.cmp(&b.safety),
                _ => a.total_bytes.cmp(&b.total_bytes),
            };
            if desc { ord.reverse() } else { ord }
        });

        Ok(projects)
    }

    pub fn get_project(&self, project_id: u64) -> Result<Option<ProjectRecord>> {
        let all = self.list_projects(&ProjectFilter::default())?;
        Ok(all.into_iter().find(|p| p.id == project_id))
    }

    pub fn list_cache_items(&self) -> Result<Vec<Item>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            r#"SELECT id, project_id, kind, path, bytes, modified, safety,
                      in_use, in_use_reason, note, profile, target_triple
               FROM items WHERE project_id IS NULL ORDER BY bytes DESC"#,
        )?;
        let rows = stmt.query_map([], map_item_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_items_by_ids(&self, ids: &[u64]) -> Result<Vec<Item>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            r#"SELECT id, project_id, kind, path, bytes, modified, safety,
                      in_use, in_use_reason, note, profile, target_triple
               FROM items WHERE id = ?1"#,
        )?;
        let mut out = Vec::new();
        for id in ids {
            let mut rows = stmt.query(params![*id as i64])?;
            if let Some(row) = rows.next()? {
                out.push(map_item_row(row)?);
            }
        }
        Ok(out)
    }

    pub fn delete_item_record(&self, item_id: u64) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        // Get item path and project_id before deleting
        let mut stmt = conn.prepare("SELECT path, project_id FROM items WHERE id = ?1")?;
        let found: Option<(String, Option<i64>)> = stmt
            .query_row(params![item_id as i64], |row| Ok((row.get(0)?, row.get(1)?)))
            .ok();
        drop(stmt);

        conn.execute("DELETE FROM items WHERE id = ?1", params![item_id as i64])?;

        // Also remove any child items whose path started with the deleted directory path
        if let Some((path, proj_id)) = found {
            let sep = std::path::MAIN_SEPARATOR_STR;
            let prefix = if path.ends_with(sep) {
                path.clone()
            } else {
                format!("{path}{sep}")
            };
            conn.execute(
                "DELETE FROM items WHERE path LIKE ?1 || '%'",
                params![prefix],
            )?;
            if let Some(pid) = proj_id {
                // Recompute project total from remaining top-level items (exclude incremental when parent exists)
                let rem: Vec<Item> = {
                    let mut s = conn.prepare(
                        r#"SELECT id, project_id, kind, path, bytes, modified, safety,
                                  in_use, in_use_reason, note, profile, target_triple
                           FROM items WHERE project_id = ?1"#,
                    )?;
                    let r = s.query_map(params![pid], map_item_row)?;
                    r.filter_map(|x| x.ok()).collect()
                };
                if rem.is_empty() {
                    conn.execute(
                        "UPDATE projects SET total_bytes = 0, safety = 'keep', has_target = 0 WHERE id = ?1",
                        params![pid],
                    )?;
                } else {
                    let total = crate::sizing::deduplicated_total_bytes(&rem);
                    conn.execute(
                        "UPDATE projects SET total_bytes = ?1 WHERE id = ?2",
                        params![total as i64, pid],
                    )?;
                }
            }
        }
        Ok(())
    }

    // --- Cleanup history ---

    pub fn record_cleanup(
        &self,
        started_at: u64,
        freed_bytes: u64,
        delete_mode: DeleteMode,
        entries: &[CleanEntryResult],
    ) -> Result<i64> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO cleanups (started_at, freed_bytes, delete_mode) VALUES (?1, ?2, ?3)",
            params![started_at as i64, freed_bytes as i64, delete_mode.as_str()],
        )?;
        let cleanup_id = tx.last_insert_rowid();
        for entry in entries {
            tx.execute(
                "INSERT INTO cleanup_entries (cleanup_id, path, bytes, status, message)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    cleanup_id,
                    entry.path.to_string_lossy().to_string(),
                    entry.bytes as i64,
                    entry.status.as_str(),
                    entry.message,
                ],
            )?;
        }
        tx.commit()?;
        Ok(cleanup_id)
    }

    pub fn list_cleanup_history(&self) -> Result<Vec<CleanupHistoryRecord>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, started_at, freed_bytes, delete_mode FROM cleanups ORDER BY started_at DESC, id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
                DeleteMode::from_db_str(&row.get::<_, String>(3)?),
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, started_at, freed_bytes, delete_mode) = r?;
            let mut estmt = conn.prepare(
                "SELECT path, bytes, status, message FROM cleanup_entries WHERE cleanup_id = ?1 ORDER BY id",
            )?;
            let erows = estmt.query_map(params![id], |er| {
                Ok(CleanupHistoryEntry {
                    path: PathBuf::from(er.get::<_, String>(0)?),
                    bytes: er.get::<_, i64>(1)? as u64,
                    status: er.get(2)?,
                    message: er.get(3)?,
                })
            })?;
            let mut entries = Vec::new();
            for e in erows {
                entries.push(e?);
            }
            out.push(CleanupHistoryRecord {
                id,
                started_at,
                freed_bytes,
                delete_mode,
                entries,
            });
        }
        Ok(out)
    }
}

fn upsert_project_tx(tx: &rusqlite::Transaction<'_>, proj: &mut ProjectRecord) -> Result<()> {
    let target_str = proj.target_path.to_string_lossy().to_string();
    tx.execute(
        "DELETE FROM projects WHERE target_path = ?1",
        params![target_str],
    )?;

    let shared_json = serde_json::to_string(&proj.shared_projects)?;
    let artifacts_json = serde_json::to_string(&proj.artifacts)?;
    tx.execute(
        r#"INSERT INTO projects (
            root_path, name, target_path, shared_projects_json,
            is_tauri, is_workspace, is_orphan, has_target, total_bytes,
            last_modified, last_seen, in_use, in_use_reason, safety, artifacts_json
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"#,
        params![
            proj.root_path.to_string_lossy().to_string(),
            proj.name,
            target_str,
            shared_json,
            proj.is_tauri as i64,
            proj.is_workspace as i64,
            proj.is_orphan as i64,
            proj.has_target as i64,
            proj.total_bytes as i64,
            proj.last_modified as i64,
            proj.last_seen as i64,
            proj.in_use as i64,
            proj.in_use_reason,
            proj.safety.as_str(),
            artifacts_json,
        ],
    )?;
    let proj_id = tx.last_insert_rowid() as u64;
    proj.id = proj_id;

    for item in proj.items.iter_mut() {
        tx.execute(
            r#"INSERT OR REPLACE INTO items (
                project_id, kind, path, bytes, modified, safety,
                in_use, in_use_reason, note, profile, target_triple
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"#,
            params![
                proj_id as i64,
                item.kind.as_str(),
                item.path.to_string_lossy().to_string(),
                item.bytes as i64,
                item.last_modified as i64,
                item.safety.as_str(),
                item.in_use as i64,
                item.in_use_reason,
                item.note,
                item.profile,
                item.target_triple,
            ],
        )?;
        item.id = tx.last_insert_rowid() as u64;
        item.project_id = Some(proj_id);
    }
    Ok(())
}

fn map_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: row.get::<_, i64>(0)? as u64,
        project_id: row.get::<_, Option<i64>>(1)?.map(|v| v as u64),
        kind: ItemKind::from_db_str(&row.get::<_, String>(2)?),
        path: PathBuf::from(row.get::<_, String>(3)?),
        bytes: row.get::<_, i64>(4)? as u64,
        last_modified: row.get::<_, i64>(5)? as u64,
        safety: Safety::from_db_str(&row.get::<_, String>(6)?),
        in_use: row.get::<_, i64>(7)? != 0,
        in_use_reason: row.get(8)?,
        note: row.get(9)?,
        profile: row.get(10)?,
        target_triple: row.get(11)?,
    })
}
