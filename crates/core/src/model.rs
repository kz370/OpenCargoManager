use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Incremental,
    Profile,
    TargetTriple,
    RegistryIndex,
    RegistryCache,
    RegistrySrc,
    GitDb,
    GitCheckout,
    Toolchain,
    Protected,
    Unknown,
}

impl ItemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ItemKind::Incremental => "incremental",
            ItemKind::Profile => "profile",
            ItemKind::TargetTriple => "targetTriple",
            ItemKind::RegistryIndex => "registryIndex",
            ItemKind::RegistryCache => "registryCache",
            ItemKind::RegistrySrc => "registrySrc",
            ItemKind::GitDb => "gitDb",
            ItemKind::GitCheckout => "gitCheckout",
            ItemKind::Toolchain => "toolchain",
            ItemKind::Protected => "protected",
            ItemKind::Unknown => "unknown",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "incremental" => ItemKind::Incremental,
            "profile" => ItemKind::Profile,
            "targetTriple" => ItemKind::TargetTriple,
            "registryIndex" => ItemKind::RegistryIndex,
            "registryCache" => ItemKind::RegistryCache,
            "registrySrc" => ItemKind::RegistrySrc,
            "gitDb" => ItemKind::GitDb,
            "gitCheckout" => ItemKind::GitCheckout,
            "toolchain" => ItemKind::Toolchain,
            "protected" => ItemKind::Protected,
            _ => ItemKind::Unknown,
        }
    }

    pub fn is_cache_kind(&self) -> bool {
        matches!(
            self,
            ItemKind::RegistryIndex
                | ItemKind::RegistryCache
                | ItemKind::RegistrySrc
                | ItemKind::GitDb
                | ItemKind::GitCheckout
                | ItemKind::Protected
                | ItemKind::Unknown
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Safety {
    Safe,
    SlowRebuild,
    NeedsInternet,
    Keep,
}

impl Safety {
    pub fn as_str(&self) -> &'static str {
        match self {
            Safety::Safe => "safe",
            Safety::SlowRebuild => "slowRebuild",
            Safety::NeedsInternet => "needsInternet",
            Safety::Keep => "keep",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "safe" => Safety::Safe,
            "slowRebuild" => Safety::SlowRebuild,
            "needsInternet" => Safety::NeedsInternet,
            _ => Safety::Keep,
        }
    }

    pub fn explanation(&self) -> &'static str {
        match self {
            Safety::Safe => "Recreated automatically from local data on the next build.",
            Safety::SlowRebuild => "Removing this forces a full recompile of the project.",
            Safety::NeedsInternet => {
                "Removing this requires downloading crates or git repos again."
            }
            Safety::Keep => "Protected or unrecognized item. Never deleted by this app.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DeleteMode {
    #[default]
    Permanent,
    RecycleBin,
}

impl DeleteMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeleteMode::Permanent => "permanent",
            DeleteMode::RecycleBin => "recycleBin",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "recycleBin" => DeleteMode::RecycleBin,
            _ => DeleteMode::Permanent,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRoot {
    pub id: i64,
    pub path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exclusion {
    pub id: i64,
    pub pattern: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactInfo {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub extension: String,
    pub profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: u64,
    pub root_path: PathBuf,
    pub name: String,
    pub target_path: PathBuf,
    pub shared_projects: Vec<PathBuf>,
    pub is_tauri: bool,
    pub is_workspace: bool,
    pub is_orphan: bool,
    pub has_target: bool,
    pub total_bytes: u64,
    /// Unix timestamp in seconds
    pub last_modified: u64,
    /// Unix timestamp in seconds
    pub last_seen: u64,
    pub in_use: bool,
    pub in_use_reason: Option<String>,
    pub safety: Safety,
    pub items: Vec<Item>,
    pub artifacts: Vec<ArtifactInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u64,
    pub project_id: Option<u64>,
    pub kind: ItemKind,
    pub path: PathBuf,
    pub bytes: u64,
    /// Unix timestamp in seconds
    pub last_modified: u64,
    pub safety: Safety,
    pub in_use: bool,
    pub in_use_reason: Option<String>,
    pub note: String,
    pub profile: Option<String>,
    pub target_triple: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanWarning {
    pub item_id: u64,
    pub path: PathBuf,
    pub message: String,
    pub blocking: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanPlan {
    pub id: u64,
    pub item_ids: Vec<u64>,
    pub items: Vec<Item>,
    pub warnings: Vec<PlanWarning>,
    pub total_bytes: u64,
    pub deletable_bytes: u64,
    pub delete_mode: DeleteMode,
    /// Unix timestamp in seconds
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanEntryStatus {
    Deleted,
    Skipped,
    Failed,
}

impl CleanEntryStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            CleanEntryStatus::Deleted => "deleted",
            CleanEntryStatus::Skipped => "skipped",
            CleanEntryStatus::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanProgressEvent {
    pub deleted_bytes: u64,
    pub total_bytes: u64,
    pub deleted_files: u64,
    pub items_done: usize,
    pub total_items: usize,
    pub current_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanEntryResult {
    pub item_id: u64,
    pub path: PathBuf,
    pub bytes: u64,
    pub status: CleanEntryStatus,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupSummary {
    pub cleanup_id: i64,
    pub started_at: u64,
    pub freed_bytes: u64,
    pub delete_mode: DeleteMode,
    pub source: String,
    pub deleted_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
    pub entries: Vec<CleanEntryResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupHistoryRecord {
    pub id: i64,
    pub started_at: u64,
    pub freed_bytes: u64,
    pub delete_mode: DeleteMode,
    pub source: String,
    pub entries: Vec<CleanupHistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupHistoryEntry {
    pub path: PathBuf,
    pub bytes: u64,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainInfo {
    pub name: String,
    pub is_default: bool,
    pub is_active: bool,
    pub bytes: Option<u64>,
    pub targets: Vec<String>,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsageBreakdown {
    pub total_bytes: u64,
    pub build_output_bytes: u64,
    pub registry_bytes: u64,
    pub git_bytes: u64,
    pub toolchain_bytes: u64,
    pub safe_bytes: u64,
}

/// Configured editor entry for the "Open with" right-click menu.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub hidden: bool,
    pub is_custom: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DebugProfilePreset {
    Balanced,
    Smallest,
}

impl DebugProfilePreset {
    pub fn as_str(&self) -> &'static str {
        match self {
            DebugProfilePreset::Balanced => "balanced",
            DebugProfilePreset::Smallest => "smallest",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        if s == "smallest" {
            DebugProfilePreset::Smallest
        } else {
            DebugProfilePreset::Balanced
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileKeyValue {
    pub key: String,
    pub current: Option<String>,
    pub next: Option<String>,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileKeyBackup {
    pub key: String,
    pub original_value: Option<String>,
    pub applied_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileBackupRecord {
    pub file_path: String,
    pub is_global: bool,
    pub preset: String,
    pub file_existed: bool,
    pub keys: Vec<ProfileKeyBackup>,
    pub applied_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugProfilePreview {
    pub file_path: String,
    pub file_exists: bool,
    pub is_global: bool,
    pub action: String,
    pub preset: Option<DebugProfilePreset>,
    pub keys: Vec<ProfileKeyValue>,
    pub diff: String,
    pub has_changes: bool,
    pub has_backup: bool,
    pub backup_preset: Option<String>,
    pub warnings: Vec<String>,
    pub modified_since_apply: Vec<String>,
    pub cleanup_item_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugProfileApplyResult {
    pub file_path: String,
    pub is_global: bool,
    pub action: String,
    pub warnings: Vec<String>,
    pub cleanup_item_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfig {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 3847,
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub running: bool,
    pub enabled: bool,
    pub port: u16,
    pub url: String,
    pub token: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub delete_mode: DeleteMode,
    pub first_run_complete: bool,
    pub close_to_tray: bool,
    pub auto_watch: bool,
    pub start_with_windows: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub data_dir: String,
    #[serde(default)]
    pub rescue_mode: String,
    #[serde(default)]
    pub rescue_base_dir: String,
    pub auto_clean: AutoCleanConfig,
    pub cargo_home: PathBuf,
    pub rustup_home: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoCleanConfig {
    /// Master switch for automatic cleaning. Off by default.
    pub enabled: bool,
    /// Clean eligible items when a project has not been built for this many days (default 30).
    pub stale_days: u64,
    /// Clean eligible items when free disk space on the project's drive falls below this many GB (default 20).
    pub min_free_gb: u64,
    /// Whether release profile/triple output may be cleaned automatically. Off by default.
    pub include_release: bool,
    /// Minimum idle time in minutes before a project is eligible for automatic cleaning (default 30).
    pub idle_minutes: u64,
    /// Global default per-project size limit toggle. Off by default.
    pub size_limit_enabled: bool,
    /// Global default per-project size limit in GB (default 10).
    pub size_limit_default_gb: u64,
}

impl Default for AutoCleanConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            stale_days: 30,
            min_free_gb: 20,
            include_release: false,
            idle_minutes: 30,
            size_limit_enabled: false,
            size_limit_default_gb: 10,
        }
    }
}

/// Per-project settings persisted by normalized project/target path so rescans never lose them.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectSettings {
    pub path: String,
    pub never_clean: bool,
    pub hidden: bool,
    pub excluded: bool,
    pub size_limit_enabled: Option<bool>,
    pub size_limit_gb: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleCandidate {
    pub project_id: u64,
    pub project_name: String,
    pub item_id: u64,
    pub path: PathBuf,
    pub kind: ItemKind,
    pub bytes: u64,
    pub reason: String,
    pub rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSkip {
    pub project_id: u64,
    pub project_name: String,
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleWarning {
    pub project_id: Option<u64>,
    pub project_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleReport {
    pub candidates: Vec<RuleCandidate>,
    pub skipped: Vec<RuleSkip>,
    pub warnings: Vec<RuleWarning>,
    pub total_bytes: u64,
    pub item_ids: Vec<u64>,
    pub evaluated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCleanRunResult {
    pub dry_run: bool,
    pub report: RuleReport,
    pub summary: Option<CleanupSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressEvent {
    pub phase: String,
    pub scanned_dirs: u64,
    pub found_projects: u64,
    pub current_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDoneEvent {
    pub projects: usize,
    pub cache_items: usize,
    pub total_bytes: u64,
    pub cancelled: bool,
    pub duration_ms: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectFilter {
    pub query: Option<String>,
    pub safety: Option<Safety>,
    pub only_tauri: bool,
    pub only_orphan: bool,
    pub hide_in_use: bool,
    pub sort_by: Option<String>,
    pub sort_desc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RescueResult {
    pub copied: Vec<PathBuf>,
    pub skipped: Vec<String>,
    pub total_bytes: u64,
}
