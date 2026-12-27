use crate::cache::{resolve_cargo_home, resolve_rustup_home, scan_cargo_cache};
use crate::cleaner::{
    build_plan, compute_default_rescue_dest, dir_size_bytes, effective_rescue_base_dir,
    rescue_artifacts_structured, run_plan_with_progress, StoredPlan,
};
use crate::db::Database;
use crate::discovery::{discover_targets_with_config, scan_and_size_targets};
use crate::error::{CoreError, Result};
use crate::model::{
    AppSettings, AutoCleanConfig, AutoCleanRunResult, CleanEntryResult, CleanPlan,
    CleanupHistoryRecord, CleanupSummary, DebugProfileApplyResult, DebugProfilePreset,
    DebugProfilePreview, DeleteMode, DiskUsageBreakdown, EditorEntry, Exclusion, Item, McpConfig,
    ProfileBackupRecord, ProjectFilter, ProjectRecord, ProjectSettings, RescueResult, RuleReport,
    Safety, ScanDoneEvent, ScanProgressEvent, ScanRoot, ToolchainInfo,
};
use crate::rules::{evaluate_rules, free_bytes_for_path};
use crate::safety::ProcessMonitor;
use crate::sizing::target_marker_signature;
use crate::toolchains::list_toolchains;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// High-level coordinator combining discovery, sizing, cache inspection, toolchains,
/// SQLite persistence, rule evaluation, and plan-verified deletion.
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

    pub fn open_with_homes(db: Database, cargo_home: PathBuf, rustup_home: PathBuf) -> Self {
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

    // --- Settings / Roots / Exclusions / Per-project pins & limits ---

    pub fn get_settings(&self) -> Result<AppSettings> {
        self.db
            .load_settings(self.cargo_home.clone(), self.rustup_home.clone())
    }

    pub fn get_last_scan_at(&self) -> Result<Option<u64>> {
        Ok(self
            .db
            .get_setting("last_scan_at")?
            .and_then(|s| s.parse::<u64>().ok()))
    }

    pub fn set_theme(&self, theme: &str) -> Result<()> {
        self.db.set_setting("theme", theme)
    }

    pub fn set_delete_mode(&self, mode: DeleteMode) -> Result<()> {
        self.db.set_setting("delete_mode", mode.as_str())
    }

    pub fn set_first_run_complete(&self, complete: bool) -> Result<()> {
        self.db.set_setting(
            "first_run_complete",
            if complete { "true" } else { "false" },
        )
    }

    pub fn set_close_to_tray(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("close_to_tray", if enabled { "true" } else { "false" })
    }

    pub fn set_auto_watch(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("auto_watch", if enabled { "true" } else { "false" })
    }

    pub fn set_start_with_windows(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("start_with_windows", if enabled { "true" } else { "false" })
    }

    pub fn set_start_minimized(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting("start_minimized", if enabled { "true" } else { "false" })
    }

    pub fn set_data_dir(&self, path: &str) -> Result<()> {
        self.db.set_setting("data_dir", path.trim())
    }

    pub fn set_rescue_settings(&self, mode: &str, base_dir: &str) -> Result<()> {
        let valid_mode = if mode == "inProject" {
            "inProject"
        } else {
            "base"
        };
        self.db.set_setting("rescue_mode", valid_mode)?;
        self.db.set_setting("rescue_base_dir", base_dir.trim())
    }

    pub fn default_rescue_dest(&self, project_id: u64) -> Result<PathBuf> {
        let proj = self
            .db
            .get_project(project_id)?
            .ok_or(CoreError::ProjectNotFound(project_id))?;
        let settings = self.get_settings()?;
        Ok(compute_default_rescue_dest(
            &proj,
            &settings.data_dir,
            &settings.rescue_base_dir,
            &settings.rescue_mode,
            now_secs(),
        ))
    }

    pub fn rescue_folder_info(&self) -> Result<(PathBuf, u64)> {
        let settings = self.get_settings()?;
        let base = effective_rescue_base_dir(&settings.data_dir, &settings.rescue_base_dir);
        let bytes = dir_size_bytes(&base);
        Ok((base, bytes))
    }

    // --- MCP Server settings & token ---

    pub fn get_mcp_config(&self) -> Result<McpConfig> {
        let enabled = self
            .db
            .get_setting("mcp_enabled")?
            .map(|s| s == "true" || s == "1")
            .unwrap_or(false);
        let port = self
            .db
            .get_setting("mcp_port")?
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p >= 1024)
            .unwrap_or(crate::mcp::DEFAULT_MCP_PORT);
        let token = match self.db.get_setting("mcp_token")? {
            Some(t) if t.len() >= 16 => t,
            _ => {
                let fresh = crate::mcp::generate_mcp_token()?;
                self.db.set_setting("mcp_token", &fresh)?;
                fresh
            }
        };
        Ok(McpConfig {
            enabled,
            port,
            token,
        })
    }

    pub fn set_mcp_config(&self, enabled: bool, port: u16) -> Result<McpConfig> {
        if port < 1024 {
            return Err(CoreError::External(
                "MCP port must be between 1024 and 65535.".into(),
            ));
        }
        self.db
            .set_setting("mcp_enabled", if enabled { "true" } else { "false" })?;
        self.db.set_setting("mcp_port", &port.to_string())?;
        self.get_mcp_config()
    }

    pub fn regenerate_mcp_token(&self) -> Result<McpConfig> {
        let fresh = crate::mcp::generate_mcp_token()?;
        self.db.set_setting("mcp_token", &fresh)?;
        self.get_mcp_config()
    }

    pub fn set_auto_clean_config(&self, config: &AutoCleanConfig) -> Result<()> {
        let mut sanitized = config.clone();
        // Enforce 30-minute idle safety floor.
        sanitized.idle_minutes = sanitized.idle_minutes.max(30);
        let json = serde_json::to_string(&sanitized)?;
        self.db.set_setting("auto_clean_config", &json)
    }

    pub fn list_project_settings(&self) -> Result<Vec<ProjectSettings>> {
        self.db.list_project_settings()
    }

    pub fn set_project_settings(&self, settings: &ProjectSettings) -> Result<ProjectSettings> {
        self.db.upsert_project_settings(settings)
    }

    // --- Editors (auto-detected + customizable, persisted in settings) ---

    pub fn list_editors(&self) -> Result<Vec<EditorEntry>> {
        let saved: Vec<EditorEntry> = self
            .db
            .get_setting("editors_json")?
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let detected = detect_installed_editors();

        let mut out: Vec<EditorEntry> = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();

        for mut entry in saved {
            seen_ids.insert(entry.id.clone());
            if let Some(d) = detected.iter().find(|x| x.id == entry.id) {
                entry.available = true;
                if !entry.is_custom {
                    entry.command = d.command.clone();
                }
            } else {
                entry.available = command_exists(&entry.command);
            }
            out.push(entry);
        }

        for det in detected {
            if seen_ids.insert(det.id.clone()) {
                out.push(det);
            }
        }

        Ok(out)
    }

    pub fn save_editors(&self, editors: &[EditorEntry]) -> Result<Vec<EditorEntry>> {
        let mut sanitized = Vec::with_capacity(editors.len());
        for e in editors {
            let id = e.id.trim().to_string();
            let name = e.name.trim().to_string();
            let command = e.command.trim().to_string();
            if id.is_empty() || name.is_empty() || command.is_empty() {
                continue;
            }
            sanitized.push(EditorEntry {
                id,
                name,
                command,
                args: e.args.clone(),
                hidden: e.hidden,
                is_custom: e.is_custom,
                available: command_exists(&e.command),
            });
        }
        let json = serde_json::to_string(&sanitized)?;
        self.db.set_setting("editors_json", &json)?;
        Ok(sanitized)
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

    pub fn list_exclusions(&self) -> Result<Vec<Exclusion>> {
        self.db.list_exclusions()
    }

    pub fn add_exclusion(&self, pattern: &str) -> Result<Exclusion> {
        self.db.add_exclusion(pattern)
    }

    pub fn remove_exclusion(&self, id: i64) -> Result<()> {
        self.db.remove_exclusion(id)
    }

    // --- Scanning (incremental & update-in-place with stable IDs) ---

    pub fn scan_single_root<FP, FI>(
        &self,
        root: &Path,
        on_progress: FP,
        on_item: FI,
    ) -> Result<ScanDoneEvent>
    where
        FP: FnMut(ScanProgressEvent),
        FI: FnMut(&ProjectRecord),
    {
        self.scan_single_root_with_mode(root, false, on_progress, on_item)
    }

    pub fn scan_single_root_with_mode<FP, FI>(
        &self,
        root: &Path,
        full_rescan: bool,
        mut on_progress: FP,
        mut on_item: FI,
    ) -> Result<ScanDoneEvent>
    where
        FP: FnMut(ScanProgressEvent),
        FI: FnMut(&ProjectRecord),
    {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let start = Instant::now();
        let exclusions = self.exclusion_patterns()?;
        let env_target = env_cargo_target_dir();

        let (discovered, warnings) = match discover_targets_with_config(
            &[root.to_path_buf()],
            &exclusions,
            Some(&self.cargo_home),
            env_target.as_deref(),
            &self.cancel_flag,
            &mut on_progress,
        ) {
            Ok(res) => res,
            Err(CoreError::Cancelled) => return Ok(cancelled_event(0, 0, start)),
            Err(e) => return Err(e),
        };

        let monitor = ProcessMonitor::new();
        let (seen_targets, count, total_bytes, cancelled) =
            self.upsert_discovered_incremental(discovered, full_rescan, &monitor, &mut on_item)?;

        if cancelled {
            return Ok(cancelled_event(count, 0, start));
        }

        // Prune removed projects ONLY after this root completed cleanly.
        if root.is_dir() && !crate::safety::is_reparse_or_symlink(root) {
            let _ = self
                .db
                .prune_projects_under_root_except(root, &seen_targets)?;
        }

        let _ = self.db.set_setting("last_scan_at", &now_secs().to_string());

        Ok(ScanDoneEvent {
            projects: count,
            cache_items: 0,
            total_bytes,
            cancelled: false,
            duration_ms: start.elapsed().as_millis() as u64,
            warnings,
        })
    }

    /// Targeted single-project refresh for filesystem watcher events.
    /// Walks up from `changed_path` to find its owning project folder, re-analyzes ONLY
    /// that project (never rescanning sibling folders), and upserts it in place preserving IDs.
    pub fn refresh_project_path(&self, changed_path: &Path) -> Result<Option<ProjectRecord>> {
        let Some(project_dir) = resolve_project_root_from_event(changed_path) else {
            return Ok(None);
        };
        if crate::safety::is_reparse_or_symlink(&project_dir) {
            return Ok(None);
        }

        let exclusions = self.exclusion_patterns()?;
        let env_target = env_cargo_target_dir();
        let never_cancel = AtomicBool::new(false);
        let (discovered, _) = discover_targets_with_config(
            &[project_dir],
            &exclusions,
            Some(&self.cargo_home),
            env_target.as_deref(),
            &never_cancel,
            |_| {},
        )?;
        let Some(target) = discovered.into_iter().next() else {
            return Ok(None);
        };
        let sig = if target.has_target && target.target_path.is_dir() {
            target_marker_signature(&target.target_path)
        } else {
            String::new()
        };
        let monitor = ProcessMonitor::new();
        let mut sized = scan_and_size_targets(vec![target], &monitor, &never_cancel, |_| {})?;
        if let Some(mut record) = sized.pop() {
            self.db.upsert_single_project_with_sig(&mut record, &sig)?;
            return Ok(Some(record));
        }
        Ok(None)
    }

    /// Incremental refresh scan (reuses cached sizes when marker timestamps are unchanged).
    pub fn run_scan<FP, FI>(
        &self,
        override_roots: Option<Vec<PathBuf>>,
        on_progress: FP,
        on_item: FI,
    ) -> Result<ScanDoneEvent>
    where
        FP: FnMut(ScanProgressEvent),
        FI: FnMut(&ProjectRecord),
    {
        self.run_scan_with_mode(override_roots, false, on_progress, on_item)
    }

    /// Full or incremental scan across roots. Updates rows in place (preserving project & item IDs).
    /// Cancelled or failed scans never remove existing projects or cache items.
    pub fn run_scan_with_mode<FP, FI>(
        &self,
        override_roots: Option<Vec<PathBuf>>,
        full_rescan: bool,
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

        let exclusions = self.exclusion_patterns()?;
        let env_target = env_cargo_target_dir();
        let monitor = ProcessMonitor::new();

        let mut total_projects = 0usize;
        let mut build_total = 0u64;
        let mut warnings = Vec::new();

        for root in &roots {
            if self.cancel_flag.load(Ordering::SeqCst) {
                return Ok(cancelled_event(total_projects, 0, start));
            }
            let (discovered, mut root_warnings) = match discover_targets_with_config(
                std::slice::from_ref(root),
                &exclusions,
                Some(&self.cargo_home),
                env_target.as_deref(),
                &self.cancel_flag,
                &mut on_progress,
            ) {
                Ok(res) => res,
                Err(CoreError::Cancelled) => return Ok(cancelled_event(total_projects, 0, start)),
                Err(e) => {
                    warnings.push(format!("Root {} failed: {e}", root.display()));
                    continue;
                }
            };
            warnings.append(&mut root_warnings);

            on_progress(ScanProgressEvent {
                phase: if full_rescan { "resizing" } else { "checking" }.into(),
                scanned_dirs: discovered.len() as u64,
                found_projects: discovered.len() as u64,
                current_path: root.to_string_lossy().to_string(),
            });

            let (seen_targets, count, root_bytes, cancelled) = self.upsert_discovered_incremental(
                discovered,
                full_rescan,
                &monitor,
                &mut on_item,
            )?;

            total_projects += count;
            build_total = build_total.saturating_add(root_bytes);

            if cancelled {
                // Never prune when cancelled; keep already updated rows.
                return Ok(cancelled_event(total_projects, 0, start));
            }

            // Root succeeded completely -> prune deleted projects strictly inside this root.
            if root.is_dir() && !crate::safety::is_reparse_or_symlink(root) {
                let _ = self
                    .db
                    .prune_projects_under_root_except(root, &seen_targets)?;
            }
        }

        on_progress(ScanProgressEvent {
            phase: "cache".into(),
            scanned_dirs: total_projects as u64,
            found_projects: total_projects as u64,
            current_path: self.cargo_home.to_string_lossy().to_string(),
        });

        let mut cache_items = match scan_cargo_cache(&self.cargo_home, &monitor, &self.cancel_flag)
        {
            Ok(c) => c,
            Err(CoreError::Cancelled) => {
                return Ok(cancelled_event(total_projects, 0, start));
            }
            Err(e) => return Err(e),
        };

        // Stable ID upsert for global cache items only after completed scan.
        self.db.upsert_cache_items_stable(&mut cache_items)?;

        let cache_total: u64 = cache_items.iter().map(|i| i.bytes).sum();
        let _ = self.db.set_setting("last_scan_at", &now_secs().to_string());

        Ok(ScanDoneEvent {
            projects: total_projects,
            cache_items: cache_items.len(),
            total_bytes: build_total.saturating_add(cache_total),
            cancelled: false,
            duration_ms: start.elapsed().as_millis() as u64,
            warnings,
        })
    }

    fn upsert_discovered_incremental<FI>(
        &self,
        discovered: Vec<crate::discovery::DiscoveredTarget>,
        full_rescan: bool,
        monitor: &ProcessMonitor,
        on_item: &mut FI,
    ) -> Result<(Vec<PathBuf>, usize, u64, bool)>
    where
        FI: FnMut(&ProjectRecord),
    {
        let mut seen_targets = Vec::with_capacity(discovered.len());
        let mut count = 0usize;
        let mut total_bytes = 0u64;

        for target in discovered {
            if self.cancel_flag.load(Ordering::SeqCst) {
                return Ok((seen_targets, count, total_bytes, true));
            }

            let target_exists = target.has_target && target.target_path.is_dir();
            let current_sig = if target_exists {
                target_marker_signature(&target.target_path)
            } else {
                String::new()
            };

            // Incremental fast path: reuse saved sizes if marker timestamps match unchanged target.
            if !full_rescan && target_exists && !current_sig.is_empty() {
                if let Ok(Some((mut cached, saved_sig))) =
                    self.db.get_cached_project_by_target(&target.target_path)
                {
                    if saved_sig == current_sig && cached.has_target {
                        cached.last_seen = now_secs();
                        cached.name = target.name.clone();
                        cached.is_tauri = target.is_tauri;
                        cached.is_workspace = target.is_workspace;
                        cached.is_orphan = target.is_orphan;
                        cached.shared_projects = target.shared_projects.clone();
                        // Always re-check live locks and running executables even when sizes are cached.
                        let proj_root = if cached.is_orphan {
                            None
                        } else {
                            Some(cached.root_path.as_path())
                        };
                        let live_reason = monitor.check_path_in_use(proj_root, &cached.target_path);
                        cached.in_use = live_reason.is_some();
                        cached.in_use_reason = live_reason.clone();
                        for it in &mut cached.items {
                            let item_reason = monitor
                                .check_path_in_use(proj_root, &it.path)
                                .or_else(|| live_reason.clone());
                            it.in_use = item_reason.is_some();
                            it.in_use_reason = item_reason;
                        }
                        self.db
                            .upsert_single_project_with_sig(&mut cached, &current_sig)?;
                        seen_targets.push(cached.target_path.clone());
                        total_bytes = total_bytes.saturating_add(cached.total_bytes);
                        count += 1;
                        on_item(&cached);
                        continue;
                    }
                }
            }

            let mut sized =
                match scan_and_size_targets(vec![target], monitor, &self.cancel_flag, |_| {}) {
                    Ok(v) => v,
                    Err(CoreError::Cancelled) => {
                        return Ok((seen_targets, count, total_bytes, true))
                    }
                    Err(e) => return Err(e),
                };

            if let Some(mut record) = sized.pop() {
                self.db
                    .upsert_single_project_with_sig(&mut record, &current_sig)?;
                seen_targets.push(record.target_path.clone());
                total_bytes = total_bytes.saturating_add(record.total_bytes);
                count += 1;
                on_item(&record);
            }
        }

        Ok((seen_targets, count, total_bytes, false))
    }

    fn exclusion_patterns(&self) -> Result<Vec<String>> {
        Ok(self
            .db
            .list_exclusions()?
            .into_iter()
            .map(|e| e.pattern)
            .collect())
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

    // --- Rule engine & auto clean ---

    pub fn evaluate_rules(&self) -> Result<RuleReport> {
        let projects = self.db.list_projects(&ProjectFilter::default())?;
        let ps = self.db.list_project_settings()?;
        let config = self.get_settings()?.auto_clean;
        Ok(evaluate_rules(
            &projects,
            &ps,
            &config,
            now_secs(),
            &free_bytes_for_path,
        ))
    }

    /// Runs the shared rule engine and, unless `dry_run` is true, routes all selected item IDs
    /// through `build_plan` + `run_plan_with_source(..., "automatic", ...)` so every safety check runs.
    pub fn run_auto_clean<F>(&self, dry_run: bool, on_item: F) -> Result<AutoCleanRunResult>
    where
        F: FnMut(&CleanEntryResult),
    {
        let report = self.evaluate_rules()?;
        if dry_run || report.item_ids.is_empty() {
            return Ok(AutoCleanRunResult {
                dry_run,
                report,
                summary: None,
            });
        }

        let plan = self.build_plan(&report.item_ids)?;
        let summary = self.run_plan_with_source(plan.id, "automatic", on_item)?;
        Ok(AutoCleanRunResult {
            dry_run: false,
            report,
            summary: Some(summary),
        })
    }

    /// Lightweight live check for projects/cache items currently marked `in_use`.
    /// Returns immediately without snapshotting processes when nothing is marked busy.
    /// Returns `true` if any `in_use` flag or reason changed.
    pub fn recheck_in_use_states(&self) -> Result<bool> {
        let projects = self.db.list_projects(&ProjectFilter::default())?;
        let cache_items = self.db.list_cache_items()?;

        let busy_projects: Vec<_> = projects
            .into_iter()
            .filter(|p| p.in_use || p.items.iter().any(|i| i.in_use))
            .collect();
        let busy_cache: Vec<_> = cache_items.into_iter().filter(|i| i.in_use).collect();

        if busy_projects.is_empty() && busy_cache.is_empty() {
            return Ok(false);
        }

        let monitor = ProcessMonitor::new();
        let build_reason = monitor.has_any_build_process();
        let mut changed = false;

        for proj in busy_projects {
            let proj_root = if proj.is_orphan {
                None
            } else {
                Some(proj.root_path.as_path())
            };
            let live_reason = monitor.check_path_in_use(proj_root, &proj.target_path);
            let live_busy = live_reason.is_some();
            if live_busy != proj.in_use || live_reason != proj.in_use_reason {
                self.db
                    .update_project_in_use(proj.id, live_busy, live_reason.as_deref())?;
                changed = true;
            }
            for item in proj.items {
                if !item.in_use {
                    continue;
                }
                let item_reason = monitor
                    .check_path_in_use(proj_root, &item.path)
                    .or_else(|| live_reason.clone());
                let item_busy = item_reason.is_some();
                if item_busy != item.in_use || item_reason != item.in_use_reason {
                    self.db
                        .update_item_in_use(item.id, item_busy, item_reason.as_deref())?;
                    changed = true;
                }
            }
        }

        for item in busy_cache {
            let live_busy = build_reason.is_some();
            if live_busy != item.in_use || build_reason != item.in_use_reason {
                self.db
                    .update_item_in_use(item.id, live_busy, build_reason.as_deref())?;
                changed = true;
            }
        }

        Ok(changed)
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
        self.run_plan_with_progress(plan_id, "manual", on_item, |_| {})
    }

    pub fn run_plan_with_source<F>(
        &self,
        plan_id: u64,
        source: &str,
        on_item: F,
    ) -> Result<CleanupSummary>
    where
        F: FnMut(&CleanEntryResult),
    {
        self.run_plan_with_progress(plan_id, source, on_item, |_| {})
    }

    pub fn run_plan_with_progress<F, P>(
        &self,
        plan_id: u64,
        source: &str,
        on_item: F,
        on_progress: P,
    ) -> Result<CleanupSummary>
    where
        F: FnMut(&CleanEntryResult),
        P: Fn(&crate::model::CleanProgressEvent) + Sync,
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
        let affected_project_roots: Vec<(PathBuf, bool)> = {
            let mut seen = std::collections::HashSet::new();
            let mut list = Vec::new();
            for item in &stored.plan.items {
                if let Some(pid) = item.project_id {
                    if seen.insert(pid) {
                        if let Ok(Some(proj)) = self.db.get_project(pid) {
                            list.push((proj.root_path, proj.is_orphan));
                        }
                    }
                }
            }
            list
        };
        let summary = run_plan_with_progress(
            &self.db,
            &stored,
            &roots,
            &self.cargo_home,
            source,
            on_item,
            on_progress,
        )?;

        // Immediately recalculate affected projects (and drop deleted orphans) so UI sizes
        // update right when cleanup finishes without requiring a manual refresh or scan.
        for (root_path, is_orphan) in affected_project_roots {
            if is_orphan && !root_path.exists() {
                let _ = self.db.remove_projects_under_root(&root_path);
            } else {
                let _ = self.refresh_project_path(&root_path);
            }
        }

        Ok(summary)
    }

    pub fn rescue_artifacts(&self, project_id: u64, dest_dir: &Path) -> Result<RescueResult> {
        let proj = self
            .db
            .get_project(project_id)?
            .ok_or(CoreError::ProjectNotFound(project_id))?;
        let known_targets: Vec<PathBuf> = self
            .db
            .list_projects(&ProjectFilter::default())?
            .into_iter()
            .map(|p| p.target_path)
            .collect();
        rescue_artifacts_structured(
            &proj.artifacts,
            Some(&proj.target_path),
            dest_dir,
            &known_targets,
        )
    }

    // --- Reduce debug size (comment-preserving TOML profile editor with backup/undo) ---

    fn debug_profile_target(&self, project_id: Option<u64>) -> Result<(PathBuf, bool, Vec<u64>)> {
        match project_id {
            Some(pid) => {
                let proj = self
                    .db
                    .get_project(pid)?
                    .ok_or(CoreError::ProjectNotFound(pid))?;
                if proj.is_orphan {
                    return Err(CoreError::External(
                        "Orphaned target folders have no Cargo.toml. Use the global config option instead."
                            .into(),
                    ));
                }
                let path = crate::debug_profile::resolve_project_manifest_path(&proj.root_path)?;
                let cleanup_ids: Vec<u64> = proj
                    .items
                    .iter()
                    .filter(|i| {
                        i.safety != Safety::Keep
                            && !i.in_use
                            && i.profile.as_deref().unwrap_or("") != "release"
                    })
                    .map(|i| i.id)
                    .collect();
                Ok((path, false, cleanup_ids))
            }
            None => {
                let path = crate::debug_profile::resolve_global_config_path(&self.cargo_home);
                let all_projects = self.db.list_projects(&ProjectFilter::default())?;
                let cleanup_ids: Vec<u64> = all_projects
                    .into_iter()
                    .flat_map(|p| p.items)
                    .filter(|i| {
                        i.safety != Safety::Keep
                            && !i.in_use
                            && i.profile.as_deref().unwrap_or("") != "release"
                    })
                    .map(|i| i.id)
                    .collect();
                Ok((path, true, cleanup_ids))
            }
        }
    }

    pub fn preview_debug_profile(
        &self,
        project_id: Option<u64>,
        preset: DebugProfilePreset,
    ) -> Result<DebugProfilePreview> {
        let (path, is_global, cleanup_ids) = self.debug_profile_target(project_id)?;
        let backup = self.db.get_profile_backup(&path)?;
        let (preview, _, _, _) = crate::debug_profile::build_apply_preview(
            &path,
            is_global,
            preset,
            backup.as_ref(),
            cleanup_ids,
        )?;
        Ok(preview)
    }

    pub fn apply_debug_profile(
        &self,
        project_id: Option<u64>,
        preset: DebugProfilePreset,
    ) -> Result<DebugProfileApplyResult> {
        let (path, is_global, cleanup_ids) = self.debug_profile_target(project_id)?;
        let existing_backup = self.db.get_profile_backup(&path)?;
        let (preview, after_text, backup_keys, orig_existed) =
            crate::debug_profile::build_apply_preview(
                &path,
                is_global,
                preset,
                existing_backup.as_ref(),
                cleanup_ids,
            )?;

        // Save backup BEFORE writing so undo is always available.
        let record = ProfileBackupRecord {
            file_path: path.to_string_lossy().to_string(),
            is_global,
            preset: preset.as_str().to_string(),
            file_existed: orig_file_existed_flag(orig_existed),
            keys: backup_keys,
            applied_at: now_secs(),
        };
        self.db.upsert_profile_backup(&record)?;
        crate::debug_profile::write_toml_atomic(&path, &after_text)?;

        Ok(DebugProfileApplyResult {
            file_path: preview.file_path,
            is_global,
            action: "apply".into(),
            warnings: preview.warnings,
            cleanup_item_ids: preview.cleanup_item_ids,
        })
    }

    pub fn preview_restore_debug_profile(
        &self,
        project_id: Option<u64>,
    ) -> Result<DebugProfilePreview> {
        let (path, _, cleanup_ids) = self.debug_profile_target(project_id)?;
        let backup = self.db.get_profile_backup(&path)?.ok_or_else(|| {
            CoreError::External(format!("No backup found for {}.", path.display()))
        })?;
        let (preview, _) =
            crate::debug_profile::build_restore_preview(&path, &backup, cleanup_ids)?;
        Ok(preview)
    }

    pub fn restore_debug_profile(
        &self,
        project_id: Option<u64>,
    ) -> Result<DebugProfileApplyResult> {
        let (path, is_global, cleanup_ids) = self.debug_profile_target(project_id)?;
        let backup = self.db.get_profile_backup(&path)?.ok_or_else(|| {
            CoreError::External(format!("No backup found for {}.", path.display()))
        })?;
        let (preview, after_text) =
            crate::debug_profile::build_restore_preview(&path, &backup, cleanup_ids)?;

        if !backup.file_existed && after_text.trim().is_empty() && path.is_file() {
            // Only remove a file we created ourselves when restoring leaves it completely empty.
            let _ = std::fs::remove_file(&path);
        } else {
            crate::debug_profile::write_toml_atomic(&path, &after_text)?;
        }
        self.db.delete_profile_backup(&path)?;

        Ok(DebugProfileApplyResult {
            file_path: preview.file_path,
            is_global,
            action: "restore".into(),
            warnings: preview.warnings,
            cleanup_item_ids: preview.cleanup_item_ids,
        })
    }

    pub fn has_debug_profile_backup(&self, project_id: Option<u64>) -> Result<bool> {
        let (path, _, _) = self.debug_profile_target(project_id)?;
        Ok(self.db.get_profile_backup(&path)?.is_some())
    }
}

fn orig_file_existed_flag(v: bool) -> bool {
    v
}

/// Resolves a filesystem watcher event path back to the owning project root directory
/// (ignoring `.git`, `node_modules`, and deep compiler output noise).
/// Public so watcher debounce logic keys by project root rather than individual files.
pub fn resolve_project_root_from_event(path: &Path) -> Option<PathBuf> {
    let mut cur = if path.is_file() {
        path.parent()
    } else {
        Some(path)
    };
    for _ in 0..12 {
        let dir = cur?;
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            if matches!(
                name,
                ".git" | "node_modules" | "deps" | "incremental" | ".fingerprint"
            ) {
                cur = dir.parent();
                continue;
            }
        }
        if dir.join("Cargo.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        if crate::safety::has_cargo_target_evidence(dir) {
            return dir
                .parent()
                .map(PathBuf::from)
                .or_else(|| Some(dir.to_path_buf()));
        }
        cur = dir.parent();
    }
    None
}

fn env_cargo_target_dir() -> Option<PathBuf> {
    std::env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cancelled_event(projects: usize, cache_items: usize, start: Instant) -> ScanDoneEvent {
    ScanDoneEvent {
        projects,
        cache_items,
        total_bytes: 0,
        cancelled: true,
        duration_ms: start.elapsed().as_millis() as u64,
        warnings: vec!["Scan cancelled by user.".into()],
    }
}

/// Checks if an executable exists either as a direct path or on `PATH`.
pub fn command_exists(cmd: &str) -> bool {
    let p = Path::new(cmd);
    if p.is_absolute() || cmd.contains(std::path::MAIN_SEPARATOR) || cmd.contains('/') {
        return p.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        if dir.join(cmd).is_file() {
            return true;
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                if dir.join(format!("{cmd}.{ext}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
}

/// Detects common installed code editors without executing any shell commands.
pub fn detect_installed_editors() -> Vec<EditorEntry> {
    let local_app = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    let prog_files = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_default();

    let candidates: Vec<(&str, &str, Vec<String>)> = vec![
        (
            "vscode",
            "VS Code",
            vec![
                "code".into(),
                local_app
                    .join("Programs")
                    .join("Microsoft VS Code")
                    .join("Code.exe")
                    .to_string_lossy()
                    .to_string(),
                prog_files
                    .join("Microsoft VS Code")
                    .join("Code.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "cursor",
            "Cursor",
            vec![
                "cursor".into(),
                local_app
                    .join("Programs")
                    .join("cursor")
                    .join("Cursor.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "antigravity",
            "Antigravity",
            vec![
                "antigravity".into(),
                local_app
                    .join("Programs")
                    .join("Antigravity")
                    .join("Antigravity.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "windsurf",
            "Windsurf",
            vec![
                "windsurf".into(),
                local_app
                    .join("Programs")
                    .join("Windsurf")
                    .join("Windsurf.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "zed",
            "Zed",
            vec![
                "zed".into(),
                local_app
                    .join("Programs")
                    .join("Zed")
                    .join("Zed.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "vscodium",
            "VSCodium",
            vec![
                "codium".into(),
                local_app
                    .join("Programs")
                    .join("VSCodium")
                    .join("VSCodium.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "rustrover",
            "RustRover",
            vec!["rustrover64.exe".into(), "rustrover".into()],
        ),
        (
            "sublime",
            "Sublime Text",
            vec![
                "subl".into(),
                prog_files
                    .join("Sublime Text")
                    .join("subl.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
    ];

    let mut found = Vec::new();
    for (id, name, paths) in candidates {
        if let Some(cmd) = paths
            .into_iter()
            .find(|p| !p.is_empty() && command_exists(p))
        {
            found.push(EditorEntry {
                id: id.into(),
                name: name.into(),
                command: cmd,
                args: Vec::new(),
                hidden: false,
                is_custom: false,
                available: true,
            });
        }
    }
    found
}
