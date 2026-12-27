use crate::error::{CoreError, Result};
use crate::model::{ArtifactInfo, Item, ItemKind, Safety};
use crate::safety::{is_reparse_or_symlink, ProcessMonitor};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[derive(Debug, Clone, Default)]
pub struct SizeResult {
    pub bytes: u64,
    pub latest_modified: u64,
    pub file_count: u64,
}

/// Computes the total size (in bytes) and latest modification timestamp of a directory
/// without ever following symlinks or Windows junctions.
/// Respects `cancel` cooperatively.
pub fn dir_size(path: &Path, cancel: &AtomicBool) -> Result<SizeResult> {
    if is_reparse_or_symlink(path) {
        return Ok(SizeResult::default());
    }

    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(SizeResult::default());
    };
    if meta.is_file() {
        return Ok(SizeResult {
            bytes: meta.len(),
            latest_modified: mtime_secs(&meta),
            file_count: 1,
        });
    }
    if !meta.is_dir() {
        return Ok(SizeResult::default());
    }

    let mut total_bytes = 0u64;
    let mut latest_modified = mtime_secs(&meta);
    let mut file_count = 0u64;
    #[cfg(unix)]
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();

    // Split top-level entries across rayon threads for speed on large target dirs.
    let Ok(top_entries) = fs::read_dir(path) else {
        return Ok(SizeResult {
            bytes: 0,
            latest_modified,
            file_count: 0,
        });
    };

    let mut subdirs = Vec::new();
    for entry in top_entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let p = entry.path();
        if is_reparse_or_symlink(&p) {
            continue;
        }
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        let mt = mtime_secs(&m);
        if mt > latest_modified {
            latest_modified = mt;
        }
        if m.is_file() {
            #[cfg(unix)]
            {
                if m.nlink() > 1 && !seen_inodes.insert((m.dev(), m.ino())) {
                    continue;
                }
            }
            total_bytes = total_bytes.saturating_add(m.len());
            file_count += 1;
        } else if m.is_dir() {
            subdirs.push(p);
        }
    }

    let sub_results: Result<Vec<SizeResult>> = subdirs
        .par_iter()
        .map(|sub| dir_size_single_thread(sub, cancel))
        .collect();

    for res in sub_results? {
        total_bytes = total_bytes.saturating_add(res.bytes);
        if res.latest_modified > latest_modified {
            latest_modified = res.latest_modified;
        }
        file_count = file_count.saturating_add(res.file_count);
    }

    Ok(SizeResult {
        bytes: total_bytes,
        latest_modified,
        file_count,
    })
}

fn dir_size_single_thread(root: &Path, cancel: &AtomicBool) -> Result<SizeResult> {
    let mut stack = vec![root.to_path_buf()];
    let mut bytes = 0u64;
    let mut latest_modified = 0u64;
    let mut file_count = 0u64;
    #[cfg(unix)]
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
            let p = entry.path();
            if is_reparse_or_symlink(&p) {
                continue;
            }
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            let mt = mtime_secs(&m);
            if mt > latest_modified {
                latest_modified = mt;
            }
            if m.is_file() {
                #[cfg(unix)]
                {
                    if m.nlink() > 1 && !seen_inodes.insert((m.dev(), m.ino())) {
                        continue;
                    }
                }
                bytes = bytes.saturating_add(m.len());
                file_count += 1;
            } else if m.is_dir() {
                stack.push(p);
            }
        }
    }

    Ok(SizeResult {
        bytes,
        latest_modified,
        file_count,
    })
}

pub fn mtime_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Returns a fast, lightweight modification-timestamp fingerprint for a Cargo target directory
/// inspecting only `target/`, direct profile/triple folders, `deps/`, `.fingerprint/`, and `incremental/`.
/// Avoids recursively walking thousands of build files on incremental refreshes.
pub fn target_marker_signature(target_dir: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();

    let push_meta = |out: &mut Vec<String>, label: &str, p: &Path| {
        if let Ok(m) = fs::symlink_metadata(p) {
            let stamp = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| format!("{}.{}", d.as_secs(), d.subsec_nanos()))
                .unwrap_or_else(|| "0".into());
            out.push(format!("{label}={stamp}"));
        }
    };

    push_meta(&mut parts, ".", target_dir);
    let Ok(entries) = fs::read_dir(target_dir) else {
        return parts.join("|");
    };

    let mut subdirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !is_reparse_or_symlink(p))
        .collect();
    subdirs.sort();

    for sub in subdirs {
        let name = sub
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if looks_like_target_triple(&name) {
            push_meta(&mut parts, &name, &sub);
            if let Ok(tp_entries) = fs::read_dir(&sub) {
                let mut profiles: Vec<PathBuf> = tp_entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && !is_reparse_or_symlink(p))
                    .collect();
                profiles.sort();
                for prof in profiles {
                    let pname = prof.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let key = format!("{name}/{pname}");
                    push_meta(&mut parts, &key, &prof);
                    for marker in ["deps", ".fingerprint", "incremental"] {
                        let mp = prof.join(marker);
                        if mp.is_dir() {
                            push_meta(&mut parts, &format!("{key}/{marker}"), &mp);
                        }
                    }
                }
            }
        } else if is_profile_dir(&sub) {
            push_meta(&mut parts, &name, &sub);
            for marker in ["deps", ".fingerprint", "incremental"] {
                let mp = sub.join(marker);
                if mp.is_dir() {
                    push_meta(&mut parts, &format!("{name}/{marker}"), &mp);
                }
            }
        }
    }

    parts.join("|")
}

/// Checks whether a directory name looks like a Rust target triple (e.g., `x86_64-pc-windows-msvc`,
/// `aarch64-apple-darwin`, `wasm32-unknown-unknown`).
pub fn looks_like_target_triple(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "debug"
            | "release"
            | "tmp"
            | "doc"
            | "package"
            | "criterion"
            | "llvm-cov-target"
            | "flycheck"
            | "rls"
            | "nextest"
    ) {
        return false;
    }
    let parts: Vec<&str> = name.split('-').collect();
    if parts.len() < 2 {
        return false;
    }
    matches!(
        parts[0],
        "x86_64"
            | "i686"
            | "i586"
            | "aarch64"
            | "arm"
            | "armv7"
            | "wasm32"
            | "wasm64"
            | "riscv64gc"
            | "riscv32"
            | "powerpc64"
            | "powerpc64le"
            | "s390x"
            | "mips"
            | "mips64"
            | "loongarch64"
    )
}

/// Checks whether a subdirectory of `target/` or `target/<triple>/` is a Cargo profile directory.
fn is_profile_dir(dir: &Path) -> bool {
    if !dir.is_dir() || is_reparse_or_symlink(dir) {
        return false;
    }
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if matches!(name, "debug" | "release") {
        return true;
    }
    // Custom Cargo profile directories also hold `.fingerprint` or `deps` + `build`
    dir.join(".fingerprint").is_dir()
        || (dir.join("deps").is_dir()
            && (dir.join("incremental").is_dir() || dir.join("build").is_dir()))
}

pub struct TargetAnalysis {
    pub items: Vec<Item>,
    pub artifacts: Vec<ArtifactInfo>,
    pub total_bytes: u64,
    pub last_modified: u64,
    pub in_use_reason: Option<String>,
}

/// Breaks down a Cargo `target/` directory into rated `Item` entries (profiles, target triples,
/// and incremental subdirs) plus calculates deduplicated total bytes and finds rescuable artifacts.
pub fn analyze_target_dir(
    project_root: Option<&Path>,
    target_dir: &Path,
    monitor: &ProcessMonitor,
    cancel: &AtomicBool,
) -> Result<TargetAnalysis> {
    let mut items = Vec::new();
    let mut artifacts = Vec::new();
    let in_use_reason = monitor.check_path_in_use(project_root, target_dir);
    let in_use = in_use_reason.is_some();

    let Ok(entries) = fs::read_dir(target_dir) else {
        return Ok(TargetAnalysis {
            items,
            artifacts,
            total_bytes: 0,
            last_modified: 0,
            in_use_reason,
        });
    };

    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if is_reparse_or_symlink(&p) || !p.is_dir() {
            continue;
        }
        subdirs.push(p);
    }

    let mut total_bytes = 0u64;
    let mut last_modified = 0u64;

    for subdir in subdirs {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let Some(name) = subdir
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
        else {
            continue;
        };

        if name == "doc" || name == "tmp" || name == "package" {
            // Still count toward project total if present
            let sz = dir_size(&subdir, cancel)?;
            total_bytes = total_bytes.saturating_add(sz.bytes);
            last_modified = last_modified.max(sz.latest_modified);
            continue;
        }

        if looks_like_target_triple(&name) {
            // Inspect `<triple>/<profile>` entries
            let mut triple_bytes = 0u64;
            let mut triple_mtime = 0u64;
            let mut found_profile = false;
            if let Ok(triple_entries) = fs::read_dir(&subdir) {
                for te in triple_entries.flatten() {
                    let tp = te.path();
                    if is_reparse_or_symlink(&tp) || !tp.is_dir() {
                        continue;
                    }
                    let prof_name = tp
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    if is_profile_dir(&tp) {
                        found_profile = true;
                        let sz = dir_size(&tp, cancel)?;
                        triple_bytes = triple_bytes.saturating_add(sz.bytes);
                        triple_mtime = triple_mtime.max(sz.latest_modified);
                        let is_release = prof_name == "release";
                        let note = if is_release {
                            format!("Release build for {name}. May contain installers or binaries you want to rescue.")
                        } else {
                            format!("{prof_name} build for {name}. Full recompile required after removal.")
                        };
                        items.push(Item {
                            id: 0,
                            project_id: None,
                            kind: ItemKind::TargetTriple,
                            path: tp.clone(),
                            bytes: sz.bytes,
                            last_modified: sz.latest_modified,
                            safety: Safety::SlowRebuild,
                            in_use,
                            in_use_reason: in_use_reason.clone(),
                            note,
                            profile: Some(prof_name.clone()),
                            target_triple: Some(name.clone()),
                        });

                        let inc = tp.join("incremental");
                        if inc.is_dir() && !is_reparse_or_symlink(&inc) {
                            let inc_sz = dir_size(&inc, cancel)?;
                            if inc_sz.bytes > 0 {
                                items.push(Item {
                                    id: 0,
                                    project_id: None,
                                    kind: ItemKind::Incremental,
                                    path: inc,
                                    bytes: inc_sz.bytes,
                                    last_modified: inc_sz.latest_modified,
                                    safety: Safety::Safe,
                                    in_use,
                                    in_use_reason: in_use_reason.clone(),
                                    note: format!("Incremental compilation cache for {name}/{prof_name}. Recreated on next build."),
                                    profile: Some(prof_name.clone()),
                                    target_triple: Some(name.clone()),
                                });
                            }
                        }

                        collect_artifacts(&tp, Some(&prof_name), &mut artifacts);
                    }
                }
            }
            if !found_profile {
                let sz = dir_size(&subdir, cancel)?;
                triple_bytes = sz.bytes;
                triple_mtime = sz.latest_modified;
                if sz.bytes > 0 {
                    items.push(Item {
                        id: 0,
                        project_id: None,
                        kind: ItemKind::TargetTriple,
                        path: subdir.clone(),
                        bytes: sz.bytes,
                        last_modified: sz.latest_modified,
                        safety: Safety::SlowRebuild,
                        in_use,
                        in_use_reason: in_use_reason.clone(),
                        note: format!("Build output for target triple {name}."),
                        profile: None,
                        target_triple: Some(name),
                    });
                }
            }
            total_bytes = total_bytes.saturating_add(triple_bytes);
            last_modified = last_modified.max(triple_mtime);
        } else if is_profile_dir(&subdir) {
            let sz = dir_size(&subdir, cancel)?;
            total_bytes = total_bytes.saturating_add(sz.bytes);
            last_modified = last_modified.max(sz.latest_modified);
            let is_release = name == "release";
            let note = if is_release {
                "Release build output. May hold installers or binaries you want to rescue first."
                    .into()
            } else {
                format!("{name} build output. Removing forces a full recompile.")
            };

            items.push(Item {
                id: 0,
                project_id: None,
                kind: ItemKind::Profile,
                path: subdir.clone(),
                bytes: sz.bytes,
                last_modified: sz.latest_modified,
                safety: Safety::SlowRebuild,
                in_use,
                in_use_reason: in_use_reason.clone(),
                note,
                profile: Some(name.clone()),
                target_triple: None,
            });

            let inc = subdir.join("incremental");
            if inc.is_dir() && !is_reparse_or_symlink(&inc) {
                let inc_sz = dir_size(&inc, cancel)?;
                if inc_sz.bytes > 0 {
                    items.push(Item {
                        id: 0,
                        project_id: None,
                        kind: ItemKind::Incremental,
                        path: inc,
                        bytes: inc_sz.bytes,
                        last_modified: inc_sz.latest_modified,
                        safety: Safety::Safe,
                        in_use,
                        in_use_reason: in_use_reason.clone(),
                        note: format!(
                            "Incremental cache for {name}. Safely recreated on next build."
                        ),
                        profile: Some(name.clone()),
                        target_triple: None,
                    });
                }
            }

            collect_artifacts(&subdir, Some(&name), &mut artifacts);
        } else {
            // Other subdirectories inside target/ (e.g. criterion, flycheck)
            let sz = dir_size(&subdir, cancel)?;
            total_bytes = total_bytes.saturating_add(sz.bytes);
            last_modified = last_modified.max(sz.latest_modified);
        }
    }

    // Deduplicate artifacts by canonical-ish lowercase path
    let mut seen_artifacts = HashSet::new();
    artifacts.retain(|a| seen_artifacts.insert(a.path.clone()));
    artifacts.sort_by_key(|a| std::cmp::Reverse(a.bytes));

    Ok(TargetAnalysis {
        items,
        artifacts,
        total_bytes,
        last_modified,
        in_use_reason,
    })
}

/// Searches a profile directory for rescuable installers/executables (`.exe`, `.msi`, `.dmg`, `.AppImage`),
/// skipping intermediate directories (`deps`, `build`, `incremental`, `.fingerprint`).
pub fn collect_artifacts(profile_dir: &Path, profile: Option<&str>, out: &mut Vec<ArtifactInfo>) {
    let skip_dirs = ["deps", "build", "incremental", ".fingerprint", "examples"];
    let mut stack = vec![(profile_dir.to_path_buf(), 0usize)];

    while let Some((dir, depth)) = stack.pop() {
        if depth > 4 {
            continue;
        }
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
            if meta.is_dir() {
                let dname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if depth == 0 && skip_dirs.contains(&dname) {
                    continue;
                }
                // Recurse into `bundle/` (Tauri installers) and shallow subdirs
                if depth == 0 && dname == "bundle" || depth > 0 {
                    stack.push((p, depth + 1));
                }
            } else if meta.is_file() {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let is_appimage = ext == "appimage";
                if matches!(ext.as_str(), "exe" | "msi" | "dmg") || is_appimage {
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("artifact")
                        .to_string();
                    out.push(ArtifactInfo {
                        path: p,
                        name,
                        bytes: meta.len(),
                        extension: if is_appimage { "AppImage".into() } else { ext },
                        profile: profile.map(String::from),
                    });
                }
            }
        }
    }
}

/// Computes the deduplicated total byte size for a set of items, avoiding double-counting
/// when both a profile directory (e.g. `target/debug`) and its child (`target/debug/incremental`)
/// are selected together.
pub fn deduplicated_total_bytes(items: &[Item]) -> u64 {
    // Sort shorter paths first so ancestors are added before descendants.
    let mut sorted: Vec<&Item> = items.iter().collect();
    sorted.sort_by_key(|i| i.path.components().count());

    let mut accepted: Vec<&Path> = Vec::new();
    let mut total = 0u64;
    for item in sorted {
        let covered = accepted
            .iter()
            .any(|parent| crate::safety::is_path_within(&item.path, parent, true));
        if !covered {
            accepted.push(&item.path);
            total = total.saturating_add(item.bytes);
        }
    }
    total
}
