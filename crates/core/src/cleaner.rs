use crate::db::Database;
use crate::error::{CoreError, Result};
use crate::model::{
    ArtifactInfo, CleanEntryResult, CleanEntryStatus, CleanPlan, CleanProgressEvent,
    CleanupSummary, DeleteMode, Item, PlanWarning, RescueResult, Safety,
};
use crate::safety::{
    canonical_clean, is_cache_in_use, is_path_within, is_reparse_or_symlink,
    validate_deletion_target, ProcessMonitor,
};
use crate::sizing::deduplicated_total_bytes;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Stored snapshot of a validated plan. Execution only ever deletes items in this snapshot,
/// never raw paths sent by the UI.
#[derive(Debug, Clone)]
pub struct StoredPlan {
    pub plan: CleanPlan,
    pub canonical_paths: HashMap<u64, PathBuf>,
    pub project_roots: HashMap<u64, Option<PathBuf>>,
    pub target_dirs: HashMap<u64, PathBuf>,
}

/// Validates requested item IDs and builds a preview plan without deleting anything.
pub fn build_plan(
    db: &Database,
    plan_id: u64,
    item_ids: &[u64],
    scan_roots: &[PathBuf],
    cargo_home: &Path,
    delete_mode: DeleteMode,
) -> Result<StoredPlan> {
    let items = db.get_items_by_ids(item_ids)?;
    if items.is_empty() {
        return Err(CoreError::ItemNotFound(
            item_ids.first().copied().unwrap_or(0),
        ));
    }

    let monitor = ProcessMonitor::new();
    let cache_busy = is_cache_in_use(cargo_home, &monitor);

    let mut warnings = Vec::new();
    let mut canonical_paths = HashMap::new();
    let mut project_roots = HashMap::new();
    let mut target_dirs = HashMap::new();
    let mut deletable_items = Vec::new();

    // Load owning project metadata once
    let projects = db.list_projects(&Default::default())?;
    let proj_map: HashMap<u64, _> = projects.into_iter().map(|p| (p.id, p)).collect();

    // Deduplicate identical item IDs while preserving order
    let mut seen_ids = std::collections::HashSet::new();
    let mut ordered_items = Vec::new();
    for item in items {
        if seen_ids.insert(item.id) {
            ordered_items.push(item);
        }
    }

    // Remove redundant child items if their parent is also in the same plan (e.g. `debug` + `debug/incremental`).
    let mut sorted_by_depth = ordered_items.clone();
    sorted_by_depth.sort_by_key(|i| i.path.components().count());
    let mut accepted_roots: Vec<PathBuf> = Vec::new();
    let mut plan_items: Vec<Item> = Vec::new();
    for item in sorted_by_depth {
        if accepted_roots
            .iter()
            .any(|p| is_path_within(&item.path, p, true))
        {
            continue;
        }
        accepted_roots.push(item.path.clone());
        plan_items.push(item);
    }

    for item in &mut plan_items {
        let proj = item.project_id.and_then(|pid| proj_map.get(&pid));
        let proj_root = proj.and_then(|p| {
            if p.is_orphan {
                None
            } else {
                Some(p.root_path.clone())
            }
        });
        let target_dir = proj
            .map(|p| p.target_path.clone())
            .unwrap_or_else(|| cargo_home.to_path_buf());

        project_roots.insert(item.id, proj_root.clone());
        target_dirs.insert(item.id, target_dir.clone());

        // Refresh in-use status live
        let busy_reason = if item.kind.is_cache_kind() {
            cache_busy.clone()
        } else {
            monitor.check_path_in_use(proj_root.as_deref(), &target_dir)
        };
        item.in_use = busy_reason.is_some();
        item.in_use_reason = busy_reason.clone();

        match validate_deletion_target(
            &item.path,
            None,
            item.kind,
            item.safety,
            scan_roots,
            cargo_home,
        ) {
            Ok(real) => {
                canonical_paths.insert(item.id, real);
                if let Some(reason) = busy_reason {
                    warnings.push(PlanWarning {
                        item_id: item.id,
                        path: item.path.clone(),
                        message: format!("In use and will be skipped: {reason}"),
                        blocking: true,
                    });
                } else {
                    if item.safety == Safety::NeedsInternet {
                        warnings.push(PlanWarning {
                            item_id: item.id,
                            path: item.path.clone(),
                            message: "Removing this requires internet to download again.".into(),
                            blocking: false,
                        });
                    }
                    if item.profile.as_deref() == Some("release") {
                        if let Some(p) = proj {
                            if !p.artifacts.is_empty() {
                                warnings.push(PlanWarning {
                                    item_id: item.id,
                                    path: item.path.clone(),
                                    message: format!(
                                        "Contains {} installer/binary artifact(s). Rescue them first if needed.",
                                        p.artifacts.len()
                                    ),
                                    blocking: false,
                                });
                            }
                        }
                    }
                    deletable_items.push(item.clone());
                }
            }
            Err(reason) => {
                warnings.push(PlanWarning {
                    item_id: item.id,
                    path: item.path.clone(),
                    message: reason,
                    blocking: true,
                });
            }
        }
    }

    let total_bytes = deduplicated_total_bytes(&plan_items);
    let deletable_bytes = deduplicated_total_bytes(&deletable_items);
    let created_at = now_secs();

    let plan = CleanPlan {
        id: plan_id,
        item_ids: plan_items.iter().map(|i| i.id).collect(),
        items: plan_items,
        warnings,
        total_bytes,
        deletable_bytes,
        delete_mode,
        created_at,
    };

    Ok(StoredPlan {
        plan,
        canonical_paths,
        project_roots,
        target_dirs,
    })
}

/// Executes a previously built `StoredPlan`, re-validating every safety rule and lock check
/// immediately before deleting each item (Rules 1-7 of section 3.2).
/// One failure never stops the batch.
pub fn run_plan<F>(
    db: &Database,
    stored: &StoredPlan,
    scan_roots: &[PathBuf],
    cargo_home: &Path,
    on_item: F,
) -> Result<CleanupSummary>
where
    F: FnMut(&CleanEntryResult),
{
    run_plan_with_source(db, stored, scan_roots, cargo_home, "manual", on_item)
}

/// Same as `run_plan`, tagging cleanup history with `source` (`"manual"` or `"automatic"`).
pub fn run_plan_with_source<F>(
    db: &Database,
    stored: &StoredPlan,
    scan_roots: &[PathBuf],
    cargo_home: &Path,
    source: &str,
    on_item: F,
) -> Result<CleanupSummary>
where
    F: FnMut(&CleanEntryResult),
{
    run_plan_with_progress(db, stored, scan_roots, cargo_home, source, on_item, |_| {})
}

/// Same as `run_plan_with_source`, streaming throttled byte/file progress via `on_progress`.
pub fn run_plan_with_progress<F, P>(
    db: &Database,
    stored: &StoredPlan,
    scan_roots: &[PathBuf],
    cargo_home: &Path,
    source: &str,
    mut on_item: F,
    on_progress: P,
) -> Result<CleanupSummary>
where
    F: FnMut(&CleanEntryResult),
    P: Fn(&CleanProgressEvent) + Sync,
{
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    let started_at = now_secs();
    let monitor = ProcessMonitor::new();
    let cache_busy = is_cache_in_use(cargo_home, &monitor);
    let total_bytes = stored.plan.deletable_bytes;
    let total_items = stored.plan.items.len();

    let bytes_done = AtomicU64::new(0);
    let files_done = AtomicU64::new(0);
    let items_done = AtomicUsize::new(0);
    let last_emit_ms = AtomicU64::new(0);

    let emit_progress = |current_path: &Path, force: bool| {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let prev = last_emit_ms.load(Ordering::Relaxed);
        if !force && now_ms.saturating_sub(prev) < 120 {
            return;
        }
        if force
            || last_emit_ms
                .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            on_progress(&CleanProgressEvent {
                deleted_bytes: bytes_done.load(Ordering::Relaxed),
                total_bytes,
                deleted_files: files_done.load(Ordering::Relaxed),
                items_done: items_done.load(Ordering::Relaxed),
                total_items,
                current_path: current_path.to_string_lossy().to_string(),
            });
        }
    };

    let mut entries = Vec::with_capacity(stored.plan.items.len());
    let mut freed_bytes = 0u64;
    let mut deleted_count = 0usize;
    let mut skipped_count = 0usize;
    let mut failed_count = 0usize;

    for item in &stored.plan.items {
        // Rule 4: must have a recorded canonical path from preview time.
        let Some(expected_real) = stored.canonical_paths.get(&item.id) else {
            let entry = CleanEntryResult {
                item_id: item.id,
                path: item.path.clone(),
                bytes: item.bytes,
                status: CleanEntryStatus::Skipped,
                message: "Blocked by safety check during preview.".into(),
            };
            skipped_count += 1;
            on_item(&entry);
            entries.push(entry);
            continue;
        };

        // Rule 4: re-check evidence, symlink/junction status, real path, and refusal rules right now.
        let real = match validate_deletion_target(
            &item.path,
            Some(expected_real),
            item.kind,
            item.safety,
            scan_roots,
            cargo_home,
        ) {
            Ok(r) => r,
            Err(reason) => {
                let entry = CleanEntryResult {
                    item_id: item.id,
                    path: item.path.clone(),
                    bytes: item.bytes,
                    status: CleanEntryStatus::Skipped,
                    message: reason,
                };
                skipped_count += 1;
                on_item(&entry);
                entries.push(entry);
                continue;
            }
        };

        // Rule 5: re-check lock files and running processes immediately before deleting.
        let busy_reason = if item.kind.is_cache_kind() {
            cache_busy.clone()
        } else {
            let proj_root = stored
                .project_roots
                .get(&item.id)
                .and_then(|x| x.as_deref());
            let target_dir = stored
                .target_dirs
                .get(&item.id)
                .map(|x| x.as_path())
                .unwrap_or(&real);
            monitor.check_path_in_use(proj_root, target_dir)
        };

        if let Some(reason) = busy_reason {
            let entry = CleanEntryResult {
                item_id: item.id,
                path: item.path.clone(),
                bytes: item.bytes,
                status: CleanEntryStatus::Skipped,
                message: format!("Skipped because busy: {reason}"),
            };
            skipped_count += 1;
            on_item(&entry);
            entries.push(entry);
            continue;
        }

        // Perform deletion using configured mode
        emit_progress(&real, true);
        let before_item_bytes = bytes_done.load(Ordering::Relaxed);
        let delete_res = match stored.plan.delete_mode {
            DeleteMode::Permanent => {
                remove_dir_safe_with_progress(&real, &bytes_done, &files_done, &|p| {
                    emit_progress(p, false)
                })
            }
            DeleteMode::RecycleBin => {
                trash::delete(&real).map_err(|e| std::io::Error::other(e.to_string()))
            }
        };

        items_done.fetch_add(1, Ordering::Relaxed);
        if matches!(delete_res, Ok(())) {
            let after = bytes_done.load(Ordering::Relaxed);
            if stored.plan.delete_mode == DeleteMode::RecycleBin {
                bytes_done.fetch_add(item.bytes, Ordering::Relaxed);
            } else if after < before_item_bytes.saturating_add(item.bytes) {
                bytes_done.store(
                    before_item_bytes
                        .saturating_add(item.bytes)
                        .min(total_bytes),
                    Ordering::Relaxed,
                );
            }
        }
        emit_progress(&real, true);

        match delete_res {
            Ok(()) => {
                // Moving items to the Recycle Bin frees 0 bytes until the user empties it.
                freed_bytes = freed_bytes
                    .saturating_add(reported_freed_bytes(stored.plan.delete_mode, item.bytes));
                deleted_count += 1;
                let _ = db.delete_item_record(item.id);
                let mode_label = match stored.plan.delete_mode {
                    DeleteMode::Permanent => "Permanently deleted",
                    DeleteMode::RecycleBin => "Moved to Recycle Bin (not yet freed)",
                };
                let entry = CleanEntryResult {
                    item_id: item.id,
                    path: item.path.clone(),
                    bytes: item.bytes,
                    status: CleanEntryStatus::Deleted,
                    message: mode_label.into(),
                };
                on_item(&entry);
                entries.push(entry);
            }
            Err(err) => {
                failed_count += 1;
                let entry = CleanEntryResult {
                    item_id: item.id,
                    path: item.path.clone(),
                    bytes: item.bytes,
                    status: CleanEntryStatus::Failed,
                    message: format!("Delete failed: {err}"),
                };
                on_item(&entry);
                entries.push(entry);
            }
        }
    }

    let cleanup_id = db.record_cleanup_with_source(
        started_at,
        freed_bytes,
        stored.plan.delete_mode,
        source,
        &entries,
    )?;

    Ok(CleanupSummary {
        cleanup_id,
        started_at,
        freed_bytes,
        delete_mode: stored.plan.delete_mode,
        source: source.to_string(),
        deleted_count,
        skipped_count,
        failed_count,
        entries,
    })
}

fn meta_is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Safely removes a directory tree in parallel without ever following symlinks or Windows junctions.
/// Uses a single metadata call per entry and `rayon` for NTFS-friendly parallel deletion of
/// large Cargo `target/` folders (tens of thousands of tiny files).
fn remove_dir_safe_with_progress<P>(
    root: &Path,
    bytes_done: &std::sync::atomic::AtomicU64,
    files_done: &std::sync::atomic::AtomicU64,
    on_tick: &P,
) -> std::io::Result<()>
where
    P: Fn(&Path) + Sync,
{
    use rayon::prelude::*;
    use std::sync::atomic::Ordering;

    if is_reparse_or_symlink(root) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Refusing to follow symlink or junction",
        ));
    }

    let mut files: Vec<(PathBuf, u64, bool)> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    let mut link_dirs: Vec<PathBuf> = Vec::new();

    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let p = entry.path();
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if meta_is_reparse_or_symlink(&meta) {
            // Remove only the link entry itself, never descend into its target.
            if meta.is_dir() {
                link_dirs.push(p);
            } else {
                files.push((p, 0, false));
            }
            continue;
        }
        if meta.is_dir() {
            subdirs.push(p);
        } else {
            let readonly = meta.permissions().readonly();
            files.push((p, meta.len(), readonly));
        }
    }

    // Delete link directories directly (without recursing).
    for ld in link_dirs {
        match fs::remove_dir(&ld) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }

    // Delete files in parallel — drastically faster for Cargo's small-file-heavy directories.
    let file_err: Option<std::io::Error> = files.par_iter().find_map_any(|(p, len, readonly)| {
        #[cfg(windows)]
        if *readonly {
            if let Ok(meta) = fs::symlink_metadata(p) {
                let mut perms = meta.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perms.set_readonly(false);
                let _ = fs::set_permissions(p, perms);
            }
        }
        #[cfg(not(windows))]
        let _ = readonly;

        match fs::remove_file(p) {
            Ok(()) => {
                bytes_done.fetch_add(*len, Ordering::Relaxed);
                files_done.fetch_add(1, Ordering::Relaxed);
                on_tick(root);
                None
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => Some(e),
        }
    });
    if let Some(e) = file_err {
        return Err(e);
    }

    // Recurse into real subdirectories in parallel.
    let dir_err: Option<std::io::Error> = subdirs
        .par_iter()
        .find_map_any(|d| remove_dir_safe_with_progress(d, bytes_done, files_done, on_tick).err());
    if let Some(e) = dir_err {
        return Err(e);
    }

    match fs::remove_dir(root) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Returns the default user-facing OpenCargoManager data folder:
/// `<user home>/OpenCargoManager` (never the install or app data directory).
pub fn default_data_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("OpenCargoManager")
}

/// Resolves the active rescue base folder from user settings.
/// Order: explicit `rescue_base_dir` -> `<data_dir>/Rescued` -> `<user home>/OpenCargoManager/Rescued`.
pub fn effective_rescue_base_dir(data_dir: &str, rescue_base_dir: &str) -> PathBuf {
    let custom = rescue_base_dir.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    let data = data_dir.trim();
    if !data.is_empty() {
        return PathBuf::from(data).join("Rescued");
    }
    default_data_dir().join("Rescued")
}

/// Builds a filesystem-safe, collision-resistant slug for a project so two projects
/// with the same name never share the same rescue folder.
pub fn project_rescue_slug(name: &str, identity_path: &Path) -> String {
    let mut clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while clean.contains("--") {
        clean = clean.replace("--", "-");
    }
    let clean = clean.trim_matches('-');
    let base = if clean.is_empty() { "project" } else { clean };

    // 32-bit FNV-1a hash of normalized path -> 6 hex chars
    let key = identity_path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let mut hash: u32 = 0x811c_9dc5;
    for b in key.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{base}-{:06x}", hash & 0x00ff_ffff)
}

/// Formats a Unix timestamp (UTC) as `YYYY-MM-DD_HHmm` without pulling extra date crates.
pub fn format_rescue_timestamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;

    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}_{hour:02}{minute:02}")
}

/// Computes the default rescue destination for a project.
/// - `rescue_mode == "inProject"` and NOT orphaned: `<project root>/rescue-artifacts`
/// - Otherwise (default or orphaned): `<base>/<project-slug>/<YYYY-MM-DD_HHmm>`
pub fn compute_default_rescue_dest(
    proj: &crate::model::ProjectRecord,
    data_dir: &str,
    rescue_base_dir: &str,
    rescue_mode: &str,
    unix_secs: u64,
) -> PathBuf {
    if rescue_mode == "inProject" && !proj.is_orphan {
        let open_root = if proj.is_tauri
            && proj
                .root_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("src-tauri"))
                .unwrap_or(false)
        {
            proj.root_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| proj.root_path.clone())
        } else {
            proj.root_path.clone()
        };
        return open_root.join("rescue-artifacts");
    }

    let base = effective_rescue_base_dir(data_dir, rescue_base_dir);
    let identity = if proj.is_orphan {
        &proj.target_path
    } else {
        &proj.root_path
    };
    let slug = project_rescue_slug(&proj.name, identity);
    let stamp = format_rescue_timestamp(unix_secs);
    base.join(slug).join(stamp)
}

/// Refuses rescue destinations that are symlinks/junctions or reside inside any Cargo `target` directory.
pub fn validate_rescue_dest(dest_dir: &Path, known_target_dirs: &[PathBuf]) -> Result<()> {
    if is_reparse_or_symlink(dest_dir) {
        return Err(CoreError::SafetyRefused {
            path: dest_dir.to_path_buf(),
            reason: "Destination cannot be a symlink or junction.".into(),
        });
    }

    let dest_norm = normalize_lexical(dest_dir);
    for t in known_target_dirs {
        let t_norm = normalize_lexical(t);
        if is_path_within(&dest_norm, &t_norm, true) {
            return Err(CoreError::SafetyRefused {
                path: dest_dir.to_path_buf(),
                reason: "Destination cannot be inside a Cargo target directory — cleaning would delete rescued files.".into(),
            });
        }
        if dest_dir.exists() && t.exists() {
            if let (Ok(d_real), Ok(t_real)) = (canonical_clean(dest_dir), canonical_clean(t)) {
                if is_path_within(&d_real, &t_real, true) {
                    return Err(CoreError::SafetyRefused {
                        path: dest_dir.to_path_buf(),
                        reason: "Destination resolves inside a Cargo target directory — cleaning would delete rescued files.".into(),
                    });
                }
            }
        }
    }

    // Also refuse any ancestor named `target` that carries Cargo build evidence.
    for anc in dest_dir.ancestors() {
        let is_target_name = anc
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("target"))
            .unwrap_or(false);
        if is_target_name && anc.is_dir() && crate::safety::has_cargo_target_evidence(anc) {
            return Err(CoreError::SafetyRefused {
                path: dest_dir.to_path_buf(),
                reason: format!(
                    "Destination is inside Cargo target directory {}. Choose a folder outside target/.",
                    anc.display()
                ),
            });
        }
    }

    Ok(())
}

fn normalize_lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// Computes total size of a folder without following symlinks or junctions.
pub fn dir_size_bytes(root: &Path) -> u64 {
    if !root.is_dir() || is_reparse_or_symlink(root) {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if is_reparse_or_symlink(&p) {
                continue;
            }
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if meta.is_dir() {
                    total = total.saturating_add(dir_size_bytes(&p));
                } else {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    total
}

/// Copies rescuable artifacts (`.exe`, `.msi`, `.dmg`, `.AppImage`) into `dest_dir`.
/// Preserves relative subdirectories when `target_dir` is provided so different profiles
/// and target triples never collide. Never overwrites existing files and refuses any
/// destination inside a Cargo `target` directory.
pub fn rescue_artifacts(artifacts: &[ArtifactInfo], dest_dir: &Path) -> Result<RescueResult> {
    rescue_artifacts_structured(artifacts, None, dest_dir, &[])
}

pub fn rescue_artifacts_structured(
    artifacts: &[ArtifactInfo],
    target_dir: Option<&Path>,
    dest_dir: &Path,
    known_target_dirs: &[PathBuf],
) -> Result<RescueResult> {
    validate_rescue_dest(dest_dir, known_target_dirs)?;
    fs::create_dir_all(dest_dir).map_err(|e| CoreError::io(dest_dir, e))?;

    let mut copied = Vec::new();
    let mut skipped = Vec::new();
    let mut total_bytes = 0u64;

    for art in artifacts {
        if !art.path.is_file() || is_reparse_or_symlink(&art.path) {
            skipped.push(format!("Missing or symlink: {}", art.path.display()));
            continue;
        }
        let Ok(src_real) = canonical_clean(&art.path) else {
            skipped.push(format!("Could not resolve: {}", art.path.display()));
            continue;
        };

        // Keep different profiles and target triples separated under `dest_dir`.
        let rel_dir = target_dir
            .and_then(|td| art.path.strip_prefix(td).ok())
            .and_then(|rel| rel.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| {
                let mut sub = PathBuf::new();
                if let Some(ref prof) = art.profile {
                    sub.push(prof);
                }
                sub
            });

        let target_subdir = if rel_dir.as_os_str().is_empty() {
            dest_dir.to_path_buf()
        } else {
            dest_dir.join(&rel_dir)
        };
        if let Err(e) = fs::create_dir_all(&target_subdir) {
            skipped.push(format!("Failed to create folder for {}: {e}", art.name));
            continue;
        }

        let target_file = unique_dest_path(&target_subdir, &art.name);
        match fs::copy(&src_real, &target_file) {
            Ok(bytes) => {
                total_bytes = total_bytes.saturating_add(bytes);
                copied.push(target_file);
            }
            Err(e) => {
                skipped.push(format!("Failed to copy {}: {e}", art.name));
            }
        }
    }

    Ok(RescueResult {
        copied,
        skipped,
        total_bytes,
    })
}

fn unique_dest_path(dest_dir: &Path, filename: &str) -> PathBuf {
    let candidate = dest_dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("artifact");
    let ext = Path::new(filename).extension().and_then(|e| e.to_str());

    for n in 1..1000 {
        let new_name = match ext {
            Some(e) => format!("{stem}-{n}.{e}"),
            None => format!("{stem}-{n}"),
        };
        let p = dest_dir.join(new_name);
        if !p.exists() {
            return p;
        }
    }
    candidate
}

/// Returns the bytes actually freed on disk for a removed item.
/// Recycle Bin moves free 0 bytes until the bin is emptied.
pub fn reported_freed_bytes(mode: DeleteMode, item_bytes: u64) -> u64 {
    match mode {
        DeleteMode::Permanent => item_bytes,
        DeleteMode::RecycleBin => 0,
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
