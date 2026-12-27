use crate::error::Result;
use crate::model::{
    AppSettings, ArtifactInfo, AutoCleanConfig, CleanEntryResult, CleanupHistoryEntry,
    CleanupHistoryRecord, DeleteMode, Exclusion, Item, ItemKind, ProfileBackupRecord,
    ProfileKeyBackup, ProjectFilter, ProjectRecord, ProjectSettings, Safety, ScanRoot,
};
use crate::rules::normalize_project_key;
use crate::safety::{canonical_clean, is_path_within, strip_verbatim_prefix};
use rusqlite::{params, Connection};
use std::collections::HashSet;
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
            PRAGMA busy_timeout = 5000;
            PRAGMA synchronous = NORMAL;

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
                artifacts_json TEXT NOT NULL DEFAULT '[]',
                marker_sig TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS project_settings (
                path TEXT PRIMARY KEY,
                never_clean INTEGER NOT NULL DEFAULT 0,
                hidden INTEGER NOT NULL DEFAULT 0,
                excluded INTEGER NOT NULL DEFAULT 0,
                size_limit_enabled INTEGER,
                size_limit_gb REAL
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
                delete_mode TEXT NOT NULL DEFAULT 'permanent',
                source TEXT NOT NULL DEFAULT 'manual'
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

            CREATE TABLE IF NOT EXISTS profile_backups (
                file_path TEXT PRIMARY KEY,
                is_global INTEGER NOT NULL DEFAULT 0,
                preset TEXT NOT NULL,
                file_existed INTEGER NOT NULL DEFAULT 1,
                keys_json TEXT NOT NULL,
                applied_at INTEGER NOT NULL
            );
            "#,
        )?;
        // Lightweight migrations for existing databases.
        let _ = conn.execute(
            "ALTER TABLE projects ADD COLUMN has_target INTEGER NOT NULL DEFAULT 1",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE projects ADD COLUMN marker_sig TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE cleanups ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE project_settings ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE project_settings ADD COLUMN excluded INTEGER NOT NULL DEFAULT 0",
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

    // --- Debug profile backups ---

    pub fn get_profile_backup(&self, file_path: &Path) -> Result<Option<ProfileBackupRecord>> {
        let key = normalize_project_key(file_path);
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT file_path, is_global, preset, file_existed, keys_json, applied_at
             FROM profile_backups WHERE file_path = ?1",
        )?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            let keys_json: String = row.get(4)?;
            let keys: Vec<ProfileKeyBackup> = serde_json::from_str(&keys_json).unwrap_or_default();
            Ok(Some(ProfileBackupRecord {
                file_path: row.get(0)?,
                is_global: row.get::<_, i64>(1)? != 0,
                preset: row.get(2)?,
                file_existed: row.get::<_, i64>(3)? != 0,
                keys,
                applied_at: row.get::<_, i64>(5)? as u64,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_profile_backup(&self, record: &ProfileBackupRecord) -> Result<()> {
        let key = normalize_project_key(Path::new(&record.file_path));
        let keys_json = serde_json::to_string(&record.keys)?;
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO profile_backups (file_path, is_global, preset, file_existed, keys_json, applied_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(file_path) DO UPDATE SET
               is_global = excluded.is_global,
               preset = excluded.preset,
               file_existed = excluded.file_existed,
               keys_json = excluded.keys_json,
               applied_at = excluded.applied_at",
            params![
                key,
                if record.is_global { 1 } else { 0 },
                record.preset,
                if record.file_existed { 1 } else { 0 },
                keys_json,
                record.applied_at as i64,
            ],
        )?;
        Ok(())
    }

    pub fn delete_profile_backup(&self, file_path: &Path) -> Result<()> {
        let key = normalize_project_key(file_path);
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "DELETE FROM profile_backups WHERE file_path = ?1",
            params![key],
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
        let start_with_windows = self
            .get_setting("start_with_windows")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(false);
        let start_minimized = self
            .get_setting("start_minimized")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(false);
        let data_dir = self.get_setting("data_dir")?.unwrap_or_else(|| {
            crate::cleaner::default_data_dir()
                .to_string_lossy()
                .to_string()
        });
        let rescue_mode = self
            .get_setting("rescue_mode")?
            .filter(|m| m == "base" || m == "inProject")
            .unwrap_or_else(|| "base".to_string());
        let rescue_base_dir = self.get_setting("rescue_base_dir")?.unwrap_or_default();
        let auto_clean = self
            .get_setting("auto_clean_config")?
            .and_then(|json| serde_json::from_str::<AutoCleanConfig>(&json).ok())
            .unwrap_or_default();
        Ok(AppSettings {
            theme,
            delete_mode,
            first_run_complete,
            close_to_tray,
            auto_watch,
            start_with_windows,
            start_minimized,
            data_dir,
            rescue_mode,
            rescue_base_dir,
            auto_clean,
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
        let mut stmt = conn.prepare("SELECT id, pattern FROM exclusions WHERE pattern = ?1")?;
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

    // --- Per-project settings (keyed by normalized path so rescans never lose them) ---

    pub fn list_project_settings(&self) -> Result<Vec<ProjectSettings>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT path, never_clean, hidden, excluded, size_limit_enabled, size_limit_gb FROM project_settings ORDER BY path",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ProjectSettings {
                path: row.get(0)?,
                never_clean: row.get::<_, i64>(1)? != 0,
                hidden: row.get::<_, i64>(2)? != 0,
                excluded: row.get::<_, i64>(3)? != 0,
                size_limit_enabled: row.get::<_, Option<i64>>(4)?.map(|v| v != 0),
                size_limit_gb: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_project_settings(&self, settings: &ProjectSettings) -> Result<ProjectSettings> {
        let key = normalize_project_key(Path::new(&settings.path));
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            r#"INSERT INTO project_settings (path, never_clean, hidden, excluded, size_limit_enabled, size_limit_gb)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6)
               ON CONFLICT(path) DO UPDATE SET
                 never_clean = excluded.never_clean,
                 hidden = excluded.hidden,
                 excluded = excluded.excluded,
                 size_limit_enabled = excluded.size_limit_enabled,
                 size_limit_gb = excluded.size_limit_gb"#,
            params![
                key,
                settings.never_clean as i64,
                settings.hidden as i64,
                settings.excluded as i64,
                settings.size_limit_enabled.map(|b| b as i64),
                settings.size_limit_gb,
            ],
        )?;
        Ok(ProjectSettings {
            path: key,
            never_clean: settings.never_clean,
            hidden: settings.hidden,
            excluded: settings.excluded,
            size_limit_enabled: settings.size_limit_enabled,
            size_limit_gb: settings.size_limit_gb,
        })
    }

    // --- Projects & Items (stable ID upserts) ---

    /// Returns saved project record + its `marker_sig` by target path, used for incremental scans.
    pub fn get_cached_project_by_target(
        &self,
        target_path: &Path,
    ) -> Result<Option<(ProjectRecord, String)>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let target_str = strip_verbatim_prefix(target_path)
            .to_string_lossy()
            .to_string();
        let mut stmt = conn.prepare(
            r#"SELECT id, root_path, name, target_path, shared_projects_json,
                      is_tauri, is_workspace, is_orphan, has_target, total_bytes,
                      last_modified, last_seen, in_use, in_use_reason, safety, artifacts_json, marker_sig
               FROM projects WHERE LOWER(target_path) = LOWER(?1)"#,
        )?;
        let mut rows = stmt.query(params![target_str])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let shared_json: String = row.get(4)?;
        let artifacts_json: String = row.get(15)?;
        let marker_sig: String = row.get(16)?;
        let proj_id = row.get::<_, i64>(0)? as u64;
        let mut proj = ProjectRecord {
            id: proj_id,
            root_path: PathBuf::from(row.get::<_, String>(1)?),
            name: row.get(2)?,
            target_path: PathBuf::from(row.get::<_, String>(3)?),
            shared_projects: serde_json::from_str(&shared_json).unwrap_or_default(),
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
            artifacts: serde_json::from_str(&artifacts_json).unwrap_or_default(),
        };

        let mut item_stmt = conn.prepare(
            r#"SELECT id, project_id, kind, path, bytes, modified, safety,
                      in_use, in_use_reason, note, profile, target_triple
               FROM items WHERE project_id = ?1 ORDER BY bytes DESC"#,
        )?;
        let item_rows = item_stmt.query_map(params![proj_id as i64], map_item_row)?;
        for ir in item_rows {
            proj.items.push(ir?);
        }
        Ok(Some((proj, marker_sig)))
    }

    /// Upserts a single project and its items in place, preserving existing project and item IDs.
    pub fn upsert_single_project_with_sig(
        &self,
        proj: &mut ProjectRecord,
        marker_sig: &str,
    ) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        upsert_project_stable_tx(&tx, proj, marker_sig)?;
        tx.commit()?;
        Ok(())
    }

    /// Updates only a project's `in_use` flag and reason (no sizing or timestamp churn).
    pub fn update_project_in_use(
        &self,
        project_id: u64,
        in_use: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE projects SET in_use = ?1, in_use_reason = ?2 WHERE id = ?3",
            params![in_use as i64, reason, project_id as i64],
        )?;
        Ok(())
    }

    /// Updates only an item's `in_use` flag and reason (no sizing or timestamp churn).
    pub fn update_item_in_use(
        &self,
        item_id: u64,
        in_use: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE items SET in_use = ?1, in_use_reason = ?2 WHERE id = ?3",
            params![in_use as i64, reason, item_id as i64],
        )?;
        Ok(())
    }

    /// Removes projects strictly under `root_path` whose `target_path` is NOT in `keep_targets`.
    /// Only called after a scan of `root_path` completed without cancellation or error.
    pub fn prune_projects_under_root_except(
        &self,
        root_path: &Path,
        keep_targets: &[PathBuf],
    ) -> Result<usize> {
        let root_clean =
            canonical_clean(root_path).unwrap_or_else(|_| strip_verbatim_prefix(root_path));
        let keep_keys: HashSet<String> = keep_targets
            .iter()
            .map(|p| normalize_project_key(p))
            .collect();

        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT id, root_path, target_path FROM projects")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                PathBuf::from(row.get::<_, String>(1)?),
                PathBuf::from(row.get::<_, String>(2)?),
            ))
        })?;
        let mut to_delete = Vec::new();
        for r in rows {
            let (id, proot, tpath) = r?;
            if is_path_within(&proot, &root_clean, true) {
                let tkey = normalize_project_key(&tpath);
                if !keep_keys.contains(&tkey) {
                    to_delete.push(id);
                }
            }
        }
        drop(stmt);

        let count = to_delete.len();
        for id in to_delete {
            conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        }
        Ok(count)
    }

    /// Upserts global Cargo cache items in place (preserving item IDs) and removes stale
    /// cache rows only when called after a completed (non-cancelled) cache scan.
    pub fn upsert_cache_items_stable(&self, cache_items: &mut [Item]) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;

        let mut keep_paths: HashSet<String> = HashSet::new();
        for item in cache_items.iter_mut() {
            let path_str = item.path.to_string_lossy().to_string();
            keep_paths.insert(normalize_project_key(&item.path));
            upsert_item_stable_tx(&tx, None, item, &path_str)?;
        }

        // Remove cache rows that no longer exist on disk
        let existing: Vec<(i64, String)> = {
            let mut s = tx.prepare("SELECT id, path FROM items WHERE project_id IS NULL")?;
            let r = s.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            r.filter_map(|x| x.ok()).collect()
        };
        for (id, p) in existing {
            if !keep_paths.contains(&normalize_project_key(Path::new(&p))) {
                tx.execute("DELETE FROM items WHERE id = ?1", params![id])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn replace_scan_results(
        &self,
        projects: &mut [ProjectRecord],
        cache_items: &mut [Item],
    ) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let mut keep_targets: HashSet<String> = HashSet::new();
        for proj in projects.iter_mut() {
            keep_targets.insert(normalize_project_key(&proj.target_path));
            upsert_project_stable_tx(&tx, proj, "")?;
        }
        let existing_projs: Vec<(i64, String)> = {
            let mut s = tx.prepare("SELECT id, target_path FROM projects")?;
            let r = s.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            r.filter_map(|x| x.ok()).collect()
        };
        for (id, tp) in existing_projs {
            if !keep_targets.contains(&normalize_project_key(Path::new(&tp))) {
                tx.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
            }
        }

        let mut keep_cache: HashSet<String> = HashSet::new();
        for item in cache_items.iter_mut() {
            let path_str = item.path.to_string_lossy().to_string();
            keep_cache.insert(normalize_project_key(&item.path));
            upsert_item_stable_tx(&tx, None, item, &path_str)?;
        }
        let existing_cache: Vec<(i64, String)> = {
            let mut s = tx.prepare("SELECT id, path FROM items WHERE project_id IS NULL")?;
            let r = s.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            r.filter_map(|x| x.ok()).collect()
        };
        for (id, p) in existing_cache {
            if !keep_cache.contains(&normalize_project_key(Path::new(&p))) {
                tx.execute("DELETE FROM items WHERE id = ?1", params![id])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Merges freshly scanned projects for a single root directory into the database
    /// using stable ID upserts without removing or rescanning projects under other scan roots.
    pub fn upsert_projects_for_root(
        &self,
        root_path: &Path,
        projects: &mut [ProjectRecord],
    ) -> Result<()> {
        let keep_targets: Vec<PathBuf> = projects.iter().map(|p| p.target_path.clone()).collect();
        {
            let mut conn = self.conn.lock().expect("db mutex poisoned");
            let tx = conn.transaction()?;
            for proj in projects.iter_mut() {
                upsert_project_stable_tx(&tx, proj, "")?;
            }
            tx.commit()?;
        }
        let _ = self.prune_projects_under_root_except(root_path, &keep_targets)?;
        Ok(())
    }

    /// Updates or inserts a single project record in place (preserving IDs).
    pub fn upsert_single_project(&self, proj: &mut ProjectRecord) -> Result<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        upsert_project_stable_tx(&tx, proj, "")?;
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
            if desc {
                ord.reverse()
            } else {
                ord
            }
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
            .query_row(params![item_id as i64], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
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
        self.record_cleanup_with_source(started_at, freed_bytes, delete_mode, "manual", entries)
    }

    pub fn record_cleanup_with_source(
        &self,
        started_at: u64,
        freed_bytes: u64,
        delete_mode: DeleteMode,
        source: &str,
        entries: &[CleanEntryResult],
    ) -> Result<i64> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO cleanups (started_at, freed_bytes, delete_mode, source) VALUES (?1, ?2, ?3, ?4)",
            params![
                started_at as i64,
                freed_bytes as i64,
                delete_mode.as_str(),
                source
            ],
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
            "SELECT id, started_at, freed_bytes, delete_mode, source FROM cleanups ORDER BY started_at DESC, id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
                DeleteMode::from_db_str(&row.get::<_, String>(3)?),
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, started_at, freed_bytes, delete_mode, source) = r?;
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
                source,
                entries,
            });
        }
        Ok(out)
    }
}

fn upsert_project_stable_tx(
    tx: &rusqlite::Transaction<'_>,
    proj: &mut ProjectRecord,
    marker_sig: &str,
) -> Result<()> {
    let target_str = strip_verbatim_prefix(&proj.target_path)
        .to_string_lossy()
        .to_string();
    let shared_json = serde_json::to_string(&proj.shared_projects)?;
    let artifacts_json = serde_json::to_string(&proj.artifacts)?;

    let existing_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM projects WHERE LOWER(target_path) = LOWER(?1)",
            params![target_str],
            |row| row.get(0),
        )
        .ok();

    let proj_id: u64 = if let Some(id) = existing_id {
        tx.execute(
            r#"UPDATE projects SET
                root_path = ?1,
                name = ?2,
                shared_projects_json = ?3,
                is_tauri = ?4,
                is_workspace = ?5,
                is_orphan = ?6,
                has_target = ?7,
                total_bytes = ?8,
                last_modified = ?9,
                last_seen = ?10,
                in_use = ?11,
                in_use_reason = ?12,
                safety = ?13,
                artifacts_json = ?14,
                marker_sig = CASE WHEN ?15 != '' THEN ?15 ELSE marker_sig END
               WHERE id = ?16"#,
            params![
                proj.root_path.to_string_lossy().to_string(),
                proj.name,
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
                marker_sig,
                id,
            ],
        )?;
        id as u64
    } else {
        tx.execute(
            r#"INSERT INTO projects (
                root_path, name, target_path, shared_projects_json,
                is_tauri, is_workspace, is_orphan, has_target, total_bytes,
                last_modified, last_seen, in_use, in_use_reason, safety, artifacts_json, marker_sig
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"#,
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
                marker_sig,
            ],
        )?;
        tx.last_insert_rowid() as u64
    };
    proj.id = proj_id;

    let mut keep_paths: HashSet<String> = HashSet::new();
    for item in proj.items.iter_mut() {
        let path_str = item.path.to_string_lossy().to_string();
        keep_paths.insert(normalize_project_key(&item.path));
        upsert_item_stable_tx(tx, Some(proj_id as i64), item, &path_str)?;
    }

    // Delete only items under this project that disappeared from disk.
    let existing_items: Vec<(i64, String)> = {
        let mut s = tx.prepare("SELECT id, path FROM items WHERE project_id = ?1")?;
        let r = s.query_map(params![proj_id as i64], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        r.filter_map(|x| x.ok()).collect()
    };
    for (id, p) in existing_items {
        if !keep_paths.contains(&normalize_project_key(Path::new(&p))) {
            tx.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        }
    }

    Ok(())
}

fn upsert_item_stable_tx(
    tx: &rusqlite::Transaction<'_>,
    project_id: Option<i64>,
    item: &mut Item,
    path_str: &str,
) -> Result<()> {
    let existing_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM items WHERE LOWER(path) = LOWER(?1)",
            params![path_str],
            |row| row.get(0),
        )
        .ok();

    let id = if let Some(eid) = existing_id {
        tx.execute(
            r#"UPDATE items SET
                project_id = ?1,
                kind = ?2,
                bytes = ?3,
                modified = ?4,
                safety = ?5,
                in_use = ?6,
                in_use_reason = ?7,
                note = ?8,
                profile = ?9,
                target_triple = ?10
               WHERE id = ?11"#,
            params![
                project_id,
                item.kind.as_str(),
                item.bytes as i64,
                item.last_modified as i64,
                item.safety.as_str(),
                item.in_use as i64,
                item.in_use_reason,
                item.note,
                item.profile,
                item.target_triple,
                eid,
            ],
        )?;
        eid as u64
    } else {
        tx.execute(
            r#"INSERT INTO items (
                project_id, kind, path, bytes, modified, safety,
                in_use, in_use_reason, note, profile, target_triple
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"#,
            params![
                project_id,
                item.kind.as_str(),
                path_str,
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
        tx.last_insert_rowid() as u64
    };
    item.id = id;
    item.project_id = project_id.map(|v| v as u64);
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
