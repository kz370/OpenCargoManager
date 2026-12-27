use ocm_core::{
    AppSettings, CleanPlan, CleanupHistoryRecord, CleanupSummary, DeleteMode, DiskUsageBreakdown,
    Engine, Exclusion, Item, ProjectFilter, ProjectRecord, RescueResult, ScanDoneEvent, ScanRoot,
    ToolchainInfo,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    engine: Arc<Engine>,
}

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.engine.get_settings().map_err(map_err)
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
    state.engine.set_first_run_complete(complete).map_err(map_err)
}

#[tauri::command]
fn list_scan_roots(state: State<'_, AppState>) -> Result<Vec<ScanRoot>, String> {
    state.engine.list_scan_roots().map_err(map_err)
}

#[tauri::command]
fn add_scan_root(state: State<'_, AppState>, path: String) -> Result<ScanRoot, String> {
    state.engine.add_scan_root(&PathBuf::from(path)).map_err(map_err)
}

#[tauri::command]
fn remove_scan_root(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.engine.remove_scan_root(id).map_err(map_err)
}

#[tauri::command]
fn set_scan_root_enabled(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
) -> Result<(), String> {
    state.engine.set_scan_root_enabled(id, enabled).map_err(map_err)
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
) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    let override_roots = roots.map(|r| r.into_iter().map(PathBuf::from).collect());

    std::thread::spawn(move || {
        let app_progress = app.clone();
        let app_item = app.clone();
        let result = engine.run_scan(
            override_roots,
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
fn cancel_scan(state: State<'_, AppState>) {
    state.engine.cancel_scan();
}

#[tauri::command]
fn list_projects(
    state: State<'_, AppState>,
    filter: Option<ProjectFilter>,
) -> Result<Vec<ProjectRecord>, String> {
    state
        .engine
        .list_projects(&filter.unwrap_or_default())
        .map_err(map_err)
}

#[tauri::command]
fn list_cache_items(state: State<'_, AppState>) -> Result<Vec<Item>, String> {
    state.engine.list_cache_items().map_err(map_err)
}

#[tauri::command]
fn list_toolchains(state: State<'_, AppState>) -> Vec<ToolchainInfo> {
    state.engine.list_toolchains()
}

#[tauri::command]
fn get_breakdown(
    state: State<'_, AppState>,
    include_toolchains: Option<bool>,
) -> Result<DiskUsageBreakdown, String> {
    state
        .engine
        .get_breakdown(include_toolchains.unwrap_or(true))
        .map_err(map_err)
}

#[tauri::command]
fn build_plan(state: State<'_, AppState>, item_ids: Vec<u64>) -> Result<CleanPlan, String> {
    state.engine.build_plan(&item_ids).map_err(map_err)
}

#[tauri::command]
fn run_plan(app: AppHandle, state: State<'_, AppState>, plan_id: u64) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || {
        let app_item = app.clone();
        let res = engine.run_plan(plan_id, move |entry| {
            let _ = app_item.emit("clean:item", entry);
        });
        match res {
            Ok(summary) => {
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
fn rescue_artifacts(
    state: State<'_, AppState>,
    project_id: u64,
    dest: String,
) -> Result<RescueResult, String> {
    state
        .engine
        .rescue_artifacts(project_id, &PathBuf::from(dest))
        .map_err(map_err)
}

#[tauri::command]
fn list_cleanup_history(state: State<'_, AppState>) -> Result<Vec<CleanupHistoryRecord>, String> {
    state.engine.list_cleanup_history().map_err(map_err)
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
            app.manage(AppState { engine });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_theme,
            set_delete_mode,
            set_first_run_complete,
            list_scan_roots,
            add_scan_root,
            remove_scan_root,
            set_scan_root_enabled,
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
