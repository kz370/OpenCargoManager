use crate::model::{
    AutoCleanConfig, Item, ItemKind, ProjectRecord, ProjectSettings, RuleCandidate, RuleReport,
    RuleSkip, RuleWarning, Safety,
};
use crate::safety::{is_path_within, strip_verbatim_prefix};
use crate::sizing::deduplicated_total_bytes;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use sysinfo::Disks;

pub const BYTES_PER_GB: u64 = 1024 * 1024 * 1024;
/// Warn when a configured limit is lower than this floor (unless a project-specific estimate is larger).
pub const FRESH_BUILD_WARN_MIN_BYTES: u64 = 2 * BYTES_PER_GB;

/// Normalizes a project/target path as a stable key for `project_settings`.
pub fn normalize_project_key(path: &Path) -> String {
    let s = strip_verbatim_prefix(path)
        .to_string_lossy()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    let mut trimmed = s;
    while trimmed.len() > 1 && trimmed.ends_with(std::path::MAIN_SEPARATOR) {
        if cfg!(windows) && trimmed.len() == 3 && trimmed.as_bytes()[1] == b':' {
            break;
        }
        trimmed.pop();
    }
    #[cfg(windows)]
    {
        trimmed.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed
    }
}

/// Returns free disk space (bytes) on the mount point containing `path`, if detectable.
pub fn free_bytes_for_path(path: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list();
    let target = strip_verbatim_prefix(path);
    let mut best: Option<(usize, u64)> = None;
    for disk in disks.list() {
        let mount = strip_verbatim_prefix(disk.mount_point());
        if is_path_within(&target, &mount, true) {
            let depth = mount.components().count();
            if best.map(|(d, _)| depth >= d).unwrap_or(true) {
                best = Some((depth, disk.available_space()));
            }
        }
    }
    best.map(|(_, bytes)| bytes)
}

/// Evaluates all auto-clean and per-project size-limit rules purely in `ocm-core`.
/// Never touches the filesystem or deletes anything — returns an exact explanation of
/// what would be deleted, what was skipped, and any warnings.
pub fn evaluate_rules(
    projects: &[ProjectRecord],
    project_settings: &[ProjectSettings],
    config: &AutoCleanConfig,
    now_secs: u64,
    free_bytes_lookup: &dyn Fn(&Path) -> Option<u64>,
) -> RuleReport {
    let settings_map: HashMap<String, &ProjectSettings> = project_settings
        .iter()
        .map(|s| (normalize_project_key(Path::new(&s.path)), s))
        .collect();

    let mut candidates: Vec<RuleCandidate> = Vec::new();
    let mut skipped: Vec<RuleSkip> = Vec::new();
    let mut warnings: Vec<RuleWarning> = Vec::new();
    let mut chosen_item_ids: HashSet<u64> = HashSet::new();
    let mut chosen_items: Vec<Item> = Vec::new();

    let min_free_bytes = config.min_free_gb.saturating_mul(BYTES_PER_GB);
    let stale_secs = config.stale_days.saturating_mul(86_400);
    // Enforce a minimum idle safety floor of 30 minutes even if someone sets a smaller value.
    let idle_secs = config.idle_minutes.max(30).saturating_mul(60);

    // Global warning when default limit is very small
    if config.size_limit_enabled {
        let default_bytes = config.size_limit_default_gb.saturating_mul(BYTES_PER_GB);
        if default_bytes < FRESH_BUILD_WARN_MIN_BYTES {
            warnings.push(RuleWarning {
                project_id: None,
                project_name: None,
                message: format!(
                    "Global size limit ({} GB) is below 2 GB — this is smaller than a typical fresh build and may cause constant recompiling.",
                    config.size_limit_default_gb
                ),
            });
        }
    }

    for proj in projects {
        let key_root = normalize_project_key(&proj.root_path);
        let key_target = normalize_project_key(&proj.target_path);
        let ps = settings_map
            .get(&key_root)
            .or_else(|| settings_map.get(&key_target))
            .copied();

        // Effective size limit for this project (per-project override > global default)
        let limit_enabled = ps
            .and_then(|s| s.size_limit_enabled)
            .unwrap_or(config.size_limit_enabled);
        let limit_bytes = ps
            .and_then(|s| s.size_limit_gb)
            .map(|gb| (gb.max(0.0) * (BYTES_PER_GB as f64)).round() as u64)
            .unwrap_or_else(|| config.size_limit_default_gb.saturating_mul(BYTES_PER_GB));

        // Warn when a limit is smaller than the project's smallest non-incremental profile
        // (or the 2 GB baseline floor).
        if limit_enabled && proj.has_target {
            if let Some(fresh_floor) = estimate_fresh_build_bytes(proj) {
                if limit_bytes < fresh_floor {
                    warnings.push(RuleWarning {
                        project_id: Some(proj.id),
                        project_name: Some(proj.name.clone()),
                        message: format!(
                            "Limit ({:.1} GB) is below {}'s estimated fresh build size ({:.1} GB) and will cause constant recompiling.",
                            limit_bytes as f64 / BYTES_PER_GB as f64,
                            proj.name,
                            fresh_floor as f64 / BYTES_PER_GB as f64
                        ),
                    });
                }
            } else if limit_bytes < FRESH_BUILD_WARN_MIN_BYTES {
                warnings.push(RuleWarning {
                    project_id: Some(proj.id),
                    project_name: Some(proj.name.clone()),
                    message: format!(
                        "Limit ({:.1} GB) on {} is below 2.0 GB and may cause constant recompiling.",
                        limit_bytes as f64 / BYTES_PER_GB as f64,
                        proj.name
                    ),
                });
            }
        }

        // Skip projects with no build output on disk
        if proj.items.is_empty() || proj.total_bytes == 0 {
            continue;
        }

        // Rule: Excluded projects are skipped completely
        if ps.map(|s| s.excluded).unwrap_or(false) {
            skipped.push(RuleSkip {
                project_id: proj.id,
                project_name: proj.name.clone(),
                path: proj.target_path.clone(),
                reason: "Excluded from scanning and auto clean.".into(),
            });
            continue;
        }

        // Rule: Never clean pin always wins
        if ps.map(|s| s.never_clean).unwrap_or(false) {
            skipped.push(RuleSkip {
                project_id: proj.id,
                project_name: proj.name.clone(),
                path: proj.target_path.clone(),
                reason: "Pinned as Never clean.".into(),
            });
            continue;
        }

        // Rule: Never touch busy projects
        if proj.in_use {
            skipped.push(RuleSkip {
                project_id: proj.id,
                project_name: proj.name.clone(),
                path: proj.target_path.clone(),
                reason: proj
                    .in_use_reason
                    .clone()
                    .unwrap_or_else(|| "Project is currently in use.".into()),
            });
            continue;
        }

        // Rule: Only clean projects idle for at least 30 minutes
        let age_secs = now_secs.saturating_sub(proj.last_modified);
        if proj.last_modified > 0 && age_secs < idle_secs {
            let mins = age_secs / 60;
            skipped.push(RuleSkip {
                project_id: proj.id,
                project_name: proj.name.clone(),
                path: proj.target_path.clone(),
                reason: format!(
                    "Modified {} min ago (must be idle at least {} min).",
                    mins,
                    idle_secs / 60
                ),
            });
            continue;
        }

        let mut proj_selected_ids: HashSet<u64> = HashSet::new();
        let mut proj_selected_items: Vec<Item> = Vec::new();

        // --- Trigger 1: Stale project (not built for N days) ---
        let is_stale = config.stale_days > 0 && proj.last_modified > 0 && age_secs >= stale_secs;
        // --- Trigger 2: Low free disk space on project's drive ---
        let free_opt = free_bytes_lookup(&proj.target_path);
        let is_low_disk = config.min_free_gb > 0
            && free_opt
                .map(|avail| avail < min_free_bytes)
                .unwrap_or(false);

        if is_stale || is_low_disk {
            let (rule_tag, reason) = if is_stale && is_low_disk {
                (
                    "stale+lowDisk",
                    format!(
                        "Not built for {} d (limit {} d) and free disk below {} GB.",
                        age_secs / 86_400,
                        config.stale_days,
                        config.min_free_gb
                    ),
                )
            } else if is_stale {
                (
                    "stale",
                    format!(
                        "Not built for {} d (limit {} d).",
                        age_secs / 86_400,
                        config.stale_days
                    ),
                )
            } else {
                let avail_gb = free_opt.unwrap_or(0) as f64 / BYTES_PER_GB as f64;
                (
                    "lowDisk",
                    format!(
                        "Free disk space ({avail_gb:.1} GB) is below {} GB.",
                        config.min_free_gb
                    ),
                )
            };

            // Default scope for stale/low-disk auto-clean is incremental data only.
            // Release output is strictly opt-in.
            for item in &proj.items {
                if item.safety == Safety::Keep || item.in_use {
                    continue;
                }
                let is_release = is_release_item(item);
                let eligible = if item.kind == ItemKind::Incremental {
                    !is_release || config.include_release
                } else {
                    is_release && config.include_release
                };

                if eligible && proj_selected_ids.insert(item.id) {
                    proj_selected_items.push(item.clone());
                    candidates.push(RuleCandidate {
                        project_id: proj.id,
                        project_name: proj.name.clone(),
                        item_id: item.id,
                        path: item.path.clone(),
                        kind: item.kind,
                        bytes: item.bytes,
                        reason: reason.clone(),
                        rule: rule_tag.into(),
                    });
                }
            }
        }

        // --- Trigger 3: Per-project size limit ---
        if limit_enabled && proj.total_bytes > limit_bytes {
            let mut remaining_bytes =
                estimated_remaining_bytes(&proj.items, proj.total_bytes, &proj_selected_items);

            if remaining_bytes > limit_bytes {
                // Strict removal order:
                // 1) Incremental
                // 2) Older target triples
                // 3) Least recently built profiles
                // Stop as soon as remaining_bytes <= limit_bytes!
                let mut ordered: Vec<&Item> = proj
                    .items
                    .iter()
                    .filter(|i| {
                        i.safety != Safety::Keep
                            && !i.in_use
                            && !proj_selected_ids.contains(&i.id)
                            && (!is_release_item(i) || config.include_release)
                    })
                    .collect();

                ordered.sort_by_key(|i| {
                    let tier = match i.kind {
                        ItemKind::Incremental => 0u8,
                        ItemKind::TargetTriple => 1u8,
                        ItemKind::Profile => 2u8,
                        _ => 3u8,
                    };
                    (tier, i.last_modified, i.id)
                });

                let mut protected_release_bytes = 0u64;
                if !config.include_release {
                    protected_release_bytes = proj
                        .items
                        .iter()
                        .filter(|i| is_release_item(i) && i.kind != ItemKind::Incremental)
                        .map(|i| i.bytes)
                        .sum();
                }

                for item in ordered {
                    if remaining_bytes <= limit_bytes {
                        break;
                    }
                    // If this item covers already-selected children, don't double-subtract
                    if proj_selected_ids.insert(item.id) {
                        proj_selected_items.push(item.clone());
                        remaining_bytes = estimated_remaining_bytes(
                            &proj.items,
                            proj.total_bytes,
                            &proj_selected_items,
                        );
                        candidates.push(RuleCandidate {
                            project_id: proj.id,
                            project_name: proj.name.clone(),
                            item_id: item.id,
                            path: item.path.clone(),
                            kind: item.kind,
                            bytes: item.bytes,
                            reason: format!(
                                "Over size limit ({:.1} GB > {:.1} GB); removing in order (incremental → target triples → oldest profile).",
                                proj.total_bytes as f64 / BYTES_PER_GB as f64,
                                limit_bytes as f64 / BYTES_PER_GB as f64
                            ),
                            rule: "sizeLimit".into(),
                        });
                    }
                }

                // If still over limit, explain clearly why it could not be met!
                if remaining_bytes > limit_bytes {
                    let mut reasons = Vec::new();
                    if protected_release_bytes > 0 {
                        reasons.push(format!(
                            "release output is protected ({:.1} GB)",
                            protected_release_bytes as f64 / BYTES_PER_GB as f64
                        ));
                    }
                    if proj.items.iter().any(|i| i.in_use) {
                        reasons.push("some items are in use".into());
                    }
                    if reasons.is_empty() {
                        reasons.push("no eligible items remain".into());
                    }
                    warnings.push(RuleWarning {
                        project_id: Some(proj.id),
                        project_name: Some(proj.name.clone()),
                        message: format!(
                            "{} cannot reach its {:.1} GB limit ({:.1} GB would remain): {}.",
                            proj.name,
                            limit_bytes as f64 / BYTES_PER_GB as f64,
                            remaining_bytes as f64 / BYTES_PER_GB as f64,
                            reasons.join(", ")
                        ),
                    });
                }
            }
        }

        // Accumulate project selections into global deduplicated report
        for item in proj_selected_items {
            if chosen_item_ids.insert(item.id) {
                chosen_items.push(item);
            }
        }
    }

    // Remove redundant child candidates when their parent profile/triple is also selected.
    let mut item_ids: Vec<u64> = chosen_items.iter().map(|i| i.id).collect();
    item_ids.sort_unstable();
    let total_bytes = deduplicated_total_bytes(&chosen_items);

    RuleReport {
        candidates,
        skipped,
        warnings,
        total_bytes,
        item_ids,
        evaluated_at: now_secs,
    }
}

pub fn is_release_item(item: &Item) -> bool {
    if item.profile.as_deref() == Some("release") {
        return true;
    }
    let name = item.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.eq_ignore_ascii_case("release")
}

/// Estimates bytes remaining after deleting `selected` from `all_items`, accounting
/// for parent/child overlap (e.g. `debug` contains `debug/incremental`).
fn estimated_remaining_bytes(all_items: &[Item], project_total: u64, selected: &[Item]) -> u64 {
    let selected_paths: Vec<&Path> = selected.iter().map(|i| i.path.as_path()).collect();
    let removed_est = deduplicated_total_bytes(selected);
    // Double-check against any remaining items not covered by selected_paths
    let remaining_items: Vec<Item> = all_items
        .iter()
        .filter(|i| {
            !selected_paths
                .iter()
                .any(|sp| is_path_within(&i.path, sp, true))
        })
        .cloned()
        .collect();
    if remaining_items.is_empty() && !selected.is_empty() {
        // Might still have unindexed dirs like `doc` or `tmp`, so fall back to subtraction
        return project_total.saturating_sub(removed_est);
    }
    project_total.saturating_sub(removed_est)
}

/// Rough fresh-build size estimate: smallest non-incremental profile size (excluding incremental cache).
fn estimate_fresh_build_bytes(proj: &ProjectRecord) -> Option<u64> {
    let mut best: Option<u64> = None;
    for item in &proj.items {
        if item.kind == ItemKind::Incremental {
            continue;
        }
        if matches!(item.kind, ItemKind::Profile | ItemKind::TargetTriple) && item.bytes > 0 {
            let inc_bytes: u64 = proj
                .items
                .iter()
                .filter(|c| {
                    c.kind == ItemKind::Incremental && is_path_within(&c.path, &item.path, false)
                })
                .map(|c| c.bytes)
                .sum();
            let base = item.bytes.saturating_sub(inc_bytes);
            if base > 0 {
                best = Some(best.map(|b| b.min(base)).unwrap_or(base));
            }
        }
    }
    best
}
