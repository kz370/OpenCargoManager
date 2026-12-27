use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use ocm_core::mcp::McpServerHandle;
use ocm_core::{
    AppSettings, AutoCleanConfig, AutoCleanRunResult, CleanPlan, CleanupHistoryRecord,
    CleanupSummary, DebugProfileApplyResult, DebugProfilePreset, DebugProfilePreview, DeleteMode,
    DiskUsageBreakdown, EditorEntry, Engine, Exclusion, Item, McpStatus, ProjectFilter,
    ProjectRecord, ProjectSettings, RescueResult, RuleReport, ScanDoneEvent, ScanRoot,
    ToolchainInfo,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

struct AppState {
    engine: Arc<Engine>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    watch_tx: mpsc::Sender<PathBuf>,
    mcp: Mutex<Option<McpServerHandle>>,
    mcp_error: Mutex<Option<String>>,
}

fn sync_mcp_server(state: &AppState) -> Result<McpStatus, String> {
    let cfg = state.engine.get_mcp_config().map_err(map_err)?;
    let mut handle_guard = state.mcp.lock().expect("mcp mutex poisoned");
    let mut err_guard = state.mcp_error.lock().expect("mcp error mutex poisoned");

    if let Some(mut old) = handle_guard.take() {
        old.stop();
    }
    *err_guard = None;

    let mut running = false;
    if cfg.enabled {
        match McpServerHandle::start(Arc::clone(&state.engine), cfg.port, cfg.token.clone()) {
            Ok(h) => {
                *handle_guard = Some(h);
                running = true;
            }
            Err(e) => {
                *err_guard = Some(e.to_string());
            }
        }
    }

    Ok(McpStatus {
        running,
        enabled: cfg.enabled,
        port: cfg.port,
        url: ocm_core::mcp::endpoint_url(cfg.port),
        token: cfg.token,
        error: err_guard.clone(),
    })
}

#[tauri::command]
fn get_mcp_status(state: State<'_, AppState>) -> Result<McpStatus, String> {
    let cfg = state.engine.get_mcp_config().map_err(map_err)?;
    let running = state.mcp.lock().expect("mcp mutex poisoned").is_some();
    let error = state
        .mcp_error
        .lock()
        .expect("mcp error mutex poisoned")
        .clone();
    Ok(McpStatus {
        running,
        enabled: cfg.enabled,
        port: cfg.port,
        url: ocm_core::mcp::endpoint_url(cfg.port),
        token: cfg.token,
        error,
    })
}

#[tauri::command]
fn set_mcp_config(
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
) -> Result<McpStatus, String> {
    state
        .engine
        .set_mcp_config(enabled, port)
        .map_err(map_err)?;
    sync_mcp_server(&state)
}

#[tauri::command]
fn regenerate_mcp_token(state: State<'_, AppState>) -> Result<McpStatus, String> {
    state.engine.regenerate_mcp_token().map_err(map_err)?;
    sync_mcp_server(&state)
}

/// Returns true for watcher event paths we should completely ignore (compiler output storms, VCS, JS deps).
fn is_ignored_watch_path(path: &std::path::Path) -> bool {
    for comp in path.components() {
        if let Some(s) = comp.as_os_str().to_str() {
            if matches!(
                s,
                ".git"
                    | "node_modules"
                    | ".hg"
                    | ".svn"
                    | "deps"
                    | "incremental"
                    | ".fingerprint"
                    | "build"
            ) {
                return true;
            }
        }
    }
    false
}

/// Rebuilds the active directory watcher to match all currently enabled scan roots (if `auto_watch` is on).
fn sync_watcher(state: &AppState) {
    let enabled = state
        .engine
        .get_settings()
        .map(|s| s.auto_watch)
        .unwrap_or(false);

    if !enabled {
        *state.watcher.lock().expect("watcher mutex poisoned") = None;
        return;
    }

    let roots: Vec<PathBuf> = state
        .engine
        .list_scan_roots()
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.enabled && r.path.is_dir())
        .map(|r| r.path)
        .collect();

    let tx = state.watch_tx.clone();
    let Ok(mut watcher) = notify::recommended_watcher(move |res: notify::Result<Event>| {
        let Ok(ev) = res else { return };
        if !matches!(
            ev.kind,
            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
        ) {
            return;
        }
        for path in ev.paths {
            if !is_ignored_watch_path(&path) {
                let _ = tx.send(path);
            }
        }
    }) else {
        return;
    };

    for root in roots {
        let _ = watcher.watch(&root, RecursiveMode::Recursive);
    }

    *state.watcher.lock().expect("watcher mutex poisoned") = Some(watcher);
}

/// Background debounce worker that refreshes ONLY the single project affected by watcher events.
/// Uses a 4-second debounce and 10-second per-project cooldown so active builds never thrash CPU/UI.
fn spawn_watch_worker(app: AppHandle, engine: Arc<Engine>, rx: mpsc::Receiver<PathBuf>) {
    std::thread::spawn(move || {
        let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
        let mut last_refreshed: HashMap<PathBuf, Instant> = HashMap::new();
        let debounce = Duration::from_secs(4);
        let cooldown = Duration::from_secs(10);

        loop {
            match rx.recv_timeout(Duration::from_millis(750)) {
                Ok(path) => {
                    if let Some(project_root) =
                        ocm_core::engine::resolve_project_root_from_event(&path)
                    {
                        pending.insert(project_root, Instant::now());
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let now = Instant::now();
            let ready: Vec<PathBuf> = pending
                .iter()
                .filter(|(p, ts)| {
                    let debounced = now.duration_since(**ts) >= debounce;
                    let cooled = last_refreshed
                        .get(*p)
                        .map(|lr| now.duration_since(*lr) >= cooldown)
                        .unwrap_or(true);
                    debounced && cooled
                })
                .map(|(p, _)| p.clone())
                .collect();

            if ready.is_empty() {
                continue;
            }
            for p in &ready {
                pending.remove(p);
                last_refreshed.insert(p.clone(), now);
            }

            let auto_watch = engine.get_settings().map(|s| s.auto_watch).unwrap_or(false);
            if !auto_watch {
                pending.clear();
                continue;
            }

            let mut refreshed_any = false;
            for project_root in ready {
                // Skip heavy re-sizing while a Cargo lock is actively held (build in progress).
                let target_candidate = project_root.join("target");
                if target_candidate.is_dir()
                    && ocm_core::safety::check_cargo_locks_in_dir(&target_candidate).is_some()
                {
                    pending.insert(project_root, Instant::now());
                    continue;
                }
                if let Ok(Some(proj)) = engine.refresh_project_path(&project_root) {
                    let _ = app.emit("scan:item", proj);
                    refreshed_any = true;
                }
            }
            if refreshed_any {
                let _ = app.emit("watch:updated", ());
            }
        }
    });
}

/// Zero-overhead background poll that clears stale `in_use` badges within ~15s after a build
/// or running app exits. Does NOT snapshot processes when nothing is currently marked `in_use`.
fn spawn_in_use_poller(app: AppHandle, engine: Arc<Engine>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        if let Ok(true) = engine.recheck_in_use_states() {
            let _ = app.emit("watch:updated", ());
        }
    });
}

/// Background auto-clean scheduler. Does nothing when `auto_clean.enabled` is false (default).
fn spawn_auto_clean_scheduler(app: AppHandle, engine: Arc<Engine>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15 * 60));
        let enabled = engine
            .get_settings()
            .map(|s| s.auto_clean.enabled)
            .unwrap_or(false);
        if !enabled {
            continue;
        }
        if let Ok(result) = engine.run_auto_clean(false, |_| {}) {
            if result.summary.is_some() {
                let _ = app.emit("auto:done", result);
                let _ = app.emit("watch:updated", ());
            }
        }
    });
}

#[cfg(windows)]
fn apply_start_with_windows(enabled: bool, start_minimized: bool) -> Result<(), String> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let name = "OpenCargoManager";
    let mut cmd = std::process::Command::new("reg");
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if enabled {
        let exe = std::env::current_exe().map_err(map_err)?;
        let val = if start_minimized {
            format!("\"{}\" --minimized", exe.display())
        } else {
            format!("\"{}\"", exe.display())
        };
        let status = cmd
            .args(["add", key, "/v", name, "/t", "REG_SZ", "/d", &val, "/f"])
            .status()
            .map_err(map_err)?;
        if !status.success() {
            return Err("Failed to register startup entry in Windows registry.".into());
        }
    } else {
        let _ = cmd.args(["delete", key, "/v", name, "/f"]).status();
    }
    Ok(())
}

#[cfg(not(windows))]
fn apply_start_with_windows(_enabled: bool, _start_minimized: bool) -> Result<(), String> {
    Ok(())
}

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.engine.get_settings().map_err(map_err)
}

#[tauri::command]
fn get_last_scan_at(state: State<'_, AppState>) -> Result<Option<u64>, String> {
    state.engine.get_last_scan_at().map_err(map_err)
}

#[tauri::command]
fn set_theme(state: State<'_, AppState>, theme: String) -> Result<(), String> {
    state.engine.set_theme(&theme).map_err(map_err)
}

#[tauri::command]
fn set_delete_mode(state: State<'_, AppState>, mode: DeleteMode) -> Result<(), String> {
    state.engine.set_delete_mode(mode).map_err(map_err)
}

#[tauri::command]
fn set_first_run_complete(state: State<'_, AppState>, complete: bool) -> Result<(), String> {
    state
        .engine
        .set_first_run_complete(complete)
        .map_err(map_err)
}

#[tauri::command]
fn set_close_to_tray(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.engine.set_close_to_tray(enabled).map_err(map_err)
}

#[tauri::command]
fn set_auto_watch(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.engine.set_auto_watch(enabled).map_err(map_err)?;
    sync_watcher(&state);
    Ok(())
}

#[tauri::command]
fn set_start_with_windows(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let start_minimized = state
        .engine
        .get_settings()
        .map(|s| s.start_minimized)
        .unwrap_or(false);
    apply_start_with_windows(enabled, start_minimized)?;
    state
        .engine
        .set_start_with_windows(enabled)
        .map_err(map_err)
}

#[tauri::command]
fn set_start_minimized(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.engine.set_start_minimized(enabled).map_err(map_err)?;
    let start_with_windows = state
        .engine
        .get_settings()
        .map(|s| s.start_with_windows)
        .unwrap_or(false);
    if start_with_windows {
        apply_start_with_windows(true, enabled)?;
    }
    Ok(())
}

#[tauri::command]
fn set_data_dir(state: State<'_, AppState>, path: String) -> Result<AppSettings, String> {
    state.engine.set_data_dir(&path).map_err(map_err)?;
    state.engine.get_settings().map_err(map_err)
}

#[tauri::command]
fn set_rescue_settings(
    state: State<'_, AppState>,
    mode: String,
    base_dir: String,
) -> Result<AppSettings, String> {
    state
        .engine
        .set_rescue_settings(&mode, &base_dir)
        .map_err(map_err)?;
    state.engine.get_settings().map_err(map_err)
}

#[tauri::command]
fn get_default_rescue_dest(state: State<'_, AppState>, project_id: u64) -> Result<String, String> {
    state
        .engine
        .default_rescue_dest(project_id)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(map_err)
}

#[tauri::command]
async fn get_rescue_folder_info(state: State<'_, AppState>) -> Result<(String, u64), String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine
            .rescue_folder_info()
            .map(|(p, b)| (p.to_string_lossy().to_string(), b))
            .map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn preview_debug_profile(
    state: State<'_, AppState>,
    project_id: Option<u64>,
    preset: DebugProfilePreset,
) -> Result<DebugProfilePreview, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine
            .preview_debug_profile(project_id, preset)
            .map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn apply_debug_profile(
    state: State<'_, AppState>,
    project_id: Option<u64>,
    preset: DebugProfilePreset,
) -> Result<DebugProfileApplyResult, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine
            .apply_debug_profile(project_id, preset)
            .map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn preview_restore_debug_profile(
    state: State<'_, AppState>,
    project_id: Option<u64>,
) -> Result<DebugProfilePreview, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine
            .preview_restore_debug_profile(project_id)
            .map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn restore_debug_profile(
    state: State<'_, AppState>,
    project_id: Option<u64>,
) -> Result<DebugProfileApplyResult, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine.restore_debug_profile(project_id).map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn has_debug_profile_backup(
    state: State<'_, AppState>,
    project_id: Option<u64>,
) -> Result<bool, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine.has_debug_profile_backup(project_id).map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
fn set_auto_clean_config(
    state: State<'_, AppState>,
    config: AutoCleanConfig,
) -> Result<(), String> {
    state.engine.set_auto_clean_config(&config).map_err(map_err)
}

#[tauri::command]
fn list_project_settings(state: State<'_, AppState>) -> Result<Vec<ProjectSettings>, String> {
    state.engine.list_project_settings().map_err(map_err)
}

#[tauri::command]
async fn set_project_settings(
    state: State<'_, AppState>,
    settings: ProjectSettings,
) -> Result<ProjectSettings, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine.set_project_settings(&settings).map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn list_editors(state: State<'_, AppState>) -> Result<Vec<EditorEntry>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.list_editors().map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn save_editors(
    state: State<'_, AppState>,
    editors: Vec<EditorEntry>,
) -> Result<Vec<EditorEntry>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.save_editors(&editors).map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn open_folder(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = ocm_core::safety::canonical_clean(&PathBuf::from(&path)).map_err(map_err)?;
        if !target.is_dir() {
            return Err("Folder does not exist.".into());
        }
        #[cfg(windows)]
        {
            std::process::Command::new("explorer.exe")
                .arg(&target)
                .spawn()
                .map_err(map_err)?;
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&target)
                .spawn()
                .map_err(map_err)?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&target)
                .spawn()
                .map_err(map_err)?;
        }
        Ok(())
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn open_in_terminal(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = ocm_core::safety::canonical_clean(&PathBuf::from(&path)).map_err(map_err)?;
        if !target.is_dir() {
            return Err("Folder does not exist.".into());
        }
        #[cfg(windows)]
        {
            if ocm_core::engine::command_exists("wt.exe") {
                std::process::Command::new("wt.exe")
                    .args(["-d"])
                    .arg(&target)
                    .spawn()
                    .map_err(map_err)?;
            } else {
                std::process::Command::new("cmd.exe")
                    .args(["/K"])
                    .current_dir(&target)
                    .spawn()
                    .map_err(map_err)?;
            }
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .args(["-a", "Terminal"])
                .arg(&target)
                .spawn()
                .map_err(map_err)?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("x-terminal-emulator")
                .current_dir(&target)
                .spawn()
                .map_err(map_err)?;
        }
        Ok(())
    })
    .await
    .map_err(map_err)?
}

fn detect_tauri_runner(app_root: &std::path::Path, action: &str) -> &'static str {
    if app_root.join("pnpm-lock.yaml").is_file() {
        if action == "dev" {
            "pnpm tauri dev"
        } else {
            "pnpm tauri build"
        }
    } else if app_root.join("yarn.lock").is_file() {
        if action == "dev" {
            "yarn tauri dev"
        } else {
            "yarn tauri build"
        }
    } else if app_root.join("bun.lock").is_file() || app_root.join("bun.lockb").is_file() {
        if action == "dev" {
            "bunx tauri dev"
        } else {
            "bunx tauri build"
        }
    } else if app_root.join("package-lock.json").is_file()
        || app_root.join("package.json").is_file()
    {
        if action == "dev" {
            "npm run tauri dev"
        } else {
            "npm run tauri build"
        }
    } else if action == "dev" {
        "cargo tauri dev"
    } else {
        "cargo tauri build"
    }
}

fn spawn_terminal_command(cwd: &std::path::Path, cmd_str: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        if ocm_core::engine::command_exists("wt.exe") {
            std::process::Command::new("wt.exe")
                .args(["-d"])
                .arg(cwd)
                .args(["--", "cmd.exe", "/K", cmd_str])
                .spawn()
                .map_err(map_err)?;
        } else {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
            std::process::Command::new("cmd.exe")
                .args(["/K", cmd_str])
                .current_dir(cwd)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn()
                .map_err(map_err)?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        let escaped_dir = cwd.to_string_lossy().replace('\'', "'\\''");
        let script = format!(
            "tell application \"Terminal\" to do script \"cd '{}' && {}\"",
            escaped_dir, cmd_str
        );
        std::process::Command::new("osascript")
            .args(["-e", &script])
            .spawn()
            .map_err(map_err)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let sh_cmd = format!("{}; exec sh", cmd_str);
        std::process::Command::new("x-terminal-emulator")
            .args(["-e", "sh", "-c", &sh_cmd])
            .current_dir(cwd)
            .spawn()
            .map_err(map_err)?;
    }
    Ok(())
}

fn resolve_tauri_dirs(root: &std::path::Path) -> (PathBuf, PathBuf) {
    if root.join("tauri.conf.json").is_file() {
        return (root.to_path_buf(), root.to_path_buf());
    }
    let direct = root.join("src-tauri");
    if direct.join("tauri.conf.json").is_file() {
        return (root.to_path_buf(), direct);
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let nested = p.join("src-tauri");
                if nested.join("tauri.conf.json").is_file() {
                    return (p, nested);
                }
                if p.join("tauri.conf.json").is_file() {
                    return (p.clone(), p);
                }
            }
        }
    }
    (root.to_path_buf(), root.to_path_buf())
}

#[tauri::command]
async fn run_project_command(path: String, command_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = ocm_core::safety::canonical_clean(&PathBuf::from(&path)).map_err(map_err)?;
        if !target.is_dir() {
            return Err("Project folder does not exist.".into());
        }
        let is_cargo = command_id.starts_with("cargo_") && !command_id.starts_with("cargo_tauri_");
        if is_cargo && !target.join("Cargo.toml").is_file() {
            return Err("No Cargo.toml found in this project folder.".into());
        }
        // Strict allowlist: never execute arbitrary command strings from the UI.
        let (cwd, cmd_str) = match command_id.as_str() {
            "tauri_dev" => {
                let (app_root, _) = resolve_tauri_dirs(&target);
                let cmd = detect_tauri_runner(&app_root, "dev");
                (app_root, cmd)
            }
            "tauri_build" => {
                let (app_root, _) = resolve_tauri_dirs(&target);
                let cmd = detect_tauri_runner(&app_root, "build");
                (app_root, cmd)
            }
            "cargo_tauri_dev" => {
                let (_, tauri_crate) = resolve_tauri_dirs(&target);
                (tauri_crate, "cargo tauri dev")
            }
            "cargo_tauri_build" => {
                let (_, tauri_crate) = resolve_tauri_dirs(&target);
                (tauri_crate, "cargo tauri build")
            }
            "cargo_check" => (target.clone(), "cargo check"),
            "cargo_build" => (target.clone(), "cargo build"),
            "cargo_build_release" => (target.clone(), "cargo build --release"),
            "cargo_run" => (target.clone(), "cargo run"),
            "cargo_test" => (target.clone(), "cargo test"),
            "cargo_clippy" => (target.clone(), "cargo clippy --all-targets"),
            "cargo_update" => (target.clone(), "cargo update"),
            "cargo_clean" => (target.clone(), "cargo clean"),
            "cargo_rebuild" => (target.clone(), "cargo clean && cargo build"),
            "cargo_rebuild_release" => (target.clone(), "cargo clean && cargo build --release"),
            _ => return Err("Unsupported project command.".into()),
        };
        spawn_terminal_command(&cwd, cmd_str)?;
        Ok(cmd_str.to_string())
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn open_in_editor(
    state: State<'_, AppState>,
    editor_id: String,
    path: String,
) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        let target = ocm_core::safety::canonical_clean(&PathBuf::from(&path)).map_err(map_err)?;
        if !target.is_dir() {
            return Err("Folder does not exist.".into());
        }
        let editors = engine.list_editors().map_err(map_err)?;
        let Some(ed) = editors.into_iter().find(|e| e.id == editor_id) else {
            return Err("Selected editor is not configured.".into());
        };
        let mut cmd = std::process::Command::new(&ed.command);
        for arg in &ed.args {
            cmd.arg(arg);
        }
        cmd.arg(&target).spawn().map_err(map_err)?;
        Ok(())
    })
    .await
    .map_err(map_err)?
}

const REPO_URL: &str = "https://github.com/kz370/OpenCargoManager";
const RELEASES_URL: &str = "https://github.com/kz370/OpenCargoManager/releases";
const WEBSITE_URL: &str = "https://kz370.github.io/OpenCargoManager/";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/kz370/OpenCargoManager/releases/latest";

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    license: &'static str,
    repo_url: &'static str,
    website_url: &'static str,
    releases_url: &'static str,
}

const RELEASE_DOWNLOAD_PREFIX: &str =
    "https://github.com/kz370/OpenCargoManager/releases/download/";

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateCheckResult {
    status: &'static str,
    current_version: String,
    latest_version: String,
    update_available: bool,
    release_url: String,
    installer_url: Option<String>,
    sums_url: Option<String>,
    published_at: Option<String>,
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let trimmed = v.trim().trim_start_matches('v').trim_start_matches('V');
    let core = trimmed.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn curl_cmd() -> std::process::Command {
    let mut cmd = std::process::Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "OpenCargoManager",
        version: env!("CARGO_PKG_VERSION"),
        license: "MIT",
        repo_url: REPO_URL,
        website_url: WEBSITE_URL,
        releases_url: RELEASES_URL,
    }
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let current = env!("CARGO_PKG_VERSION").to_string();
        let out = curl_cmd()
            .args([
                "--silent",
                "--show-error",
                "--location",
                "--max-time",
                "10",
                "--write-out",
                "\n%{http_code}",
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "User-Agent: OpenCargoManager",
                LATEST_RELEASE_API,
            ])
            .output()
            .map_err(|e| format!("Could not run curl to check for updates: {e}"))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "Update check failed. Check your internet connection and try again. {}",
                err.trim()
            ));
        }

        let raw = String::from_utf8_lossy(&out.stdout);
        let (body, code_str) = raw
            .rsplit_once('\n')
            .ok_or_else(|| "Unexpected response from GitHub releases API.".to_string())?;
        let status_code: u16 = code_str.trim().parse().unwrap_or(0);

        if status_code == 404 {
            return Ok(UpdateCheckResult {
                status: "noRelease",
                current_version: current,
                latest_version: String::new(),
                update_available: false,
                release_url: RELEASES_URL.to_string(),
                installer_url: None,
                sums_url: None,
                published_at: None,
            });
        }

        if status_code >= 400 {
            return Err(format!(
                "GitHub releases API returned HTTP {status_code}. Please try again later."
            ));
        }

        let val: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| format!("Invalid response from GitHub releases API: {e}"))?;
        let tag = val
            .get("tag_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "GitHub release response is missing tag_name.".to_string())?;
        let latest = tag.trim().trim_start_matches('v').to_string();

        let status = match (parse_semver(&current), parse_semver(&latest)) {
            (Some(c), Some(l)) if l > c => "updateAvailable",
            (Some(c), Some(l)) if c > l => "developmentVersion",
            (Some(_), Some(_)) => "upToDate",
            _ if latest != current => "updateAvailable",
            _ => "upToDate",
        };
        let update_available = status == "updateAvailable";

        let release_url = val
            .get("html_url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("https://github.com/kz370/OpenCargoManager/"))
            .unwrap_or(RELEASES_URL)
            .to_string();

        let expected_setup = format!("OpenCargoManager-{latest}-setup.exe");
        let mut installer_url = None;
        let mut sums_url = None;
        if let Some(assets) = val.get("assets").and_then(|a| a.as_array()) {
            for asset in assets {
                let name = asset.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let dl = asset
                    .get("browser_download_url")
                    .and_then(|u| u.as_str())
                    .filter(|u| u.starts_with(RELEASE_DOWNLOAD_PREFIX));
                if let Some(url) = dl {
                    if name == expected_setup {
                        installer_url = Some(url.to_string());
                    } else if name == "SHA256SUMS.txt" {
                        sums_url = Some(url.to_string());
                    }
                }
            }
        }

        let published_at = val
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);

        Ok(UpdateCheckResult {
            status,
            current_version: current,
            latest_version: latest,
            update_available,
            release_url,
            installer_url,
            sums_url,
            published_at,
        })
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn download_and_install_update(
    version: String,
    installer_url: String,
    sums_url: String,
) -> Result<String, String> {
    if parse_semver(&version).is_none() {
        return Err("Invalid update version string.".into());
    }
    if !installer_url.starts_with(RELEASE_DOWNLOAD_PREFIX)
        || !sums_url.starts_with(RELEASE_DOWNLOAD_PREFIX)
    {
        return Err("Blocked downloading update from an untrusted URL.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use sha2::{Digest, Sha256};

        let ver = version.trim().trim_start_matches('v');
        let installer_name = format!("OpenCargoManager-{ver}-setup.exe");
        let temp_dir = std::env::temp_dir().join(format!("ocm-update-{ver}"));
        std::fs::create_dir_all(&temp_dir).map_err(map_err)?;
        let sums_path = temp_dir.join("SHA256SUMS.txt");
        let installer_path = temp_dir.join(&installer_name);

        let sums_out = curl_cmd()
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--max-time",
                "30",
                "-o",
                &sums_path.to_string_lossy(),
                &sums_url,
            ])
            .output()
            .map_err(|e| format!("Failed to download SHA256SUMS.txt: {e}"))?;
        if !sums_out.status.success() {
            return Err("Could not download SHA256SUMS.txt to verify the update.".into());
        }

        let sums_text = std::fs::read_to_string(&sums_path).map_err(map_err)?;
        let expected_hash = sums_text
            .lines()
            .find_map(|line| {
                let mut parts = line.split_whitespace();
                let hash = parts.next()?;
                let name = parts.next()?.trim_start_matches('*');
                if name.eq_ignore_ascii_case(&installer_name) {
                    Some(hash.to_lowercase())
                } else {
                    None
                }
            })
            .ok_or_else(|| {
                format!("SHA256SUMS.txt does not contain a checksum for {installer_name}.")
            })?;

        let dl_out = curl_cmd()
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--max-time",
                "300",
                "-o",
                &installer_path.to_string_lossy(),
                &installer_url,
            ])
            .output()
            .map_err(|e| format!("Failed to download installer: {e}"))?;
        if !dl_out.status.success() {
            let _ = std::fs::remove_file(&installer_path);
            return Err("Could not download the update installer.".into());
        }

        // Verify SHA-256 strictly before launching any downloaded executable.
        let bytes = std::fs::read(&installer_path).map_err(map_err)?;
        let digest = Sha256::digest(&bytes);
        let actual_hash: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual_hash != expected_hash {
            let _ = std::fs::remove_file(&installer_path);
            return Err(
                "Update checksum mismatch! The downloaded file was deleted for safety.".into(),
            );
        }

        #[cfg(windows)]
        {
            std::process::Command::new(&installer_path)
                .spawn()
                .map_err(|e| format!("Could not launch verified installer: {e}"))?;
        }
        #[cfg(not(windows))]
        {
            return Err(format!(
                "Verified installer saved to {}",
                installer_path.display()
            ));
        }

        Ok(installer_path.to_string_lossy().to_string())
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    let allowed = url == REPO_URL
        || url == WEBSITE_URL
        || url == RELEASES_URL
        || url.starts_with("https://github.com/kz370/OpenCargoManager/")
        || url.starts_with("https://kz370.github.io/OpenCargoManager/");
    if !allowed {
        return Err("Blocked opening an untrusted external URL.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::process::Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler", &url])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(map_err)?;
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&url)
                .spawn()
                .map_err(map_err)?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&url)
                .spawn()
                .map_err(map_err)?;
        }
        Ok(())
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn refresh_project(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Option<ProjectRecord>, String> {
    let engine = Arc::clone(&state.engine);
    let updated = tauri::async_runtime::spawn_blocking(move || {
        engine
            .refresh_project_path(&PathBuf::from(path))
            .map_err(map_err)
    })
    .await
    .map_err(map_err)??;
    if let Some(ref proj) = updated {
        let _ = app.emit("scan:item", proj);
    }
    Ok(updated)
}

#[tauri::command]
async fn evaluate_rules(state: State<'_, AppState>) -> Result<RuleReport, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.evaluate_rules().map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn run_auto_clean(
    app: AppHandle,
    state: State<'_, AppState>,
    dry_run: bool,
) -> Result<AutoCleanRunResult, String> {
    let engine = Arc::clone(&state.engine);
    let result = tauri::async_runtime::spawn_blocking(move || {
        engine.run_auto_clean(dry_run, |_| {}).map_err(map_err)
    })
    .await
    .map_err(map_err)??;
    if !dry_run && result.summary.is_some() {
        let _ = app.emit("auto:done", &result);
        let _ = app.emit("watch:updated", ());
    }
    Ok(result)
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn list_scan_roots(state: State<'_, AppState>) -> Result<Vec<ScanRoot>, String> {
    state.engine.list_scan_roots().map_err(map_err)
}

#[tauri::command]
fn add_scan_root(state: State<'_, AppState>, path: String) -> Result<ScanRoot, String> {
    let root = state
        .engine
        .add_scan_root(&PathBuf::from(path))
        .map_err(map_err)?;
    sync_watcher(&state);
    Ok(root)
}

#[tauri::command]
fn remove_scan_root(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.engine.remove_scan_root(id).map_err(map_err)?;
    sync_watcher(&state);
    Ok(())
}

#[tauri::command]
fn set_scan_root_enabled(state: State<'_, AppState>, id: i64, enabled: bool) -> Result<(), String> {
    state
        .engine
        .set_scan_root_enabled(id, enabled)
        .map_err(map_err)?;
    sync_watcher(&state);
    Ok(())
}

#[tauri::command]
fn scan_root(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    full: Option<bool>,
) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    let root = PathBuf::from(path);
    let full_rescan = full.unwrap_or(false);

    std::thread::spawn(move || {
        let app_progress = app.clone();
        let app_item = app.clone();
        let result = engine.scan_single_root_with_mode(
            &root,
            full_rescan,
            move |progress| {
                let _ = app_progress.emit("scan:progress", progress);
            },
            move |project| {
                let _ = app_item.emit("scan:item", project);
            },
        );
        match result {
            Ok(done) => {
                let _ = app.emit("scan:done", done);
            }
            Err(err) => {
                let _ = app.emit(
                    "scan:done",
                    ScanDoneEvent {
                        projects: 0,
                        cache_items: 0,
                        total_bytes: 0,
                        cancelled: false,
                        duration_ms: 0,
                        warnings: vec![err.to_string()],
                    },
                );
            }
        }
    });

    Ok(())
}

#[tauri::command]
fn list_exclusions(state: State<'_, AppState>) -> Result<Vec<Exclusion>, String> {
    state.engine.list_exclusions().map_err(map_err)
}

#[tauri::command]
fn add_exclusion(state: State<'_, AppState>, pattern: String) -> Result<Exclusion, String> {
    state.engine.add_exclusion(&pattern).map_err(map_err)
}

#[tauri::command]
fn remove_exclusion(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.engine.remove_exclusion(id).map_err(map_err)
}

#[tauri::command]
fn start_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Option<Vec<String>>,
    full: Option<bool>,
) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    let override_roots = roots.map(|r| r.into_iter().map(PathBuf::from).collect());
    let full_rescan = full.unwrap_or(false);

    std::thread::spawn(move || {
        let app_progress = app.clone();
        let app_item = app.clone();
        let result = engine.run_scan_with_mode(
            override_roots,
            full_rescan,
            move |progress| {
                let _ = app_progress.emit("scan:progress", progress);
            },
            move |project| {
                let _ = app_item.emit("scan:item", project);
            },
        );
        match result {
            Ok(done) => {
                if !done.cancelled {
                    let _ = app.emit("cache:updated", ());
                }
                let _ = app.emit("scan:done", done);
            }
            Err(err) => {
                let _ = app.emit(
                    "scan:done",
                    ScanDoneEvent {
                        projects: 0,
                        cache_items: 0,
                        total_bytes: 0,
                        cancelled: false,
                        duration_ms: 0,
                        warnings: vec![err.to_string()],
                    },
                );
            }
        }
    });

    Ok(())
}

#[tauri::command]
fn cancel_scan(state: State<'_, AppState>) {
    state.engine.cancel_scan();
}

#[tauri::command]
async fn list_projects(
    state: State<'_, AppState>,
    filter: Option<ProjectFilter>,
) -> Result<Vec<ProjectRecord>, String> {
    let engine = Arc::clone(&state.engine);
    let f = filter.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || engine.list_projects(&f).map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn list_cache_items(state: State<'_, AppState>) -> Result<Vec<Item>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.list_cache_items().map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn list_toolchains(state: State<'_, AppState>) -> Result<Vec<ToolchainInfo>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.list_toolchains())
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn get_breakdown(
    state: State<'_, AppState>,
    include_toolchains: Option<bool>,
) -> Result<DiskUsageBreakdown, String> {
    let engine = Arc::clone(&state.engine);
    let inc = include_toolchains.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || engine.get_breakdown(inc).map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
async fn build_plan(state: State<'_, AppState>, item_ids: Vec<u64>) -> Result<CleanPlan, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.build_plan(&item_ids).map_err(map_err))
        .await
        .map_err(map_err)?
}

#[tauri::command]
fn run_plan(app: AppHandle, state: State<'_, AppState>, plan_id: u64) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || {
        let app_item = app.clone();
        let app_prog = app.clone();
        let res = engine.run_plan_with_progress(
            plan_id,
            "manual",
            move |entry| {
                let _ = app_item.emit("clean:item", entry);
            },
            move |prog| {
                let _ = app_prog.emit("clean:progress", prog);
            },
        );
        match res {
            Ok(summary) => {
                let _ = app.emit("cache:updated", ());
                let _ = app.emit("clean:done", summary);
            }
            Err(err) => {
                let _ = app.emit(
                    "clean:done",
                    CleanupSummary {
                        cleanup_id: -1,
                        started_at: 0,
                        freed_bytes: 0,
                        delete_mode: DeleteMode::Permanent,
                        source: "manual".into(),
                        deleted_count: 0,
                        skipped_count: 0,
                        failed_count: 1,
                        entries: vec![ocm_core::CleanEntryResult {
                            item_id: 0,
                            path: PathBuf::new(),
                            bytes: 0,
                            status: ocm_core::CleanEntryStatus::Failed,
                            message: err.to_string(),
                        }],
                    },
                );
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn rescue_artifacts(
    state: State<'_, AppState>,
    project_id: u64,
    dest: String,
) -> Result<RescueResult, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        engine
            .rescue_artifacts(project_id, &PathBuf::from(dest))
            .map_err(map_err)
    })
    .await
    .map_err(map_err)?
}

#[tauri::command]
async fn list_cleanup_history(
    state: State<'_, AppState>,
) -> Result<Vec<CleanupHistoryRecord>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || engine.list_cleanup_history().map_err(map_err))
        .await
        .map_err(map_err)?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let db_path = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("ocm.db");
            let engine = Arc::new(Engine::open(&db_path).expect("failed to initialize database"));
            let (watch_tx, watch_rx) = mpsc::channel::<PathBuf>();
            let state = AppState {
                engine: Arc::clone(&engine),
                watcher: Mutex::new(None),
                watch_tx,
                mcp: Mutex::new(None),
                mcp_error: Mutex::new(None),
            };
            sync_watcher(&state);
            let _ = sync_mcp_server(&state);
            app.manage(state);
            spawn_watch_worker(app.handle().clone(), Arc::clone(&engine), watch_rx);
            spawn_auto_clean_scheduler(app.handle().clone(), Arc::clone(&engine));
            spawn_in_use_poller(app.handle().clone(), engine);

            // Build system tray icon & menu
            let show_item =
                MenuItem::with_id(app, "show", "Open OpenCargoManager", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .tooltip("OpenCargoManager")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            let current_settings = app
                .try_state::<AppState>()
                .and_then(|s| s.engine.get_settings().ok());
            let should_start_minimized = launched_minimized
                || current_settings
                    .as_ref()
                    .map(|s| s.start_minimized)
                    .unwrap_or(false);
            if should_start_minimized {
                let hide_to_tray = current_settings
                    .as_ref()
                    .map(|s| s.close_to_tray)
                    .unwrap_or(true);
                if let Some(win) = app.get_webview_window("main") {
                    if hide_to_tray {
                        let _ = win.hide();
                    } else {
                        let _ = win.minimize();
                    }
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let should_hide = window
                    .app_handle()
                    .try_state::<AppState>()
                    .and_then(|state| state.engine.get_settings().ok())
                    .map(|s| s.close_to_tray)
                    .unwrap_or(false);
                if should_hide {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            get_last_scan_at,
            set_theme,
            set_delete_mode,
            set_first_run_complete,
            set_close_to_tray,
            set_auto_watch,
            set_start_with_windows,
            set_start_minimized,
            set_data_dir,
            set_rescue_settings,
            get_default_rescue_dest,
            get_rescue_folder_info,
            preview_debug_profile,
            apply_debug_profile,
            preview_restore_debug_profile,
            restore_debug_profile,
            has_debug_profile_backup,
            set_auto_clean_config,
            get_mcp_status,
            set_mcp_config,
            regenerate_mcp_token,
            list_project_settings,
            set_project_settings,
            list_editors,
            save_editors,
            open_folder,
            open_in_terminal,
            run_project_command,
            open_in_editor,
            get_app_info,
            check_for_updates,
            download_and_install_update,
            open_external_url,
            refresh_project,
            evaluate_rules,
            run_auto_clean,
            quit_app,
            list_scan_roots,
            add_scan_root,
            remove_scan_root,
            set_scan_root_enabled,
            scan_root,
            list_exclusions,
            add_exclusion,
            remove_exclusion,
            start_scan,
            cancel_scan,
            list_projects,
            list_cache_items,
            list_toolchains,
            get_breakdown,
            build_plan,
            run_plan,
            rescue_artifacts,
            list_cleanup_history,
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenCargoManager");
}
