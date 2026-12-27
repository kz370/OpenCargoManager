export type ItemKind =
  | 'incremental'
  | 'profile'
  | 'targetTriple'
  | 'registryIndex'
  | 'registryCache'
  | 'registrySrc'
  | 'gitDb'
  | 'gitCheckout'
  | 'toolchain'
  | 'protected'
  | 'unknown';

export type Safety = 'safe' | 'slowRebuild' | 'needsInternet' | 'keep';

export type DeleteMode = 'permanent' | 'recycleBin';

export type CleanEntryStatus = 'deleted' | 'skipped' | 'failed';

export type NavTab = 'overview' | 'projects' | 'cache' | 'tools' | 'history' | 'settings';

export interface ScanRoot {
  id: number;
  path: string;
  enabled: boolean;
}

export interface Exclusion {
  id: number;
  pattern: string;
}

export interface ArtifactInfo {
  path: string;
  name: string;
  bytes: number;
  extension: string;
  profile: string | null;
}

export interface Item {
  id: number;
  projectId: number | null;
  kind: ItemKind;
  path: string;
  bytes: number;
  lastModified: number;
  safety: Safety;
  inUse: boolean;
  inUseReason: string | null;
  note: string;
  profile: string | null;
  targetTriple: string | null;
}

export interface ProjectRecord {
  id: number;
  rootPath: string;
  name: string;
  targetPath: string;
  sharedProjects: string[];
  isTauri: boolean;
  isWorkspace: boolean;
  isOrphan: boolean;
  hasTarget: boolean;
  totalBytes: number;
  lastModified: number;
  lastSeen: number;
  inUse: boolean;
  inUseReason: string | null;
  safety: Safety;
  items: Item[];
  artifacts: ArtifactInfo[];
}

export interface PlanWarning {
  itemId: number;
  path: string;
  message: string;
  blocking: boolean;
}

export interface CleanPlan {
  id: number;
  itemIds: number[];
  items: Item[];
  warnings: PlanWarning[];
  totalBytes: number;
  deletableBytes: number;
  deleteMode: DeleteMode;
  createdAt: number;
}

export interface CleanEntryResult {
  itemId: number;
  path: string;
  bytes: number;
  status: CleanEntryStatus;
  message: string;
}

export interface CleanupSummary {
  cleanupId: number;
  startedAt: number;
  freedBytes: number;
  deleteMode: DeleteMode;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  entries: CleanEntryResult[];
}

export interface CleanupHistoryEntry {
  path: string;
  bytes: number;
  status: string;
  message: string;
}

export interface CleanupHistoryRecord {
  id: number;
  startedAt: number;
  freedBytes: number;
  deleteMode: DeleteMode;
  entries: CleanupHistoryEntry[];
}

export interface ToolchainInfo {
  name: string;
  isDefault: boolean;
  isActive: boolean;
  bytes: number | null;
  targets: string[];
  path: string | null;
}

export interface DiskUsageBreakdown {
  totalBytes: number;
  buildOutputBytes: number;
  registryBytes: number;
  gitBytes: number;
  toolchainBytes: number;
  safeBytes: number;
}

export interface AppSettings {
  theme: string;
  deleteMode: DeleteMode;
  firstRunComplete: boolean;
  closeToTray: boolean;
  autoWatch: boolean;
  cargoHome: string;
  rustupHome: string;
}

export interface ScanProgressEvent {
  phase: string;
  scannedDirs: number;
  foundProjects: number;
  currentPath: string;
}

export interface ScanDoneEvent {
  projects: number;
  cacheItems: number;
  totalBytes: number;
  cancelled: boolean;
  durationMs: number;
  warnings: string[];
}

export interface ProjectFilter {
  query?: string | null;
  safety?: Safety | null;
  onlyTauri?: boolean;
  onlyOrphan?: boolean;
  hideInUse?: boolean;
  sortBy?: string | null;
  sortDesc?: boolean;
}

export interface RescueResult {
  copied: string[];
  skipped: string[];
  totalBytes: number;
}
