//! Errors, with the distinctions the dispatcher's policy depends on.

use serde_json::{json, Value};

pub type Result<T> = std::result::Result<T, TroupeError>;

/// What went wrong, at the granularity the surfaces need.
#[derive(Debug, thiserror::Error)]
pub enum TroupeError {
    /// Something the caller named does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// A filesystem operation failed.
    #[error("io: {0}")]
    Io(String),
    /// The caller is not allowed to do this (human-only, not agent-safe, declined).
    #[error("denied: {0}")]
    Denied(String),
    /// The capability needs a human's approval before it can run. `token` is
    /// the single-use approval that was just queued for this exact invocation
    /// (`None` when the refusal came from a trust check that queued nothing).
    #[error("approval required: {reason}")]
    ApprovalRequired { capability: String, reason: String, token: Option<String> },
    /// The request itself was malformed (bad arguments, invalid enum value).
    #[error("invalid: {0}")]
    Invalid(String),
    /// Repeating a call with the same idempotency key but different arguments, or a conflict.
    #[error("conflict: {0}")]
    Conflict(String),
    /// The capability does not support what was asked (e.g. dry-run).
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// A budget was exceeded.
    #[error("budget exceeded: {0}")]
    Budget(String),
    /// A provider or network failure.
    #[error("provider: {0}")]
    Provider(String),
    /// Anything internal.
    #[error("internal: {0}")]
    Internal(String),
}

impl TroupeError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }
    pub fn denied(msg: impl Into<String>) -> Self {
        Self::Denied(msg.into())
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(msg.into())
    }
    pub fn provider(msg: impl Into<String>) -> Self {
        Self::Provider(msg.into())
    }
    pub fn budget(msg: impl Into<String>) -> Self {
        Self::Budget(msg.into())
    }
    pub fn unsupported(msg: impl Into<String>) -> Self {
        Self::Unsupported(msg.into())
    }

    /// Stable machine code for a surface to branch on.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::Io(_) => "io_error",
            Self::Denied(_) => "denied",
            Self::ApprovalRequired { .. } => "approval_required",
            Self::Invalid(_) => "invalid_request",
            Self::Conflict(_) => "conflict",
            Self::Unsupported(_) => "unsupported",
            Self::Budget(_) => "budget_exceeded",
            Self::Provider(_) => "provider_error",
            Self::Internal(_) => "internal_error",
        }
    }

    /// A JSON object for the `error` field of an MCP or CLI result.
    pub fn to_json(&self) -> Value {
        json!({ "code": self.code(), "message": self.to_string() })
    }
}

impl From<rusqlite::Error> for TroupeError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Internal(format!("sqlite: {e}"))
    }
}

impl From<std::io::Error> for TroupeError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<serde_json::Error> for TroupeError {
    fn from(e: serde_json::Error) -> Self {
        Self::Internal(format!("json: {e}"))
    }
}
