use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Invalid glob pattern '{pattern}': {message}")]
    InvalidPattern { pattern: String, message: String },

    #[error("Safety check refused path {path}: {reason}")]
    SafetyRefused { path: PathBuf, reason: String },

    #[error("Item not found: {0}")]
    ItemNotFound(u64),

    #[error("Project not found: {0}")]
    ProjectNotFound(u64),

    #[error("Plan not found or expired: {0}")]
    PlanNotFound(u64),

    #[error("Scan cancelled")]
    Cancelled,

    #[error("External tool error: {0}")]
    External(String),
}

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
