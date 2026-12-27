import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  AppInfo,
  AppSettings,
  AutoCleanConfig,
  AutoCleanRunResult,
  CleanEntryResult,
  CleanPlan,
  CleanProgressEvent,
  CleanupHistoryRecord,
  CleanupSummary,
  DebugProfileApplyResult,
  DebugProfilePreset,
  DebugProfilePreview,
  DeleteMode,
  DiskUsageBreakdown,
  EditorEntry,
  Exclusion,
  Item,
  McpStatus,
  ProjectFilter,
  ProjectRecord,
  ProjectSettings,
  RescueResult,
  RuleReport,
  ScanDoneEvent,
  ScanProgressEvent,
  ScanRoot,
  ToolchainInfo,
  UpdateCheckResult,
} from './types';

export const api = {
  getSettings: () => invoke<AppSettings>('get_settings'),
  getLastScanAt: () => invoke<number | null>('get_last_scan_at'),
  setTheme: (theme: string) => invoke<void>('set_theme', { theme }),
  setDeleteMode: (mode: DeleteMode) => invoke<void>('set_delete_mode', { mode }),
  setFirstRunComplete: (complete: boolean) => invoke<void>('set_first_run_complete', { complete }),
  setCloseToTray: (enabled: boolean) => invoke<void>('set_close_to_tray', { enabled }),
  setAutoWatch: (enabled: boolean) => invoke<void>('set_auto_watch', { enabled }),
  setStartWithWindows: (enabled: boolean) => invoke<void>('set_start_with_windows', { enabled }),
  setStartMinimized: (enabled: boolean) => invoke<void>('set_start_minimized', { enabled }),
  setDataDir: (path: string) => invoke<AppSettings>('set_data_dir', { path }),
  setRescueSettings: (mode: 'base' | 'inProject', baseDir: string) =>
    invoke<AppSettings>('set_rescue_settings', { mode, baseDir }),
  getDefaultRescueDest: (projectId: number) =>
    invoke<string>('get_default_rescue_dest', { projectId }),
  getRescueFolderInfo: () => invoke<[string, number]>('get_rescue_folder_info'),
  previewDebugProfile: (projectId: number | null, preset: DebugProfilePreset) =>
    invoke<DebugProfilePreview>('preview_debug_profile', { projectId, preset }),
  applyDebugProfile: (projectId: number | null, preset: DebugProfilePreset) =>
    invoke<DebugProfileApplyResult>('apply_debug_profile', { projectId, preset }),
  previewRestoreDebugProfile: (projectId: number | null) =>
    invoke<DebugProfilePreview>('preview_restore_debug_profile', { projectId }),
  restoreDebugProfile: (projectId: number | null) =>
    invoke<DebugProfileApplyResult>('restore_debug_profile', { projectId }),
  hasDebugProfileBackup: (projectId: number | null) =>
    invoke<boolean>('has_debug_profile_backup', { projectId }),
  setAutoCleanConfig: (config: AutoCleanConfig) => invoke<void>('set_auto_clean_config', { config }),
  getMcpStatus: () => invoke<McpStatus>('get_mcp_status'),
  setMcpConfig: (enabled: boolean, port: number) => invoke<McpStatus>('set_mcp_config', { enabled, port }),
  regenerateMcpToken: () => invoke<McpStatus>('regenerate_mcp_token'),
  listProjectSettings: () => invoke<ProjectSettings[]>('list_project_settings'),
  setProjectSettings: (settings: ProjectSettings) =>
    invoke<ProjectSettings>('set_project_settings', { settings }),
  refreshProject: (path: string) => invoke<ProjectRecord | null>('refresh_project', { path }),
  listEditors: () => invoke<EditorEntry[]>('list_editors'),
  saveEditors: (editors: EditorEntry[]) => invoke<EditorEntry[]>('save_editors', { editors }),
  openFolder: (path: string) => invoke<void>('open_folder', { path }),
  openInTerminal: (path: string) => invoke<void>('open_in_terminal', { path }),
  runProjectCommand: (
    path: string,
    commandId:
      | 'tauri_dev'
      | 'tauri_build'
      | 'cargo_tauri_dev'
      | 'cargo_tauri_build'
      | 'cargo_check'
      | 'cargo_build'
      | 'cargo_build_release'
      | 'cargo_run'
      | 'cargo_test'
      | 'cargo_clippy'
      | 'cargo_update'
      | 'cargo_clean'
      | 'cargo_rebuild'
      | 'cargo_rebuild_release'
  ) => invoke<string>('run_project_command', { path, commandId }),
  openInEditor: (editorId: string, path: string) =>
    invoke<void>('open_in_editor', { editorId, path }),
  getAppInfo: () => invoke<AppInfo>('get_app_info'),
  checkForUpdates: () => invoke<UpdateCheckResult>('check_for_updates'),
  downloadAndInstallUpdate: (version: string, installerUrl: string, sumsUrl: string) =>
    invoke<string>('download_and_install_update', { version, installerUrl, sumsUrl }),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  evaluateRules: () => invoke<RuleReport>('evaluate_rules'),
  runAutoClean: (dryRun: boolean) => invoke<AutoCleanRunResult>('run_auto_clean', { dryRun }),
  quitApp: () => invoke<void>('quit_app'),

  listScanRoots: () => invoke<ScanRoot[]>('list_scan_roots'),
  addScanRoot: (path: string) => invoke<ScanRoot>('add_scan_root', { path }),
  removeScanRoot: (id: number) => invoke<void>('remove_scan_root', { id }),
  setScanRootEnabled: (id: number, enabled: boolean) =>
    invoke<void>('set_scan_root_enabled', { id, enabled }),

  listExclusions: () => invoke<Exclusion[]>('list_exclusions'),
  addExclusion: (pattern: string) => invoke<Exclusion>('add_exclusion', { pattern }),
  removeExclusion: (id: number) => invoke<void>('remove_exclusion', { id }),

  startScan: (roots?: string[], full = false) =>
    invoke<void>('start_scan', { roots: roots ?? null, full }),
  scanRoot: (path: string, full = false) => invoke<void>('scan_root', { path, full }),
  cancelScan: () => invoke<void>('cancel_scan'),

  listProjects: (filter?: ProjectFilter) =>
    invoke<ProjectRecord[]>('list_projects', { filter: filter ?? null }),
  listCacheItems: () => invoke<Item[]>('list_cache_items'),
  listToolchains: () => invoke<ToolchainInfo[]>('list_toolchains'),
  getBreakdown: (includeToolchains = true) =>
    invoke<DiskUsageBreakdown>('get_breakdown', { includeToolchains }),

  buildPlan: (itemIds: number[]) => invoke<CleanPlan>('build_plan', { itemIds }),
  runPlan: (planId: number) => invoke<void>('run_plan', { planId }),
  rescueArtifacts: (projectId: number, dest: string) =>
    invoke<RescueResult>('rescue_artifacts', { projectId, dest }),
  listCleanupHistory: () => invoke<CleanupHistoryRecord[]>('list_cleanup_history'),

  pickFolder: async (title = 'Select folder'): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === 'string' ? selected : null;
  },

  onScanProgress: (cb: (e: ScanProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ScanProgressEvent>('scan:progress', (ev) => cb(ev.payload)),
  onScanItem: (cb: (p: ProjectRecord) => void): Promise<UnlistenFn> =>
    listen<ProjectRecord>('scan:item', (ev) => cb(ev.payload)),
  onScanDone: (cb: (e: ScanDoneEvent) => void): Promise<UnlistenFn> =>
    listen<ScanDoneEvent>('scan:done', (ev) => cb(ev.payload)),
  onCleanProgress: (cb: (e: CleanProgressEvent) => void): Promise<UnlistenFn> =>
    listen<CleanProgressEvent>('clean:progress', (ev) => cb(ev.payload)),
  onCleanItem: (cb: (e: CleanEntryResult) => void): Promise<UnlistenFn> =>
    listen<CleanEntryResult>('clean:item', (ev) => cb(ev.payload)),
  onCleanDone: (cb: (s: CleanupSummary) => void): Promise<UnlistenFn> =>
    listen<CleanupSummary>('clean:done', (ev) => cb(ev.payload)),
  onWatchUpdated: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('watch:updated', () => cb()),
  onCacheUpdated: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('cache:updated', () => cb()),
  onAutoDone: (cb: (res: AutoCleanRunResult) => void): Promise<UnlistenFn> =>
    listen<AutoCleanRunResult>('auto:done', (ev) => cb(ev.payload)),
};
