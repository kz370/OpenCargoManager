use crate::db::Database;
use crate::error::{CoreError, Result};
use crate::model::{
    ArtifactInfo, CleanEntryResult, CleanEntryStatus, CleanPlan, CleanupSummary, DeleteMode, Item,
    PlanWarning, RescueResult, Safety,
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
    mut on_item: F,
) -> Result<CleanupSummary>
where
    F: FnMut(&CleanEntryResult),
{
    let started_at = now_secs();
    let monitor = ProcessMonitor::new();
    let cache_busy = is_cache_in_use(cargo_home, &monitor);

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
        let delete_res = match stored.plan.delete_mode {
            DeleteMode::Permanent => remove_dir_safe(&real),
            DeleteMode::RecycleBin => {
                trash::delete(&real).map_err(|e| std::io::Error::other(e.to_string()))
            }
        };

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

/// Safely removes a directory tree without ever following symlinks or Windows junctions.
/// Removes symlink entries themselves only if they are children inside the verified tree,
/// never recursing into their targets.
fn remove_dir_safe(root: &Path) -> std::io::Result<()> {
    if is_reparse_or_symlink(root) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Refusing to follow symlink or junction",
        ));
    }

    let entries = fs::read_dir(root)?;
    for entry in entries {
        let entry = entry?;
        let p = entry.path();
        if is_reparse_or_symlink(&p) {
            // Remove only the link entry itself, never descend into target
            let meta = fs::symlink_metadata(&p)?;
            if meta.is_dir() {
                fs::remove_dir(&p)?;
            } else {
                fs::remove_file(&p)?;
            }
            continue;
        }
        let meta = fs::symlink_metadata(&p)?;
        if meta.is_dir() {
            remove_dir_safe(&p)?;
        } else {
            // Handle read-only files on Windows (e.g. git packfiles)
            #[cfg(windows)]
            {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    #[allow(clippy::permissions_set_readonly_false)]
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(&p, perms);
                }
            }
            fs::remove_file(&p)?;
        }
    }
    fs::remove_dir(root)
}

/// Copies rescuable artifacts (`.exe`, `.msi`, `.dmg`, `.AppImage`) into `dest_dir`.
/// Never overwrites an existing destination file silently; appends a numeric suffix if needed.
pub fn rescue_artifacts(artifacts: &[ArtifactInfo], dest_dir: &Path) -> Result<RescueResult> {
    if is_reparse_or_symlink(dest_dir) {
        return Err(CoreError::SafetyRefused {
            path: dest_dir.to_path_buf(),
            reason: "Destination cannot be a symlink or junction.".into(),
        });
    }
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

        let target_file = unique_dest_path(dest_dir, &art.name);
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
