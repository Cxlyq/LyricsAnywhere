//! Core-to-shell push event definitions.
//!
//! Platform shells register a callback listener to receive these events and forward
//! them to Tauri (`app.emit`) or Android Kotlin (`StateFlow` / `SharedFlow`).

use serde::{Deserialize, Serialize};

use crate::ai::{LineExplanation, TranslationResult};
use crate::asset::AssetState;
use crate::error::CoreError;
use crate::ja::AnnotationResult;
use crate::lyrics::LyricDocument;
use crate::media::{SyncSnapshot, TrackIdentity};

/// Unified event envelope emitted asynchronously by `LyricsEngine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload", rename_all = "camelCase")]
pub enum CoreEvent {
    /// Active media track changed (after debouncing rapid skips).
    #[serde(rename_all = "camelCase")]
    TrackChanged {
        /// Logical fingerprint computed for the new track.
        track_fingerprint: String,
        /// Track metadata reported by the host media session.
        track: TrackIdentity,
    },
    /// Lyrics were resolved (from local manual import, cache, or remote provider).
    LyricsLoaded(LyricDocument),
    /// Japanese Furigana & Romaji annotation finished (or degraded cleanly).
    AnnotationReady(AnnotationResult),
    /// Whole-song translation finished (from cache or remote provider).
    TranslationReady(TranslationResult),
    /// Periodic or state-triggered timeline synchronization update.
    SyncTick(SyncSnapshot),
    /// Incremental token chunk emitted while streaming an LLM line explanation.
    #[serde(rename_all = "camelCase")]
    ExplainStreamChunk {
        /// Correlating request ID from [`crate::ai::ExplainLineRequest::request_id`].
        request_id: String,
        /// Incremental text delta.
        delta_text: String,
    },
    /// Structured LLM line explanation finished.
    ExplainCompleted(LineExplanation),
    /// Download progress update for a manageable large asset.
    #[serde(rename_all = "camelCase")]
    AssetDownloadProgress {
        /// Target asset identifier.
        asset_id: String,
        /// Bytes downloaded so far.
        downloaded_bytes: u64,
        /// Expected total bytes if known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total_bytes: Option<u64>,
        /// Smoothed transfer speed in bytes per second.
        speed_bps: u64,
    },
    /// Lifecycle state transition for a manageable large asset.
    #[serde(rename_all = "camelCase")]
    AssetStateChanged {
        /// Target asset identifier.
        asset_id: String,
        /// Updated lifecycle state.
        state: AssetState,
    },
    /// Non-fatal asynchronous error surfaced to UI (e.g. provider rate limit or proxy failure).
    ErrorOccurred(CoreError),
}
