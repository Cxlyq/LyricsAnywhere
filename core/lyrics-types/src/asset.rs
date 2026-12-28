//! Manageable large asset (e.g. Vibrato UniDic dictionary) lifecycle contracts.

use serde::{Deserialize, Serialize};

/// Category of an external downloadable/manageable large asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    /// Japanese morphological dictionary for Vibrato (e.g. UniDic zstd archive).
    JapaneseDictionary,
}

/// Lifecycle state of a manageable asset exposed to the frontend Asset Manager UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum AssetState {
    /// Not present on disk.
    NotInstalled,
    /// Currently downloading into `cache_dir/*.part`.
    #[serde(rename_all = "camelCase")]
    Downloading {
        /// Bytes received so far.
        downloaded_bytes: u64,
        /// Total expected bytes, if known from manifest / Content-Length.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total_bytes: Option<u64>,
    },
    /// Verifying SHA-256 digest and atomically moving into `assets_dir`.
    Verifying,
    /// Installed on disk inside `assets_dir`, but NOT currently loaded into RAM.
    #[serde(rename_all = "camelCase")]
    Installed {
        /// Actual disk size in bytes.
        installed_bytes: u64,
    },
    /// Currently deserializing/loading from disk into RAM.
    Loading,
    /// Installed on disk and actively loaded in memory.
    #[serde(rename_all = "camelCase")]
    Loaded {
        /// Actual disk size in bytes.
        installed_bytes: u64,
    },
    /// Last lifecycle action failed (retryable from frontend).
    #[serde(rename_all = "camelCase")]
    Failed {
        /// Human-readable error message.
        reason: String,
    },
}

/// Complete metadata and runtime status for a manageable asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDescriptor {
    /// Stable asset identifier (e.g. `"ja-unidic-compact-v1"`).
    pub id: String,
    /// Asset category.
    pub kind: AssetKind,
    /// Human-readable display name.
    pub display_name: String,
    /// Short description of size/accuracy trade-offs.
    pub description: String,
    /// Semantic version string.
    pub version: String,
    /// Estimated download size in bytes.
    pub expected_bytes: u64,
    /// Expected SHA-256 hex digest for integrity verification.
    pub sha256: String,
    /// Current runtime lifecycle state.
    pub state: AssetState,
}
