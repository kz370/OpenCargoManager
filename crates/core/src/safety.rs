use crate::model::{ItemKind, Safety};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use sysinfo::{ProcessRefreshKind, RefreshKind, System, UpdateKind};

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Returns true if the given path is a symlink or (on Windows) a junction / reparse point.
/// Does not follow the link.
pub fn is_reparse_or_symlink(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Strip Windows verbatim prefix (`\\?\`) for clean display and comparison.
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Canonicalize a path and strip Windows verbatim prefix for comparison/display.
pub fn canonical_clean(path: &Path) -> std::io::Result<PathBuf> {
    let c = fs::canonicalize(path)?;
    Ok(strip_verbatim_prefix(&c))
}

/// Compare two paths after best-effort normalization (case-insensitive on Windows).
pub fn paths_equal(a: &Path, b: &Path) -> bool {
    let na = normalize_for_cmp(a);
    let nb = normalize_for_cmp(b);
    na == nb
}

/// Check if `child` is inside `parent` (strictly or equal when `allow_equal` is true).
pub fn is_path_within(child: &Path, parent: &Path, allow_equal: bool) -> bool {
    let nc = normalize_for_cmp(child);
    let np = normalize_for_cmp(parent);
    if nc == np {
        return allow_equal;
    }
    let child_path = Path::new(&nc);
    let parent_path = Path::new(&np);
    child_path.starts_with(parent_path)
}

fn normalize_for_cmp(path: &Path) -> String {
    let cleaned = strip_verbatim_prefix(path);
    let mut s = cleaned
        .to_string_lossy()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    while s.len() > 1 && s.ends_with(std::path::MAIN_SEPARATOR) {
        // Keep drive roots like `C:\`
        if cfg!(windows) && s.len() == 3 && s.as_bytes()[1] == b':' {
            break;
        }
        s.pop();
    }
    #[cfg(windows)]
    {
        s = s.to_lowercase();
    }
    s
}

/// Check if any component along `path` starting from `boundary` (inclusive of `path`)
/// is a symlink or junction.
pub fn has_reparse_ancestor_within(path: &Path, boundary: Option<&Path>) -> bool {
    let mut current = path;
    loop {
        if is_reparse_or_symlink(current) {
            return true;
        }
        if let Some(b) = boundary {
            if paths_equal(current, b) {
                break;
            }
        }
        match current.parent() {
            Some(p) if p != current => current = p,
            _ => break,
        }
        if boundary.is_none() {
            break;
        }
    }
    false
}

/// Returns true if `path` is a filesystem root (e.g., `/`, `C:\`, `\\server\share\`).
pub fn is_drive_root(path: &Path) -> bool {
    let cleaned = strip_verbatim_prefix(path);
    let mut comps = cleaned.components().peekable();
    match comps.next() {
        None => true,
        Some(Component::RootDir) => comps.peek().is_none(),
        Some(Component::Prefix(_)) => match comps.next() {
            None => true,
            Some(Component::RootDir) => comps.peek().is_none(),
            _ => false,
        },
        _ => false,
    }
}

/// Checks whether a directory has genuine Cargo build output evidence (Rule 1 of section 3.2):
/// - `.rustc_info.json` inside `dir`, OR
/// - `CACHEDIR.TAG` referencing Cargo, OR
/// - directory named `target` AND (a sibling `Cargo.toml` OR a `.fingerprint` dir inside
///   `debug`, `release`, or `<triple>/{debug,release}`).
pub fn has_cargo_target_evidence(dir: &Path) -> bool {
    if !dir.is_dir() || is_reparse_or_symlink(dir) {
        return false;
    }

    // Direct evidence inside the target directory itself
    if dir.join(".rustc_info.json").is_file() {
        return true;
    }

    let cachedir_tag = dir.join("CACHEDIR.TAG");
    if cachedir_tag.is_file() {
        if let Ok(content) = fs::read_to_string(&cachedir_tag) {
            let lower = content.to_ascii_lowercase();
            if lower.contains("cargo") && lower.contains("8a477f597d28d172789f06886806bc55") {
                return true;
            }
        }
    }

    // Name check + sibling Cargo.toml or .fingerprint folder
    let is_named_target = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("target"))
        .unwrap_or(false);

    if !is_named_target {
        return false;
    }

    // Explicitly reject Maven targets without Cargo evidence
    if let Some(parent) = dir.parent() {
        let has_cargo_toml = parent.join("Cargo.toml").is_file();
        if has_cargo_toml {
            // Confirm it doesn't look purely like Maven (pom.xml + classes + no Cargo files at all)
            return true;
        }
        if parent.join("pom.xml").is_file() && !has_fingerprint_dir(dir) {
            return false;
        }
    }

    has_fingerprint_dir(dir)
}

/// Checks if a target directory contains Cargo's `.fingerprint` folder in a profile
/// or target-triple profile subdirectory.
pub fn has_fingerprint_dir(target_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(target_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if is_reparse_or_symlink(&p) || !p.is_dir() {
            continue;
        }
        if p.join(".fingerprint").is_dir() {
            return true;
        }
        // Check one level deeper for `<triple>/<profile>/.fingerprint`
        if let Ok(sub_entries) = fs::read_dir(&p) {
            for sub in sub_entries.flatten() {
                let sp = sub.path();
                if is_reparse_or_symlink(&sp) || !sp.is_dir() {
                    continue;
                }
                if sp.join(".fingerprint").is_dir() {
                    return true;
                }
            }
        }
    }
    false
}

/// For a child item inside a Cargo target dir (e.g. `target/debug`, `target/debug/incremental`,
/// `target/x86_64-pc-windows-msvc/release`), find its owning Cargo target directory and verify evidence.
pub fn find_owning_target_dir(item_path: &Path) -> Option<PathBuf> {
    let mut current = item_path;
    for _ in 0..4 {
        if has_cargo_target_evidence(current) {
            return Some(current.to_path_buf());
        }
        current = current.parent()?;
    }
    None
}

/// Validates all hard refusal rules (Rules 2 & 3 of section 3.2) for a path about to be deleted.
pub fn validate_deletion_target(
    path: &Path,
    expected_canonical: Option<&Path>,
    kind: ItemKind,
    safety: Safety,
    scan_roots: &[PathBuf],
    cargo_home: &Path,
) -> std::result::Result<PathBuf, String> {
    if safety == Safety::Keep || kind == ItemKind::Protected || kind == ItemKind::Unknown {
        return Err("Item is marked Keep/Protected and can never be deleted.".into());
    }

    if !path.exists() && !is_reparse_or_symlink(path) {
        return Err("Path no longer exists.".into());
    }

    // Rule 2: never follow symlinks or junctions
    if is_reparse_or_symlink(path) {
        return Err("Refusing to delete a symlink or junction.".into());
    }

    let real = canonical_clean(path).map_err(|e| format!("Failed to resolve real path: {e}"))?;

    // Rule 4: compare against previously recorded canonical path
    if let Some(expected) = expected_canonical {
        if !paths_equal(&real, expected) {
            return Err(format!(
                "Path resolved to a different location than previewed ({} != {}).",
                real.display(),
                expected.display()
            ));
        }
    }

    // Rule 3: never delete drive roots
    if is_drive_root(&real) {
        return Err("Refusing to delete a drive or filesystem root.".into());
    }

    // Rule 3: never delete user home folder
    if let Some(home) = dirs::home_dir() {
        if let Ok(home_real) = canonical_clean(&home) {
            if paths_equal(&real, &home_real) || is_path_within(&home_real, &real, false) {
                return Err("Refusing to delete the user home directory or its parent.".into());
            }
        } else if paths_equal(&real, &home) {
            return Err("Refusing to delete the user home directory.".into());
        }
    }

    // Rule 3: never delete a scan root or an ancestor of a scan root
    for root in scan_roots {
        let root_cmp = canonical_clean(root).unwrap_or_else(|_| root.clone());
        if paths_equal(&real, &root_cmp) || is_path_within(&root_cmp, &real, false) {
            return Err("Refusing to delete a configured scan root or its parent.".into());
        }
    }

    // Rule 3: never delete a folder containing Cargo.toml
    if real.join("Cargo.toml").is_file() {
        return Err("Refusing to delete a directory that contains Cargo.toml.".into());
    }

    // Never delete anything inside `.cargo/bin`, config, or credentials
    let cargo_real = canonical_clean(cargo_home).unwrap_or_else(|_| cargo_home.to_path_buf());
    if kind.is_cache_kind() {
        if !is_path_within(&real, &cargo_real, false) {
            return Err("Cache item is outside CARGO_HOME.".into());
        }
        if is_protected_cargo_entry(&real, &cargo_real) {
            return Err(
                "Refusing to delete protected Cargo files (bin, config, credentials).".into(),
            );
        }
    } else {
        // Also ensure a build item cannot point to CARGO_HOME itself or its protected files
        if paths_equal(&real, &cargo_real) || is_protected_cargo_entry(&real, &cargo_real) {
            return Err("Refusing to delete CARGO_HOME or protected Cargo files.".into());
        }

        // Rule 1 & 4: re-check Cargo evidence immediately before deleting
        let Some(owning_target) = find_owning_target_dir(&real) else {
            return Err("Cargo build output evidence is missing; refusing to delete.".into());
        };
        // Ensure no reparse point between owning target and item
        if has_reparse_ancestor_within(&real, Some(&owning_target)) {
            return Err("Refusing to delete across a symlink or junction.".into());
        }
        // Refuse deleting the owning target root directly if it contains Cargo.toml
        if owning_target.join("Cargo.toml").is_file() {
            return Err("Target directory unexpectedly contains Cargo.toml.".into());
        }
        // Extra safety: item must actually be strictly inside the owning target dir
        // (unless we explicitly delete an item whose kind allows it, which currently is always inside target).
        if paths_equal(&real, &owning_target) {
            return Err("Refusing to delete entire target root directly; delete profile/incremental items instead.".into());
        }
    }

    Ok(real)
}

/// Returns true if `path` equals or lies inside a protected `.cargo` entry.
pub fn is_protected_cargo_entry(path: &Path, cargo_home: &Path) -> bool {
    let protected_names = [
        "bin",
        "config",
        "config.toml",
        "credentials",
        "credentials.toml",
        "env",
    ];
    for name in protected_names {
        let p = cargo_home.join(name);
        if is_path_within(path, &p, true) {
            return true;
        }
    }
    false
}

/// Cached process snapshot used during a single scan or plan run to avoid
/// repeatedly refreshing the entire OS process table.
pub struct ProcessMonitor {
    rust_processes: Mutex<Vec<RunningRustProcess>>,
    running_exes: Mutex<Vec<RunningExe>>,
}

#[derive(Debug, Clone)]
pub struct RunningExe {
    pub name: String,
    pub exe_norm: String,
}

#[derive(Debug, Clone)]
pub struct RunningRustProcess {
    pub name: String,
    pub args_lower: String,
    pub cwd_lower: Option<String>,
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_processes(
                ProcessRefreshKind::nothing()
                    .with_cmd(UpdateKind::Always)
                    .with_cwd(UpdateKind::Always)
                    .with_exe(UpdateKind::Always),
            ),
        );
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::Always)
                .with_cwd(UpdateKind::Always)
                .with_exe(UpdateKind::Always),
        );

        let build_names: HashSet<&str> = [
            "cargo",
            "cargo.exe",
            "rustc",
            "rustc.exe",
            "rustdoc",
            "rustdoc.exe",
            "clippy-driver",
            "clippy-driver.exe",
            "miri",
            "miri.exe",
        ]
        .into_iter()
        .collect();

        let mut list = Vec::new();
        let mut exes = Vec::new();
        for process in sys.processes().values() {
            let name = process.name().to_string_lossy().to_lowercase();
            if let Some(exe_path) = process.exe() {
                exes.push(RunningExe {
                    name: name.clone(),
                    exe_norm: normalize_for_cmp(exe_path),
                });
            }
            if !build_names.contains(name.as_str()) {
                continue;
            }
            let args_lower = process
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            let cwd_lower = process.cwd().map(normalize_for_cmp);
            list.push(RunningRustProcess {
                name,
                args_lower,
                cwd_lower,
            });
        }

        Self {
            rust_processes: Mutex::new(list),
            running_exes: Mutex::new(exes),
        }
    }

    pub fn has_any_build_process(&self) -> Option<String> {
        let guard = self.rust_processes.lock().ok()?;
        guard
            .first()
            .map(|p| format!("Active {} process detected", p.name))
    }

    pub fn check_path_in_use(
        &self,
        project_root: Option<&Path>,
        target_dir: &Path,
    ) -> Option<String> {
        // 1. Check Cargo's `.cargo-lock` files in target_dir and its profile dirs.
        if let Some(reason) = check_cargo_locks_in_dir(target_dir) {
            return Some(reason);
        }

        let target_norm = normalize_for_cmp(target_dir);

        // 2. Check if ANY running executable resides inside this target directory
        //    (prevents partial deletion of a target while a built app/binary is running).
        if let Ok(exes) = self.running_exes.lock() {
            if let Some(hit) = find_running_exe_under(&exes, &target_norm) {
                return Some(format!(
                    "Executable {} is currently running from this target directory",
                    hit
                ));
            }
        }

        // 3. Check running rust/cargo processes matching cwd or target/project path.
        let guard = self.rust_processes.lock().ok()?;
        let root_norm = project_root.map(normalize_for_cmp);
        let target_slash = target_norm.replace('\\', "/");

        for proc in guard.iter() {
            let args_slash = proc.args_lower.replace('\\', "/");
            if args_slash.contains(&target_slash) {
                return Some(format!(
                    "Process {} references this target directory",
                    proc.name
                ));
            }
            if let Some(ref rn) = root_norm {
                let root_slash = rn.replace('\\', "/");
                if !root_slash.is_empty() && args_slash.contains(&root_slash) {
                    return Some(format!("Process {} is building this project", proc.name));
                }
                if let Some(ref cwd) = proc.cwd_lower {
                    if cwd == rn || cwd.starts_with(&format!("{rn}{}", std::path::MAIN_SEPARATOR)) {
                        return Some(format!(
                            "Process {} is running inside this project",
                            proc.name
                        ));
                    }
                }
            }
            if let Some(ref cwd) = proc.cwd_lower {
                if cwd == &target_norm
                    || cwd.starts_with(&format!("{target_norm}{}", std::path::MAIN_SEPARATOR))
                {
                    return Some(format!(
                        "Process {} is running inside this target directory",
                        proc.name
                    ));
                }
            }
        }
        None
    }
}

/// Returns the process name if any running executable in `exes` sits inside `target_norm`.
pub fn find_running_exe_under<'a>(exes: &'a [RunningExe], target_norm: &str) -> Option<&'a str> {
    let target_prefix = if target_norm.ends_with(std::path::MAIN_SEPARATOR) {
        target_norm.to_string()
    } else {
        format!("{target_norm}{}", std::path::MAIN_SEPARATOR)
    };
    exes.iter()
        .find(|e| e.exe_norm == target_norm || e.exe_norm.starts_with(&target_prefix))
        .map(|e| e.name.as_str())
}

/// Checks if a `.cargo-lock` file inside `dir` (or direct subdirs like `debug/.cargo-lock`)
/// is exclusively locked by another process.
pub fn check_cargo_locks_in_dir(dir: &Path) -> Option<String> {
    let mut candidates = vec![dir.join(".cargo-lock")];
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten().take(32) {
            let p = entry.path();
            if p.is_dir() && !is_reparse_or_symlink(&p) {
                candidates.push(p.join(".cargo-lock"));
                // `<triple>/<profile>/.cargo-lock`
                if let Ok(sub) = fs::read_dir(&p) {
                    for s in sub.flatten().take(16) {
                        let sp = s.path();
                        if sp.is_dir() && !is_reparse_or_symlink(&sp) {
                            candidates.push(sp.join(".cargo-lock"));
                        }
                    }
                }
            }
        }
    }

    for lock_path in candidates {
        if !lock_path.is_file() {
            continue;
        }
        if is_file_locked(&lock_path) {
            return Some(format!(
                "Lock file is held by a running build ({})",
                lock_path.display()
            ));
        }
    }
    None
}

/// Returns true if `path` appears to be exclusively locked by another process.
pub fn is_file_locked(path: &Path) -> bool {
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => {
            use fs4::fs_std::FileExt;
            match file.try_lock_exclusive() {
                Ok(()) => {
                    let _ = file.unlock();
                    false
                }
                Err(_) => true,
            }
        }
        Err(err) => {
            // On Windows, ERROR_SHARING_VIOLATION (32) or ERROR_LOCK_VIOLATION (33) means busy.
            #[cfg(windows)]
            if matches!(err.raw_os_error(), Some(32) | Some(33)) {
                return true;
            }
            // Permission denied on Unix/Windows could mean read-only; try read-only lock check.
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                if let Ok(file) = OpenOptions::new().read(true).open(path) {
                    return match file.try_lock_shared() {
                        Ok(()) => {
                            let _ = file.unlock();
                            false
                        }
                        Err(_) => true,
                    };
                }
            }
            false
        }
    }
}

/// Checks whether a cache directory is currently busy.
pub fn is_cache_in_use(cargo_home: &Path, monitor: &ProcessMonitor) -> Option<String> {
    let lock_candidates = [
        cargo_home.join(".package-cache"),
        cargo_home.join(".package-cache-mutate"),
    ];
    for lp in lock_candidates {
        if lp.is_file() && is_file_locked(&lp) {
            return Some(format!("Cargo cache lock is held ({})", lp.display()));
        }
    }
    monitor.has_any_build_process()
}
