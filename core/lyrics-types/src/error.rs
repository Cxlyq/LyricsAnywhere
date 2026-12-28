//! Unified error definitions for LyricsAnywhere Core.
//!
//! All internal module failures must be converted into [`CoreError`] before crossing
//! the public API / IPC / FFI boundary.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Standardized error category codes safe for cross-platform UI handling and localization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// Invalid user input or malformed configuration.
    InvalidConfig,
    /// Invalid or unsupported storage path.
    StorageError,
    /// Network transport failure (DNS, TCP, TLS, timeout).
    NetworkError,
    /// Proxy configuration invalid or proxy server unreachable.
    ProxyError,
    /// Upstream provider returned an HTTP error or unexpected payload.
    ProviderError,
    /// Upstream API rate limit exceeded.
    RateLimited,
    /// Missing or invalid API credentials.
    Unauthorized,
    /// Requested lyrics could not be found from any enabled provider.
    LyricsNotFound,
    /// LRC or lyrics payload failed to parse.
    LyricsParseError,
    /// Requested asset does not exist or failed checksum verification.
    AssetError,
    /// Japanese dictionary is not installed or not loaded in memory.
    DictionaryNotReady,
    /// Operation was cancelled (e.g. due to track skip or user cancellation).
    Cancelled,
    /// Unexpected internal failure.
    InternalError,
}

/// Cross-platform structured error returned across IPC and FFI boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(rename_all = "camelCase")]
#[error("[{code:?}] {message}")]
pub struct CoreError {
    /// Machine-readable error category.
    pub code: ErrorCode,
    /// Human-readable summary suitable for logs or fallback display.
    pub message: String,
    /// Whether retrying the operation later may succeed.
    pub retryable: bool,
    /// Optional diagnostic detail (never contains raw API secrets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl CoreError {
    /// Creates a non-retryable [`CoreError`].
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            detail: None,
        }
    }

    /// Creates a retryable [`CoreError`].
    pub fn retryable(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: true,
            detail: None,
        }
    }

    /// Attaches safe diagnostic detail to the error.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Standard result alias used throughout LyricsAnywhere Core.
pub type CoreResult<T> = Result<T, CoreError>;
