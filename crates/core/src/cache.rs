use crate::error::Result;
use crate::model::{Item, ItemKind, Safety};
use crate::safety::{is_cache_in_use, is_reparse_or_symlink, ProcessMonitor};
use crate::sizing::{dir_size, mtime_secs};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Resolves `CARGO_HOME` honoring the environment variable first, falling back to `~/.cargo`.
pub fn resolve_cargo_home() -> PathBuf {
    if let Ok(val) = std::env::var("CARGO_HOME") {
        let p = PathBuf::from(val);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".cargo")
}

/// Resolves `RUSTUP_HOME` honoring the environment variable first, falling back to `~/.rustup`.
pub fn resolve_rustup_home() -> PathBuf {
    if let Ok(val) = std::env::var("RUSTUP_HOME") {
        let p = PathBuf::from(val);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".rustup")
}

/// Scans `CARGO_HOME` and returns every known cache directory, protected file/directory,
/// and any unknown entry (marked `Keep` per safety principle 3 & risk table).
pub fn scan_cargo_cache(
    cargo_home: &Path,
    monitor: &ProcessMonitor,
    cancel: &AtomicBool,
) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    if !cargo_home.is_dir() {
        return Ok(items);
    }

    let cache_busy = is_cache_in_use(cargo_home, monitor);
    let in_use = cache_busy.is_some();

    // Known registry subdirectories
    let registry_dir = cargo_home.join("registry");
    if registry_dir.is_dir() && !is_reparse_or_symlink(&registry_dir) {
        let known_reg = [
            (
                "src",
                ItemKind::RegistrySrc,
                Safety::Safe,
                "Unpacked crate sources. Recreated locally from registry/cache when needed.",
            ),
            (
                "cache",
                ItemKind::RegistryCache,
                Safety::NeedsInternet,
                "Downloaded .crate archives. Requires internet to download again.",
            ),
            (
                "index",
                ItemKind::RegistryIndex,
                Safety::NeedsInternet,
                "Crate index metadata. Requires internet to fetch again.",
            ),
        ];

        for (sub, kind, safety, note) in known_reg {
            let p = registry_dir.join(sub);
            if p.is_dir() && !is_reparse_or_symlink(&p) {
                let sz = dir_size(&p, cancel)?;
                items.push(Item {
                    id: 0,
                    project_id: None,
                    kind,
                    path: p,
                    bytes: sz.bytes,
                    last_modified: sz.latest_modified,
                    safety,
                    in_use,
                    in_use_reason: cache_busy.clone(),
                    note: note.into(),
                    profile: None,
                    target_triple: None,
                });
            }
        }

        // Unknown entries inside registry/ -> Keep
        if let Ok(entries) = fs::read_dir(&registry_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if matches!(name.as_str(), "src" | "cache" | "index" | "CACHEDIR.TAG") {
                    continue;
                }
                let p = entry.path();
                if is_reparse_or_symlink(&p) {
                    continue;
                }
                let sz = dir_size(&p, cancel)?;
                items.push(Item {
                    id: 0,
                    project_id: None,
                    kind: ItemKind::Unknown,
                    path: p,
                    bytes: sz.bytes,
                    last_modified: sz.latest_modified,
                    safety: Safety::Keep,
                    in_use: false,
                    in_use_reason: None,
                    note: "Unrecognized registry folder. Kept safe until recognized.".into(),
                    profile: None,
                    target_triple: None,
                });
            }
        }
    }

    // Known git subdirectories
    let git_dir = cargo_home.join("git");
    if git_dir.is_dir() && !is_reparse_or_symlink(&git_dir) {
        let known_git = [
            (
                "checkouts",
                ItemKind::GitCheckout,
                Safety::Safe,
                "Checked-out git dependencies. Recreated locally from git/db.",
            ),
            (
                "db",
                ItemKind::GitDb,
                Safety::NeedsInternet,
                "Bare git repositories. Requires internet to clone again, and the remote may be gone.",
            ),
        ];

        for (sub, kind, safety, note) in known_git {
            let p = git_dir.join(sub);
            if p.is_dir() && !is_reparse_or_symlink(&p) {
                let sz = dir_size(&p, cancel)?;
                items.push(Item {
                    id: 0,
                    project_id: None,
                    kind,
                    path: p,
                    bytes: sz.bytes,
                    last_modified: sz.latest_modified,
                    safety,
                    in_use,
                    in_use_reason: cache_busy.clone(),
                    note: note.into(),
                    profile: None,
                    target_triple: None,
                });
            }
        }
    }

    // Protected files and folders inside CARGO_HOME (always Keep, never selectable)
    let protected_defs = [
        (
            "bin",
            "Installed Cargo binaries and rustup shims. Never deletable in this app.",
        ),
        (
            "config.toml",
            "Your Cargo configuration. Never deletable in this app.",
        ),
        (
            "config",
            "Legacy Cargo configuration file. Never deletable in this app.",
        ),
        (
            "credentials.toml",
            "Registry authentication tokens. Never deletable in this app.",
        ),
        (
            "credentials",
            "Legacy registry authentication tokens. Never deletable in this app.",
        ),
        (
            "env",
            "Shell environment script for Cargo. Never deletable in this app.",
        ),
    ];

    for (name, note) in protected_defs {
        let p = cargo_home.join(name);
        if !p.exists() || is_reparse_or_symlink(&p) {
            continue;
        }
        let (bytes, modified) = if p.is_dir() {
            let sz = dir_size(&p, cancel)?;
            (sz.bytes, sz.latest_modified)
        } else {
            let meta = fs::symlink_metadata(&p).ok();
            (
                meta.as_ref().map(|m| m.len()).unwrap_or(0),
                meta.as_ref().map(mtime_secs).unwrap_or(0),
            )
        };
        items.push(Item {
            id: 0,
            project_id: None,
            kind: ItemKind::Protected,
            path: p,
            bytes,
            last_modified: modified,
            safety: Safety::Keep,
            in_use: false,
            in_use_reason: None,
            note: note.into(),
            profile: None,
            target_triple: None,
        });
    }

    // Unknown top-level directories inside CARGO_HOME -> Keep
    let known_top = [
        "registry",
        "git",
        "bin",
        "config.toml",
        "config",
        "credentials.toml",
        "credentials",
        "env",
        ".package-cache",
        ".package-cache-mutate",
        ".global-cache",
        ".crates.toml",
        ".crates2.json",
    ];
    if let Ok(entries) = fs::read_dir(cargo_home) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if known_top.contains(&name.as_str()) {
                continue;
            }
            let p = entry.path();
            if is_reparse_or_symlink(&p) || !p.is_dir() {
                continue;
            }
            let sz = dir_size(&p, cancel)?;
            items.push(Item {
                id: 0,
                project_id: None,
                kind: ItemKind::Unknown,
                path: p,
                bytes: sz.bytes,
                last_modified: sz.latest_modified,
                safety: Safety::Keep,
                in_use: false,
                in_use_reason: None,
                note: "Unrecognized folder inside CARGO_HOME. Kept safe.".into(),
                profile: None,
                target_triple: None,
            });
        }
    }

    Ok(items)
}
