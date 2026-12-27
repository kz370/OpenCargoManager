use crate::error::{CoreError, Result};
use crate::model::{ProjectRecord, Safety, ScanProgressEvent};
use crate::safety::{
    canonical_clean, has_cargo_target_evidence, is_reparse_or_symlink, paths_equal,
    strip_verbatim_prefix, ProcessMonitor,
};
use crate::sizing::analyze_target_dir;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::collections::{BTreeMap, HashSet};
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
    pub has_target: bool,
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
    on_progress: F,
) -> Result<(Vec<DiscoveredTarget>, Vec<String>)>
where
    F: FnMut(ScanProgressEvent),
{
    let cargo_home = crate::cache::resolve_cargo_home();
    let env_target = std::env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    discover_targets_with_config(
        roots,
        exclusion_patterns,
        Some(&cargo_home),
        env_target.as_deref(),
        cancel,
        on_progress,
    )
}

/// Variant of `discover_targets` accepting explicit `cargo_home` and `CARGO_TARGET_DIR`
/// override so global config resolution works cleanly and is deterministically testable.
pub fn discover_targets_with_config<F>(
    roots: &[PathBuf],
    exclusion_patterns: &[String],
    cargo_home: Option<&Path>,
    env_target_dir: Option<&Path>,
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
    let mut workspace_roots: HashSet<String> = HashSet::new();
    let mut workspace_member_roots: HashSet<String> = HashSet::new();
    let mut tauri_parent_roots: HashSet<String> = HashSet::new();

    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        if !root.is_dir() {
            warnings.push(format!(
                "Scan root does not exist or is not a folder: {}",
                root.display()
            ));
            continue;
        }
        if is_reparse_or_symlink(root) {
            warnings.push(format!(
                "Skipped symlink/junction scan root: {}",
                root.display()
            ));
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
            if scanned_dirs % 100 == 1 {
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
                let project_clean = canonical_clean(&dir).unwrap_or_else(|_| dir.clone());
                let pkey = norm_key(&project_clean);

                // Track workspace roots & member roots so members sharing a workspace target aren't duplicated.
                if info.is_workspace {
                    workspace_roots.insert(pkey.clone());
                    for mem in &info.workspace_members {
                        let resolved = resolve_workspace_members(&dir, mem);
                        for mdir in resolved {
                            if mdir.join("tauri.conf.json").is_file()
                                || mdir.join("src-tauri").join("tauri.conf.json").is_file()
                            {
                                tauri_parent_roots.insert(pkey.clone());
                            }
                            let m_clean = canonical_clean(&mdir).unwrap_or(mdir);
                            workspace_member_roots.insert(norm_key(&m_clean));
                        }
                    }
                }

                // If this is `src-tauri/`, remember its parent (and workspace grandparent) as Tauri app roots.
                if is_tauri
                    && dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case("src-tauri"))
                        .unwrap_or(false)
                {
                    if let Some(parent) = project_clean.parent() {
                        tauri_parent_roots.insert(norm_key(parent));
                        if let Some(grandparent) = parent.parent() {
                            let gp_key = norm_key(grandparent);
                            if workspace_roots.contains(&gp_key) {
                                tauri_parent_roots.insert(gp_key);
                            }
                        }
                    }
                }

                // Determine target dir: CARGO_TARGET_DIR -> upward .cargo/config(.toml) ->
                // global CARGO_HOME/config(.toml) -> default `<dir>/target`.
                let custom_target = find_custom_target_dir(&dir, cargo_home, env_target_dir);
                let target_candidate = custom_target.unwrap_or_else(|| dir.join("target"));

                // Never follow or record a symlinked/junctioned target directory (Rule 2).
                if target_candidate.exists() && is_reparse_or_symlink(&target_candidate) {
                    continue;
                }

                let target_has_evidence =
                    target_candidate.is_dir() && has_cargo_target_evidence(&target_candidate);

                let real_target = if target_has_evidence {
                    canonical_clean(&target_candidate)
                        .unwrap_or_else(|_| strip_verbatim_prefix(&target_candidate))
                } else {
                    strip_verbatim_prefix(&target_candidate)
                };
                let tkey = norm_key(&real_target);

                if target_has_evidence {
                    // Skip target if explicitly excluded
                    if !is_excluded(&real_target, &exclusions) {
                        by_target
                            .entry(tkey)
                            .and_modify(|existing| {
                                if existing.is_orphan || !existing.has_target {
                                    existing.primary_root = project_clean.clone();
                                    existing.name = info.name.clone();
                                    existing.is_orphan = false;
                                    existing.has_target = true;
                                }
                                if !existing
                                    .shared_projects
                                    .iter()
                                    .any(|p| paths_equal(p, &project_clean))
                                {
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
                                has_target: true,
                            });
                    }
                } else if !workspace_member_roots.contains(&pkey)
                    && !is_excluded(&real_target, &exclusions)
                {
                    // Keep clean / unbuilt projects visible (0 B) so cleaned repos don't disappear.
                    // Skip workspace members without their own target dir so we don't clutter with subcrates.
                    let is_src_tauri_of_workspace = dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case("src-tauri"))
                        .unwrap_or(false)
                        && project_clean
                            .parent()
                            .map(|p| workspace_roots.contains(&norm_key(p)))
                            .unwrap_or(false);

                    if !is_src_tauri_of_workspace {
                        by_target.entry(tkey).or_insert_with(|| DiscoveredTarget {
                            primary_root: project_clean.clone(),
                            name: info.name.clone(),
                            target_path: real_target,
                            shared_projects: vec![project_clean],
                            is_tauri,
                            is_workspace: info.is_workspace,
                            is_orphan: false,
                            has_target: false,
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
                        has_target: true,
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
                if dname.eq_ignore_ascii_case("target")
                    && dir.join("pom.xml").is_file()
                    && !has_cargo_target_evidence(&p)
                {
                    continue;
                }
                stack.push(p);
            }
        }
    }

    let mut targets: Vec<DiscoveredTarget> = by_target.into_values().collect();
    // Propagate Tauri flag up to workspace roots that contain a `src-tauri/` app.
    for t in &mut targets {
        if !t.is_tauri && tauri_parent_roots.contains(&norm_key(&t.primary_root)) {
            t.is_tauri = true;
        }
    }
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
        let (items, artifacts, total_bytes, last_modified, in_use, in_use_reason, safety) =
            if target.has_target && target.target_path.is_dir() {
                let analysis =
                    analyze_target_dir(proj_root_opt, &target.target_path, monitor, cancel)?;
                let in_use = analysis.in_use_reason.is_some();
                let safety = if analysis.items.is_empty() {
                    Safety::Keep
                } else if analysis.items.iter().all(|i| i.safety == Safety::Safe) {
                    Safety::Safe
                } else if analysis
                    .items
                    .iter()
                    .any(|i| i.safety == Safety::NeedsInternet)
                {
                    Safety::NeedsInternet
                } else {
                    Safety::SlowRebuild
                };
                (
                    analysis.items,
                    analysis.artifacts,
                    analysis.total_bytes,
                    analysis.last_modified,
                    in_use,
                    analysis.in_use_reason,
                    safety,
                )
            } else {
                // Clean / unbuilt project: still show it in the list with 0 B.
                let mtime = fs::symlink_metadata(target.primary_root.join("Cargo.toml"))
                    .ok()
                    .map(|m| crate::sizing::mtime_secs(&m))
                    .unwrap_or(0);
                (Vec::new(), Vec::new(), 0, mtime, false, None, Safety::Keep)
            };

        let has_target = target.has_target && target.target_path.is_dir();
        let record = ProjectRecord {
            id: 0,
            root_path: target.primary_root,
            name: target.name,
            target_path: target.target_path,
            shared_projects: target.shared_projects,
            is_tauri: target.is_tauri,
            is_workspace: target.is_workspace,
            is_orphan: target.is_orphan,
            has_target,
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

/// Resolves a project's effective target directory using Cargo's precedence:
/// 1. `CARGO_TARGET_DIR` environment variable (relative to `project_dir`)
/// 2. Nearest `.cargo/config.toml` or `.cargo/config` walking upward to filesystem root
/// 3. Global `$CARGO_HOME/config.toml` or `$CARGO_HOME/config` (even for projects outside home)
pub fn find_custom_target_dir(
    project_dir: &Path,
    cargo_home: Option<&Path>,
    env_target_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(env_td) = env_target_dir {
        if !env_td.as_os_str().is_empty() {
            return Some(if env_td.is_absolute() {
                env_td.to_path_buf()
            } else {
                project_dir.join(env_td)
            });
        }
    }

    let mut cur = Some(project_dir);
    while let Some(dir) = cur {
        if let Some(td) = read_target_dir_from_cargo_dir(dir) {
            return Some(td);
        }
        cur = dir.parent();
    }

    if let Some(ch) = cargo_home {
        if let Some(td) = read_target_dir_from_config_parent(ch, project_dir) {
            return Some(td);
        }
    }

    None
}

fn read_target_dir_from_cargo_dir(parent_dir: &Path) -> Option<PathBuf> {
    for rel in [".cargo/config.toml", ".cargo/config"] {
        let cfg = parent_dir.join(rel);
        if let Some(td) = read_target_dir_from_file(&cfg, parent_dir) {
            return Some(td);
        }
    }
    None
}

fn read_target_dir_from_config_parent(cargo_home: &Path, fallback_base: &Path) -> Option<PathBuf> {
    // In `$CARGO_HOME`, config files sit directly in `cargo_home` (`config.toml` / `config`).
    // Relative `build.target-dir` values resolve against the project's base directory when
    // configured globally outside the project tree (matching `cargo build` when run inside a project).
    for name in ["config.toml", "config"] {
        let cfg = cargo_home.join(name);
        if let Some(td) = read_target_dir_from_file(&cfg, fallback_base) {
            return Some(td);
        }
    }
    None
}

fn read_target_dir_from_file(cfg: &Path, relative_base: &Path) -> Option<PathBuf> {
    if !cfg.is_file() || is_reparse_or_symlink(cfg) {
        return None;
    }
    let content = fs::read_to_string(cfg).ok()?;
    let val = toml::from_str::<toml::Value>(&content).ok()?;
    let td = val
        .get("build")
        .and_then(|b| b.get("target-dir"))
        .and_then(|v| v.as_str())?;
    if td.is_empty() {
        return None;
    }
    let p = PathBuf::from(td);
    Some(if p.is_absolute() {
        p
    } else {
        relative_base.join(p)
    })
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
