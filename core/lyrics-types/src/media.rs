//! Media playback input and timeline synchronization contracts.

use serde::{Deserialize, Serialize};

/// Canonical metadata identifying a playing track from the host OS media session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackIdentity {
    /// Track title as reported by the media player.
    pub title: String,
    /// Artist name(s) as reported by the media player.
    pub artist: String,
    /// Optional album name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Optional total track duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Source player identifier (e.g. `"spotify"`, `"chromium"`, `"com.spotify.music"`).
    #[serde(default)]
    pub source_app: String,
}

/// Playback transport state reported by the host OS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackStatus {
    /// Media is actively playing.
    Playing,
    /// Media is paused at the reported position.
    Paused,
    /// No active media playback.
    #[default]
    Stopped,
}

/// Snapshot pushed from the platform shell (Win11 GSMTC / Linux MPRIS2 / Android MediaController).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPlaybackInput {
    /// Currently active track metadata, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<TrackIdentity>,
    /// Current playback state.
    pub status: PlaybackStatus,
    /// Playback position in milliseconds at `captured_at_ms`.
    pub position_ms: u64,
    /// Playback speed multiplier (typically `1.0`).
    #[serde(default = "default_playback_rate")]
    pub playback_rate: f64,
    /// UTC epoch timestamp in milliseconds when `position_ms` was observed.
    pub captured_at_ms: i64,
}

/// Synchronized lyrics state emitted to UI shells for rendering the floating overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSnapshot {
    /// Logical fingerprint of the currently synchronized track.
    pub track_fingerprint: String,
    /// Current playback status.
    pub status: PlaybackStatus,
    /// Interpolated effective playback position in milliseconds (including `applied_offset_ms`).
    pub current_position_ms: i64,
    /// Index of the active lyric line in `LyricDocument.lines`, if synced and within range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_line_index: Option<u32>,
    /// Index of the upcoming lyric line, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_line_index: Option<u32>,
    /// Normalized progress within the active line (`0.0..=1.0`).
    pub line_progress: f32,
    /// Per-track user timing offset applied in milliseconds.
    pub applied_offset_ms: i64,
}

fn default_playback_rate() -> f64 {
    1.0
}
