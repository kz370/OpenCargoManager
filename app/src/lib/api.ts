import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  AppSettings,
  CleanEntryResult,
  CleanPlan,
  CleanupHistoryRecord,
  CleanupSummary,
  DeleteMode,
  DiskUsageBreakdown,
  Exclusion,
  Item,
  ProjectFilter,
  ProjectRecord,
  RescueResult,
  ScanDoneEvent,
  ScanProgressEvent,
  ScanRoot,
  ToolchainInfo,
} from './types';

export const api = {
  getSettings: () => invoke<AppSettings>('get_settings'),
  setTheme: (theme: string) => invoke<void>('set_theme', { theme }),
  setDeleteMode: (mode: DeleteMode) => invoke<void>('set_delete_mode', { mode }),
  setFirstRunComplete: (complete: boolean) => invoke<void>('set_first_run_complete', { complete }),
  setCloseToTray: (enabled: boolean) => invoke<void>('set_close_to_tray', { enabled }),
  setAutoWatch: (enabled: boolean) => invoke<void>('set_auto_watch', { enabled }),
  quitApp: () => invoke<void>('quit_app'),

  listScanRoots: () => invoke<ScanRoot[]>('list_scan_roots'),
  addScanRoot: (path: string) => invoke<ScanRoot>('add_scan_root', { path }),
  removeScanRoot: (id: number) => invoke<void>('remove_scan_root', { id }),
  setScanRootEnabled: (id: number, enabled: boolean) =>
    invoke<void>('set_scan_root_enabled', { id, enabled }),

  listExclusions: () => invoke<Exclusion[]>('list_exclusions'),
  addExclusion: (pattern: string) => invoke<Exclusion>('add_exclusion', { pattern }),
  removeExclusion: (id: number) => invoke<void>('remove_exclusion', { id }),

  startScan: (roots?: string[]) => invoke<void>('start_scan', { roots: roots ?? null }),
  scanRoot: (path: string) => invoke<void>('scan_root', { path }),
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
  onCleanItem: (cb: (e: CleanEntryResult) => void): Promise<UnlistenFn> =>
    listen<CleanEntryResult>('clean:item', (ev) => cb(ev.payload)),
  onCleanDone: (cb: (s: CleanupSummary) => void): Promise<UnlistenFn> =>
    listen<CleanupSummary>('clean:done', (ev) => cb(ev.payload)),
  onWatchUpdated: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>('watch:updated', () => cb()),
};
