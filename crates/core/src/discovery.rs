use crate::error::{CoreError, Result};
use crate::model::{ProjectRecord, Safety, ScanProgressEvent};
use crate::safety::{
    canonical_clean, has_cargo_target_evidence, is_reparse_or_symlink, paths_equal,
    strip_verbatim_prefix, ProcessMonitor,
};
use crate::sizing::analyze_target_dir;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct DiscoveredTarget {
    pub primary_root: PathBuf,
    pub name: String,
    pub target_path: PathBuf,
    pub shared_projects: Vec<PathBuf>,
    pub is_tauri: bool,
    pub is_workspace: bool,
    pub is_orphan: bool,
}

#[derive(Debug, Clone)]
struct ManifestInfo {
    name: String,
    is_workspace: bool,
    has_tauri_dep: bool,
    workspace_members: Vec<String>,
}

/// Compiles user exclusion glob patterns into a `GlobSet`.
pub fn build_exclusion_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pat in patterns {
        let trimmed = pat.trim();
        if trimmed.is_empty() {
            continue;
        }
        let glob = Glob::new(trimmed).map_err(|e| CoreError::InvalidPattern {
            pattern: trimmed.to_string(),
            message: e.to_string(),
        })?;
        builder.add(glob);
    }
    builder.build().map_err(|e| CoreError::InvalidPattern {
        pattern: "*".into(),
        message: e.to_string(),
    })
}

fn is_excluded(path: &Path, exclusions: &GlobSet) -> bool {
    if exclusions.is_empty() {
        return false;
    }
    let clean = strip_verbatim_prefix(path);
    if exclusions.is_match(&clean) {
        return true;
    }
    if let Some(name) = clean.file_name() {
        if exclusions.is_match(name) {
            return true;
        }
    }
    false
}

/// Default directories skipped during recursive scanning for performance and noise reduction.
fn is_noise_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | ".hg"
            | ".svn"
            | ".venv"
            | "venv"
            | "__pycache__"
            | "$RECYCLE.BIN"
            | "System Volume Information"
    )
}

/// Walks scan roots without following symlinks or Windows junctions, discovering:
/// - Plain crates
/// - Workspaces
/// - Tauri apps (root or `src-tauri/`)
/// - Custom `target-dir` from `.cargo/config.toml` / `.cargo/config`
/// - Shared target directories (deduplicated with every owning project listed)
/// - Orphaned target directories (Cargo evidence present, no sibling `Cargo.toml`)
///
/// Ignores Maven `target/` and junctions/symlinks.
pub fn discover_targets<F>(
    roots: &[PathBuf],
    exclusion_patterns: &[String],
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<(Vec<DiscoveredTarget>, Vec<String>)>
where
    F: FnMut(ScanProgressEvent),
{
    let exclusions = build_exclusion_set(exclusion_patterns)?;
    let mut warnings = Vec::new();
    let mut scanned_dirs = 0u64;

    // Map canonical target dir -> discovered project references
    let mut by_target: BTreeMap<String, DiscoveredTarget> = BTreeMap::new();
    let mut manifest_dirs: HashMap<String, PathBuf> = HashMap::new();
    let mut workspace_member_roots: HashSet<String> = HashSet::new();

    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        if !root.is_dir() {
            warnings.push(format!("Scan root does not exist or is not a folder: {}", root.display()));
            continue;
        }
        if is_reparse_or_symlink(root) {
            warnings.push(format!("Skipped symlink/junction scan root: {}", root.display()));
            continue;
        }

        let mut stack = vec![strip_verbatim_prefix(root)];
        let mut visited_real: HashSet<String> = HashSet::new();

        while let Some(dir) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
            if is_reparse_or_symlink(&dir) {
                continue;
            }
            if is_excluded(&dir, &exclusions) {
                continue;
            }

            let key = norm_key(&dir);
            if !visited_real.insert(key) {
                continue;
            }

            scanned_dirs += 1;
            if scanned_dirs % 25 == 1 {
                on_progress(ScanProgressEvent {
                    phase: "discovering".into(),
                    scanned_dirs,
                    found_projects: by_target.len() as u64,
                    current_path: dir.to_string_lossy().to_string(),
                });
            }

            let manifest_path = dir.join("Cargo.toml");
            let has_manifest = manifest_path.is_file() && !is_reparse_or_symlink(&manifest_path);

            if has_manifest {
                let info = parse_manifest(&dir, &manifest_path);
                let is_tauri = is_tauri_project(&dir, &info);
                manifest_dirs.insert(norm_key(&dir), dir.clone());

                // Mark declared workspace member dirs so we don't report redundant orphans.
                if info.is_workspace {
                    for mem in &info.workspace_members {
                        let resolved = resolve_workspace_members(&dir, mem);
                        for mdir in resolved {
                            workspace_member_roots.insert(norm_key(&mdir));
                        }
                    }
                }

                // Determine target dir: check .cargo/config(.toml) then default `<dir>/target`
                let custom_target = find_custom_target_dir(&dir);
                let target_candidate = custom_target.unwrap_or_else(|| dir.join("target"));

                if target_candidate.is_dir()
                    && !is_reparse_or_symlink(&target_candidate)
                    && has_cargo_target_evidence(&target_candidate)
                {
                    let real_target = canonical_clean(&target_candidate)
                        .unwrap_or_else(|_| strip_verbatim_prefix(&target_candidate));
                    let tkey = norm_key(&real_target);
                    let project_clean = canonical_clean(&dir).unwrap_or_else(|_| dir.clone());

                    // Skip target if explicitly excluded
                    if !is_excluded(&real_target, &exclusions) {
                        by_target
                            .entry(tkey)
                            .and_modify(|existing| {
                                if existing.is_orphan {
                                    existing.primary_root = project_clean.clone();
                                    existing.name = info.name.clone();
                                    existing.is_orphan = false;
                                }
                                if !existing.shared_projects.iter().any(|p| paths_equal(p, &project_clean)) {
                                    existing.shared_projects.push(project_clean.clone());
                                }
                                existing.is_tauri |= is_tauri;
                                existing.is_workspace |= info.is_workspace;
                            })
                            .or_insert_with(|| DiscoveredTarget {
                                primary_root: project_clean.clone(),
                                name: info.name.clone(),
                                target_path: real_target,
                                shared_projects: vec![project_clean],
                                is_tauri,
                                is_workspace: info.is_workspace,
                                is_orphan: false,
                            });
                    }
                }
            } else if has_cargo_target_evidence(&dir) {
                // Standalone/orphaned Cargo target directory (no sibling Cargo.toml)
                let real_target =
                    canonical_clean(&dir).unwrap_or_else(|_| strip_verbatim_prefix(&dir));
                let tkey = norm_key(&real_target);
                let parent_has_manifest = real_target
                    .parent()
                    .map(|p| p.join("Cargo.toml").is_file())
                    .unwrap_or(false);

                if !parent_has_manifest && !is_excluded(&real_target, &exclusions) {
                    let name = real_target
                        .parent()
                        .and_then(|p| p.file_name())
                        .or_else(|| real_target.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("orphaned-target")
                        .to_string();

                    by_target.entry(tkey).or_insert_with(|| DiscoveredTarget {
                        primary_root: real_target
                            .parent()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| real_target.clone()),
                        name,
                        target_path: real_target,
                        shared_projects: Vec::new(),
                        is_tauri: false,
                        is_workspace: false,
                        is_orphan: true,
                    });
                }
                // Do not recurse inside a Cargo target directory.
                continue;
            }

            // Descend into child directories (skipping noise, symlinks/junctions, and Cargo target dirs)
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if is_reparse_or_symlink(&p) {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(&p) else {
                    continue;
                };
                if !meta.is_dir() {
                    continue;
                }
                let Some(dname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if is_noise_dir(dname) {
                    continue;
                }
                // Skip descending into `<project>/target` when sibling Cargo.toml exists
                if dname.eq_ignore_ascii_case("target") && has_manifest {
                    continue;
                }
                // Also skip descending into a directory that itself is a confirmed Cargo target
                // (we still push orphan candidates without sibling Cargo.toml so they get detected above).
                if dname.eq_ignore_ascii_case("target") && dir.join("pom.xml").is_file() && !has_cargo_target_evidence(&p) {
                    continue;
                }
                stack.push(p);
            }
        }
    }

    let mut targets: Vec<DiscoveredTarget> = by_target.into_values().collect();
    // Sort deterministically by name then target_path
    targets.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.target_path.cmp(&b.target_path))
    });

    Ok((targets, warnings))
}

/// Scans discovered targets to compute sizes, ratings, artifacts, and in-use status,
/// invoking `on_project` as each project finishes so the UI streams results live.
pub fn scan_and_size_targets<F>(
    discovered: Vec<DiscoveredTarget>,
    monitor: &ProcessMonitor,
    cancel: &AtomicBool,
    mut on_project: F,
) -> Result<Vec<ProjectRecord>>
where
    F: FnMut(&ProjectRecord),
{
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut results = Vec::with_capacity(discovered.len());
    for target in discovered {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let proj_root_opt = if target.is_orphan {
            None
        } else {
            Some(target.primary_root.as_path())
        };
        let analysis =
            analyze_target_dir(proj_root_opt, &target.target_path, monitor, cancel)?;
        let items = analysis.items;
        let artifacts = analysis.artifacts;
        let total_bytes = analysis.total_bytes;
        let last_modified = analysis.last_modified;
        let in_use_reason = analysis.in_use_reason;

        let in_use = in_use_reason.is_some();
        // Project-level safety summary: safest if only incremental exists, else worst deletable safety.
        let safety = if items.is_empty() {
            Safety::Keep
        } else if items.iter().all(|i| i.safety == Safety::Safe) {
            Safety::Safe
        } else if items.iter().any(|i| i.safety == Safety::NeedsInternet) {
            Safety::NeedsInternet
        } else {
            Safety::SlowRebuild
        };

        let record = ProjectRecord {
            id: 0,
            root_path: target.primary_root,
            name: target.name,
            target_path: target.target_path,
            shared_projects: target.shared_projects,
            is_tauri: target.is_tauri,
            is_workspace: target.is_workspace,
            is_orphan: target.is_orphan,
            total_bytes,
            last_modified,
            last_seen: now,
            in_use,
            in_use_reason,
            safety,
            items,
            artifacts,
        };
        on_project(&record);
        results.push(record);
    }

    Ok(results)
}

fn parse_manifest(project_dir: &Path, manifest_path: &Path) -> ManifestInfo {
    let fallback_name = project_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let Ok(content) = fs::read_to_string(manifest_path) else {
        return ManifestInfo {
            name: fallback_name,
            is_workspace: false,
            has_tauri_dep: false,
            workspace_members: Vec::new(),
        };
    };

    // Parse directly with `toml` so broken/incomplete manifests never stall scans.
    let Ok(val) = toml::from_str::<toml::Value>(&content) else {
        return ManifestInfo {
            name: fallback_name,
            is_workspace: false,
            has_tauri_dep: content.contains("tauri"),
            workspace_members: Vec::new(),
        };
    };

    let name = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(String::from)
        .unwrap_or(fallback_name);

    let is_workspace = val.get("workspace").is_some();
    let workspace_members = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let has_tauri_dep = ["dependencies", "build-dependencies", "dev-dependencies"]
        .iter()
        .any(|section| {
            val.get(section)
                .and_then(|s| s.as_table())
                .map(|t| t.contains_key("tauri") || t.contains_key("tauri-build"))
                .unwrap_or(false)
        });

    ManifestInfo {
        name,
        is_workspace,
        has_tauri_dep,
        workspace_members,
    }
}

fn is_tauri_project(dir: &Path, info: &ManifestInfo) -> bool {
    if info.has_tauri_dep {
        return true;
    }
    if dir.join("tauri.conf.json").is_file() {
        return true;
    }
    if dir.join("src-tauri").join("tauri.conf.json").is_file() {
        return true;
    }
    false
}

/// Walks upward from `project_dir` checking `.cargo/config.toml` and `.cargo/config`
/// for `[build] target-dir = "..."` (relative to the config's parent directory).
fn find_custom_target_dir(project_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(project_dir);
    for _ in 0..8 {
        let dir = cur?;
        for rel in [".cargo/config.toml", ".cargo/config"] {
            let cfg = dir.join(rel);
            if !cfg.is_file() || is_reparse_or_symlink(&cfg) {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&cfg) {
                if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                    if let Some(td) = val
                        .get("build")
                        .and_then(|b| b.get("target-dir"))
                        .and_then(|v| v.as_str())
                    {
                        let p = PathBuf::from(td);
                        return Some(if p.is_absolute() { p } else { dir.join(p) });
                    }
                }
            }
        }
        cur = dir.parent();
    }
    None
}

fn resolve_workspace_members(workspace_root: &Path, member_pattern: &str) -> Vec<PathBuf> {
    if !member_pattern.contains('*') {
        return vec![workspace_root.join(member_pattern)];
    }
    let Ok(glob) = Glob::new(member_pattern) else {
        return Vec::new();
    };
    let matcher = glob.compile_matcher();
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(workspace_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && !is_reparse_or_symlink(&p) {
                if let Ok(rel) = p.strip_prefix(workspace_root) {
                    if matcher.is_match(rel) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

fn norm_key(path: &Path) -> String {
    let s = strip_verbatim_prefix(path)
        .to_string_lossy()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    #[cfg(windows)]
    {
        s.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        s
    }
}
