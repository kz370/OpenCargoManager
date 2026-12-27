use crate::cache::{resolve_cargo_home, resolve_rustup_home, scan_cargo_cache};
use crate::cleaner::{build_plan, rescue_artifacts, run_plan, StoredPlan};
use crate::db::Database;
use crate::discovery::{discover_targets, scan_and_size_targets};
use crate::error::{CoreError, Result};
use crate::model::{
    AppSettings, CleanEntryResult, CleanPlan, CleanupHistoryRecord, CleanupSummary, DeleteMode,
    DiskUsageBreakdown, Exclusion, Item, ProjectFilter, ProjectRecord, RescueResult, Safety,
    ScanDoneEvent, ScanProgressEvent, ScanRoot, ToolchainInfo,
};
use crate::safety::ProcessMonitor;
use crate::toolchains::list_toolchains;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// High-level coordinator combining discovery, sizing, cache inspection, toolchains,
/// SQLite persistence, and plan-verified deletion.
pub struct Engine {
    db: Arc<Database>,
    cargo_home: PathBuf,
    rustup_home: PathBuf,
    cancel_flag: Arc<AtomicBool>,
    next_plan_id: AtomicU64,
    plans: Mutex<HashMap<u64, StoredPlan>>,
}

impl Engine {
    pub fn open(db_path: &Path) -> Result<Self> {
        let db = Arc::new(Database::open(db_path)?);
        Ok(Self {
            db,
            cargo_home: resolve_cargo_home(),
            rustup_home: resolve_rustup_home(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            next_plan_id: AtomicU64::new(1),
            plans: Mutex::new(HashMap::new()),
        })
    }

    pub fn open_with_homes(
        db: Database,
        cargo_home: PathBuf,
        rustup_home: PathBuf,
    ) -> Self {
        Self {
            db: Arc::new(db),
            cargo_home,
            rustup_home,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            next_plan_id: AtomicU64::new(1),
            plans: Mutex::new(HashMap::new()),
        }
    }

    pub fn default_db_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("OpenCargoManager")
            .join("ocm.db")
    }

    pub fn cargo_home(&self) -> &Path {
        &self.cargo_home
    }

    pub fn rustup_home(&self) -> &Path {
        &self.rustup_home
    }

    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel_flag)
    }

    pub fn cancel_scan(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
    }

    // --- Settings / Roots / Exclusions ---

    pub fn get_settings(&self) -> Result<AppSettings> {
        self.db
            .load_settings(self.cargo_home.clone(), self.rustup_home.clone())
    }

    pub fn set_theme(&self, theme: &str) -> Result<()> {
        self.db.set_setting("theme", theme)
    }

    pub fn set_delete_mode(&self, mode: DeleteMode) -> Result<()> {
        self.db.set_setting("delete_mode", mode.as_str())
    }

    pub fn set_first_run_complete(&self, complete: bool) -> Result<()> {
        self.db
            .set_setting("first_run_complete", if complete { "true" } else { "false" })
    }

    pub fn set_close_to_tray(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("close_to_tray", if enabled { "true" } else { "false" })
    }

    pub fn set_auto_watch(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("auto_watch", if enabled { "true" } else { "false" })
    }

    pub fn list_scan_roots(&self) -> Result<Vec<ScanRoot>> {
        self.db.list_scan_roots()
    }

    pub fn add_scan_root(&self, path: &Path) -> Result<ScanRoot> {
        self.db.add_scan_root(path)
    }

    pub fn remove_scan_root(&self, id: i64) -> Result<()> {
        if let Ok(roots) = self.db.list_scan_roots() {
            if let Some(root) = roots.into_iter().find(|r| r.id == id) {
                let _ = self.db.remove_projects_under_root(&root.path);
            }
        }
        self.db.remove_scan_root(id)
    }

    pub fn set_scan_root_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        self.db.set_scan_root_enabled(id, enabled)
    }

    /// Scans a single folder and merges/upserts its discovered projects into SQLite
    /// without wiping or rescanning any other configured scan roots.
    pub fn scan_single_root<FP, FI>(
        &self,
        root: &Path,
        mut on_progress: FP,
        mut on_item: FI,
    ) -> Result<ScanDoneEvent>
    where
        FP: FnMut(ScanProgressEvent),
        FI: FnMut(&ProjectRecord),
    {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let start = Instant::now();

        let exclusions: Vec<String> = self
            .db
            .list_exclusions()?
            .into_iter()
            .map(|e| e.pattern)
            .collect();

        let (discovered, warnings) = match discover_targets(
            &[root.to_path_buf()],
            &exclusions,
            &self.cancel_flag,
            &mut on_progress,
        ) {
            Ok(res) => res,
            Err(CoreError::Cancelled) => {
                return Ok(ScanDoneEvent {
                    projects: 0,
                    cache_items: 0,
                    total_bytes: 0,
                    cancelled: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                    warnings: vec!["Scan cancelled by user.".into()],
                });
            }
            Err(e) => return Err(e),
        };

        let monitor = ProcessMonitor::new();
        let mut projects = match scan_and_size_targets(
            discovered,
            &monitor,
            &self.cancel_flag,
            &mut on_item,
        ) {
            Ok(p) => p,
            Err(CoreError::Cancelled) => {
                return Ok(ScanDoneEvent {
                    projects: 0,
                    cache_items: 0,
                    total_bytes: 0,
                    cancelled: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                    warnings: vec!["Scan cancelled by user.".into()],
                });
            }
            Err(e) => return Err(e),
        };

        self.db.upsert_projects_for_root(root, &mut projects)?;

        let total_bytes: u64 = projects.iter().map(|p| p.total_bytes).sum();
        Ok(ScanDoneEvent {
            projects: projects.len(),
            cache_items: 0,
            total_bytes,
            cancelled: false,
            duration_ms: start.elapsed().as_millis() as u64,
            warnings,
        })
    }

    /// Targeted single-project refresh for filesystem watcher events.
    /// Walks up from `changed_path` to find its owning project folder, re-analyzes ONLY
    /// that project (never rescanning sibling folders), and upserts it into SQLite.
    pub fn refresh_project_path(&self, changed_path: &Path) -> Result<Option<ProjectRecord>> {
        let Some(project_dir) = find_project_root_from_event(changed_path) else {
            return Ok(None);
        };
        if crate::safety::is_reparse_or_symlink(&project_dir) {
            return Ok(None);
        }

        let exclusions: Vec<String> = self
            .db
            .list_exclusions()?
            .into_iter()
            .map(|e| e.pattern)
            .collect();
        let never_cancel = AtomicBool::new(false);
        let (discovered, _) =
            discover_targets(&[project_dir], &exclusions, &never_cancel, |_| {})?;
        let Some(target) = discovered.into_iter().next() else {
            return Ok(None);
        };
        let monitor = ProcessMonitor::new();
        let mut sized = scan_and_size_targets(vec![target], &monitor, &never_cancel, |_| {})?;
        if let Some(mut record) = sized.pop() {
            self.db.upsert_single_project(&mut record)?;
            return Ok(Some(record));
        }
        Ok(None)
    }

    pub fn list_exclusions(&self) -> Result<Vec<Exclusion>> {
        self.db.list_exclusions()
    }

    pub fn add_exclusion(&self, pattern: &str) -> Result<Exclusion> {
        self.db.add_exclusion(pattern)
    }

    pub fn remove_exclusion(&self, id: i64) -> Result<()> {
        self.db.remove_exclusion(id)
    }

    // --- Scanning ---

    pub fn run_scan<FP, FI>(
        &self,
        override_roots: Option<Vec<PathBuf>>,
        mut on_progress: FP,
        mut on_item: FI,
    ) -> Result<ScanDoneEvent>
    where
        FP: FnMut(ScanProgressEvent),
        FI: FnMut(&ProjectRecord),
    {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let start = Instant::now();

        let roots: Vec<PathBuf> = match override_roots {
            Some(r) => r,
            None => self
                .db
                .list_scan_roots()?
                .into_iter()
                .filter(|r| r.enabled)
                .map(|r| r.path)
                .collect(),
        };

        let exclusions: Vec<String> = self
            .db
            .list_exclusions()?
            .into_iter()
            .map(|e| e.pattern)
            .collect();

        let (discovered, warnings) =
            match discover_targets(&roots, &exclusions, &self.cancel_flag, &mut on_progress) {
                Ok(res) => res,
                Err(CoreError::Cancelled) => {
                    return Ok(ScanDoneEvent {
                        projects: 0,
                        cache_items: 0,
                        total_bytes: 0,
                        cancelled: true,
                        duration_ms: start.elapsed().as_millis() as u64,
                        warnings: vec!["Scan cancelled by user.".into()],
                    });
                }
                Err(e) => return Err(e),
            };

        on_progress(ScanProgressEvent {
            phase: "sizing".into(),
            scanned_dirs: discovered.len() as u64,
            found_projects: discovered.len() as u64,
            current_path: "Inspecting Cargo build outputs…".into(),
        });

        let monitor = ProcessMonitor::new();
        let mut projects = match scan_and_size_targets(
            discovered,
            &monitor,
            &self.cancel_flag,
            &mut on_item,
        ) {
            Ok(p) => p,
            Err(CoreError::Cancelled) => {
                return Ok(ScanDoneEvent {
                    projects: 0,
                    cache_items: 0,
                    total_bytes: 0,
                    cancelled: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                    warnings: vec!["Scan cancelled by user.".into()],
                });
            }
            Err(e) => return Err(e),
        };

        on_progress(ScanProgressEvent {
            phase: "cache".into(),
            scanned_dirs: projects.len() as u64,
            found_projects: projects.len() as u64,
            current_path: self.cargo_home.to_string_lossy().to_string(),
        });

        let mut cache_items = match scan_cargo_cache(&self.cargo_home, &monitor, &self.cancel_flag)
        {
            Ok(c) => c,
            Err(CoreError::Cancelled) => {
                return Ok(ScanDoneEvent {
                    projects: projects.len(),
                    cache_items: 0,
                    total_bytes: 0,
                    cancelled: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                    warnings: vec!["Scan cancelled by user.".into()],
                });
            }
            Err(e) => return Err(e),
        };

        self.db
            .replace_scan_results(&mut projects, &mut cache_items)?;

        let build_total: u64 = projects.iter().map(|p| p.total_bytes).sum();
        let cache_total: u64 = cache_items.iter().map(|i| i.bytes).sum();

        Ok(ScanDoneEvent {
            projects: projects.len(),
            cache_items: cache_items.len(),
            total_bytes: build_total.saturating_add(cache_total),
            cancelled: false,
            duration_ms: start.elapsed().as_millis() as u64,
            warnings,
        })
    }

    // --- Queries ---

    pub fn list_projects(&self, filter: &ProjectFilter) -> Result<Vec<ProjectRecord>> {
        self.db.list_projects(filter)
    }

    pub fn get_project(&self, project_id: u64) -> Result<Option<ProjectRecord>> {
        self.db.get_project(project_id)
    }

    pub fn list_cache_items(&self) -> Result<Vec<Item>> {
        self.db.list_cache_items()
    }

    pub fn list_toolchains(&self) -> Vec<ToolchainInfo> {
        let never_cancel = AtomicBool::new(false);
        list_toolchains(&self.rustup_home, &never_cancel)
    }

    pub fn get_breakdown(&self, include_toolchains: bool) -> Result<DiskUsageBreakdown> {
        let projects = self.db.list_projects(&ProjectFilter::default())?;
        let cache = self.db.list_cache_items()?;

        let build_output_bytes: u64 = projects.iter().map(|p| p.total_bytes).sum();
        let mut registry_bytes = 0u64;
        let mut git_bytes = 0u64;
        let mut safe_bytes = 0u64;

        for p in &projects {
            for item in &p.items {
                if item.safety == Safety::Safe && !item.in_use {
                    safe_bytes = safe_bytes.saturating_add(item.bytes);
                }
            }
        }

        for item in &cache {
            match item.kind {
                crate::model::ItemKind::RegistryIndex
                | crate::model::ItemKind::RegistryCache
                | crate::model::ItemKind::RegistrySrc => {
                    registry_bytes = registry_bytes.saturating_add(item.bytes);
                }
                crate::model::ItemKind::GitDb | crate::model::ItemKind::GitCheckout => {
                    git_bytes = git_bytes.saturating_add(item.bytes);
                }
                _ => {}
            }
            if item.safety == Safety::Safe && !item.in_use {
                safe_bytes = safe_bytes.saturating_add(item.bytes);
            }
        }

        let toolchain_bytes = if include_toolchains {
            self.list_toolchains()
                .into_iter()
                .filter_map(|t| t.bytes)
                .sum()
        } else {
            0
        };

        let total_bytes = build_output_bytes
            .saturating_add(registry_bytes)
            .saturating_add(git_bytes)
            .saturating_add(toolchain_bytes);

        Ok(DiskUsageBreakdown {
            total_bytes,
            build_output_bytes,
            registry_bytes,
            git_bytes,
            toolchain_bytes,
            safe_bytes,
        })
    }

    pub fn list_cleanup_history(&self) -> Result<Vec<CleanupHistoryRecord>> {
        self.db.list_cleanup_history()
    }

    // --- Planning & Cleaning ---

    pub fn build_plan(&self, item_ids: &[u64]) -> Result<CleanPlan> {
        let plan_id = self.next_plan_id.fetch_add(1, Ordering::SeqCst);
        let roots: Vec<PathBuf> = self
            .db
            .list_scan_roots()?
            .into_iter()
            .map(|r| r.path)
            .collect();
        let settings = self.get_settings()?;
        let stored = build_plan(
            &self.db,
            plan_id,
            item_ids,
            &roots,
            &self.cargo_home,
            settings.delete_mode,
        )?;
        let preview = stored.plan.clone();
        self.plans
            .lock()
            .expect("plans mutex poisoned")
            .insert(plan_id, stored);
        Ok(preview)
    }

    pub fn run_plan<F>(&self, plan_id: u64, on_item: F) -> Result<CleanupSummary>
    where
        F: FnMut(&CleanEntryResult),
    {
        let stored = self
            .plans
            .lock()
            .expect("plans mutex poisoned")
            .remove(&plan_id)
            .ok_or(CoreError::PlanNotFound(plan_id))?;
        let roots: Vec<PathBuf> = self
            .db
            .list_scan_roots()?
            .into_iter()
            .map(|r| r.path)
            .collect();
        run_plan(&self.db, &stored, &roots, &self.cargo_home, on_item)
    }

    pub fn rescue_artifacts(&self, project_id: u64, dest_dir: &Path) -> Result<RescueResult> {
        let proj = self
            .db
            .get_project(project_id)?
            .ok_or(CoreError::ProjectNotFound(project_id))?;
        rescue_artifacts(&proj.artifacts, dest_dir)
    }
}

/// Resolves a filesystem watcher event path back to the owning project root directory
/// (ignoring `.git`, `node_modules`, and deep compiler output noise).
fn find_project_root_from_event(path: &Path) -> Option<PathBuf> {
    let mut cur = if path.is_file() { path.parent() } else { Some(path) };
    for _ in 0..8 {
        let dir = cur?;
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            if matches!(name, ".git" | "node_modules" | "deps" | "incremental" | ".fingerprint") {
                cur = dir.parent();
                continue;
            }
        }
        if dir.join("Cargo.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        if crate::safety::has_cargo_target_evidence(dir) {
            return dir.parent().map(PathBuf::from).or_else(|| Some(dir.to_path_buf()));
        }
        cur = dir.parent();
    }
    None
}
