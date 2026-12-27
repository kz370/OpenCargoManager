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

export type NavTab = 'overview' | 'projects' | 'cache' | 'rules' | 'tools' | 'history' | 'settings';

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

export interface CleanProgressEvent {
  deletedBytes: number;
  totalBytes: number;
  deletedFiles: number;
  itemsDone: number;
  totalItems: number;
  currentPath: string;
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
  source: string;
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

export interface AppInfo {
  name: string;
  version: string;
  license: string;
  repoUrl: string;
  websiteUrl: string;
  releasesUrl: string;
}

export type UpdateStatus = 'upToDate' | 'updateAvailable' | 'developmentVersion' | 'noRelease';

export interface UpdateCheckResult {
  status: UpdateStatus;
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  installerUrl: string | null;
  sumsUrl: string | null;
  publishedAt: string | null;
}

export interface CleanupHistoryRecord {
  id: number;
  startedAt: number;
  freedBytes: number;
  deleteMode: DeleteMode;
  source: string;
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

export interface AutoCleanConfig {
  enabled: boolean;
  staleDays: number;
  minFreeGb: number;
  includeRelease: boolean;
  idleMinutes: number;
  sizeLimitEnabled: boolean;
  sizeLimitDefaultGb: number;
}

export interface ProjectSettings {
  path: string;
  neverClean: boolean;
  hidden: boolean;
  excluded: boolean;
  sizeLimitEnabled: boolean | null;
  sizeLimitGb: number | null;
}

export interface RuleCandidate {
  projectId: number;
  projectName: string;
  itemId: number;
  path: string;
  kind: ItemKind;
  bytes: number;
  reason: string;
  rule: string;
}

export interface RuleSkip {
  projectId: number;
  projectName: string;
  path: string;
  reason: string;
}

export interface RuleWarning {
  projectId: number | null;
  projectName: string | null;
  message: string;
}

export interface RuleReport {
  candidates: RuleCandidate[];
  skipped: RuleSkip[];
  warnings: RuleWarning[];
  totalBytes: number;
  itemIds: number[];
  evaluatedAt: number;
}

export interface AutoCleanRunResult {
  dryRun: boolean;
  report: RuleReport;
  summary: CleanupSummary | null;
}

export interface EditorEntry {
  id: string;
  name: string;
  command: string;
  args: string[];
  hidden: boolean;
  isCustom: boolean;
  available: boolean;
}

export type DebugProfilePreset = 'balanced' | 'smallest';

export interface ProfileKeyValue {
  key: string;
  current: string | null;
  next: string | null;
  changed: boolean;
}

export interface DebugProfilePreview {
  filePath: string;
  fileExists: boolean;
  isGlobal: boolean;
  action: 'apply' | 'restore';
  preset: DebugProfilePreset | null;
  keys: ProfileKeyValue[];
  diff: string;
  hasChanges: boolean;
  hasBackup: boolean;
  backupPreset: string | null;
  warnings: string[];
  modifiedSinceApply: string[];
  cleanupItemIds: number[];
}

export interface DebugProfileApplyResult {
  filePath: string;
  isGlobal: boolean;
  action: 'apply' | 'restore';
  warnings: string[];
  cleanupItemIds: number[];
}

export interface McpStatus {
  running: boolean;
  enabled: boolean;
  port: number;
  url: string;
  token: string;
  error: string | null;
}

export interface AppSettings {
  theme: string;
  deleteMode: DeleteMode;
  firstRunComplete: boolean;
  closeToTray: boolean;
  autoWatch: boolean;
  startWithWindows: boolean;
  startMinimized: boolean;
  dataDir: string;
  rescueMode: 'base' | 'inProject';
  rescueBaseDir: string;
  autoClean: AutoCleanConfig;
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
