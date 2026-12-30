//! Lyrics document, LRC line representation, and multi-level search contracts.

use serde::{Deserialize, Serialize};

use crate::media::TrackIdentity;

/// Optional word/syllable-level timing for karaoke or enhanced LRC (`<mm:ss.xx>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTiming {
    /// Start timestamp in milliseconds relative to track start.
    pub start_ms: u64,
    /// Optional end timestamp in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    /// Word or syllable text.
    pub text: String,
}

/// A single parsed line inside a [`LyricDocument`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    /// Zero-based line index within `LyricDocument.lines`.
    pub index: u32,
    /// Start timestamp in milliseconds (`None` for unsynced plain lyrics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    /// Optional end timestamp in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    /// Primary lyric text (e.g. Japanese original).
    pub text: String,
    /// Embedded translation line if present in a dual-language LRC source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_translation: Option<String>,
    /// Optional word-level timings for enhanced LRC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<WordTiming>>,
}

/// Complete parsed lyrics payload cached and rendered by UI shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricDocument {
    /// Stable content hash / identifier used as cache key for annotations & translations.
    pub id: String,
    /// Logical track fingerprint this document is associated with.
    pub track_fingerprint: String,
    /// Identifier of the provider that supplied this document (e.g. `"lrclib"`, `"manual"`).
    pub source_provider: String,
    /// Whether `lines` contain valid timeline timestamps.
    pub is_synced: bool,
    /// Ordered list of lyric lines.
    pub lines: Vec<LyricLine>,
    /// Original raw LRC or plain text payload when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_lrc: Option<String>,
    /// Optional BCP-47 language hint (e.g. `"ja"`, `"en"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_hint: Option<String>,
}

/// Query passed to the multi-level lyrics waterfall fetcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsQuery {
    /// Target track metadata.
    pub track: TrackIdentity,
    /// Bypass `cache.db` and re-fetch from remote providers when `true`.
    #[serde(default)]
    pub force_refresh: bool,
    /// Optional preferred provider ID to prioritize.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_provider: Option<String>,
}

/// Manual keyword query triggered when automatic metadata matching fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualSearchQuery {
    /// Free-text search keyword (song title or lyric snippet).
    pub keyword: String,
    /// Optional artist filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
}

/// Lightweight search result item returned for manual candidate selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSearchCandidate {
    /// Provider-scoped candidate ID.
    pub candidate_id: String,
    /// Provider identifier (e.g. `"lrclib"`).
    pub source_provider: String,
    /// Candidate track title.
    pub title: String,
    /// Candidate artist name.
    pub artist: String,
    /// Optional album name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Optional duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Whether synced timestamps are available for this candidate.
    pub is_synced: bool,
}

/// Summary metadata for a user-imported manual lyrics entry stored in `userdata.db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualLyricsSummary {
    /// Normalized track fingerprint identifying the bound song.
    pub track_fingerprint: String,
    /// User-supplied track title when saved (may be `None` for legacy v1 rows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// User-supplied artist name when saved (may be `None` for legacy v1 rows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// Whether the stored lyrics contain synchronized timestamps.
    pub is_synced: bool,
    /// Total number of parsed lyric lines.
    pub line_count: u32,
    /// Last modification timestamp in UTC epoch milliseconds.
    pub updated_at_ms: i64,
}

/// Dry-run parse preview returned before saving user-imported `.lrc` or plain text lyrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPreviewResult {
    /// Whether valid LRC timestamps were detected.
    pub is_synced: bool,
    /// Total number of parsed lyric lines.
    pub line_count: u32,
    /// Detected BCP-47 language hint (e.g. `"ja"`, `"en"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_hint: Option<String>,
    /// Track title extracted from an embedded `[ti:...]` LRC tag, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_title: Option<String>,
    /// Artist name extracted from an embedded `[ar:...]` LRC tag, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_artist: Option<String>,
    /// First few parsed lyric lines for visual verification before saving.
    pub sample_lines: Vec<LyricLine>,
}
