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
            Safety::NeedsInternet => "Removing this requires downloading crates or git repos again.",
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub delete_mode: DeleteMode,
    pub first_run_complete: bool,
    pub close_to_tray: bool,
    pub auto_watch: bool,
    pub cargo_home: PathBuf,
    pub rustup_home: PathBuf,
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
