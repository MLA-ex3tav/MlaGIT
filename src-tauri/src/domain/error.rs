use std::fmt;

use serde::{Deserialize, Serialize};

pub type AppResult<T> = Result<T, AppError>;

/// Stable, language-agnostic error codes. The frontend switches on these,
/// never on the human-readable message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    OperationCanceled,
    GitDetached,
    GitConflict,
    GitAuth,
    GitDirtyWorktree,
    GitNotRepo,
    AuthMissing,
    AuthInvalid,
    RateLimited,
    Network,
    NotFound,
    ProjectNotAllowed,
    ProviderResolveFailed,
    ProviderUnsupported,
    Io,
    Config,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OperationCanceled => "OPERATION_CANCELED",
            Self::GitDetached => "GIT_DETACHED",
            Self::GitConflict => "GIT_CONFLICT",
            Self::GitAuth => "GIT_AUTH",
            Self::GitDirtyWorktree => "GIT_DIRTY_WORKTREE",
            Self::GitNotRepo => "GIT_NOT_REPO",
            Self::AuthMissing => "AUTH_MISSING",
            Self::AuthInvalid => "AUTH_INVALID",
            Self::RateLimited => "RATE_LIMITED",
            Self::Network => "NETWORK",
            Self::NotFound => "NOT_FOUND",
            Self::ProjectNotAllowed => "PROJECT_NOT_ALLOWED",
            Self::ProviderResolveFailed => "PROVIDER_RESOLVE_FAILED",
            Self::ProviderUnsupported => "PROVIDER_UNSUPPORTED",
            Self::Io => "IO",
            Self::Config => "CONFIG",
            Self::Internal => "INTERNAL",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    pub details: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            details: None,
        }
    }

    /// Marks the error as safe to retry with backoff.
    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    /// Attaches technical context after redacting every known secret shape.
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(redact(&details.into()));
        self
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::new(ErrorCode::Io, err.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(ErrorCode::Config, "JSON inválido").with_details(err.to_string())
    }
}

/// Replaces anything that looks like a credential with `[redacted]`.
pub fn redact(input: &str) -> String {
    let patterns = [
        r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]+",
        r"ghp_[A-Za-z0-9]{36}",
        r"github_pat_[A-Za-z0-9_]{22,}",
        r"sbp_[a-f0-9]{40}",
    ];

    let mut out = input.to_string();
    for pattern in patterns {
        let re = regex::Regex::new(pattern).expect("valid redaction pattern");
        out = re.replace_all(&out, "[redacted]").into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_serializes_with_stable_code() {
        let err = AppError::new(ErrorCode::AuthMissing, "falta token");
        let value = serde_json::to_value(&err).unwrap();
        assert_eq!(value["code"], "AUTH_MISSING");
        assert_eq!(value["retryable"], false);
        assert_eq!(value["message"], "falta token");
    }

    #[test]
    fn retryable_is_serialized() {
        let err = AppError::new(ErrorCode::Network, "sin red").retryable();
        assert_eq!(serde_json::to_value(err).unwrap()["retryable"], true);
    }

    #[test]
    fn redact_hides_tokens() {
        let raw = concat!(
            "Bearer ghp_abcdefghijklmnopqrstuvwxyz0123456789 y sbp_",
            "0123456789abcdef0123456789abcdef01234567"
        );
        let out = redact(raw);
        assert!(!out.contains("ghp_"));
        assert!(!out.contains("sbp_"));
        assert!(!out.to_lowercase().contains("bearer ghp"));
        assert!(out.contains("[redacted]"));
    }

    #[test]
    fn details_are_redacted() {
        let err = AppError::new(ErrorCode::GitAuth, "push falló")
            .with_details("token=github_pat_1234567890abcdefghijklmnop");
        assert!(!err.details.unwrap().contains("github_pat_"));
    }
}
