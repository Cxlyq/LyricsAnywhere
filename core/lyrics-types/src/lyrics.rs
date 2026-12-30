//! Lyrics document, LRC line representation, and multi-level search contracts.

use serde::{Deserialize, Serialize};

use crate::ja::RubySegment;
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

/// Kind of remote lyrics provider in the L1/L2 resolution waterfall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LyricsProviderKind {
    /// Built-in open-source LRCLIB provider (`https://lrclib.net` or custom mirror).
    BuiltInLrclib,
    /// User-configured third-party HTTP provider adhering to `docs/lyrics-provider-spec.md`.
    CustomHttp,
}

/// Configuration entry for a single remote lyrics provider (built-in or custom HTTP).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsProviderConfig {
    /// Unique stable identifier (e.g. `"lrclib"`, `"my-local-adapter"`).
    pub id: String,
    /// Human-readable display label shown in settings and candidate lists.
    pub display_name: String,
    /// Protocol adapter implementation kind.
    pub kind: LyricsProviderKind,
    /// Whether this provider participates in waterfall lookup and manual search.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Dispatch priority in the waterfall (lower numbers are queried first).
    #[serde(default)]
    pub priority: u32,
    /// Base HTTP(S) URL (defaults to `https://lrclib.net` for `BuiltInLrclib`; required for `CustomHttp`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Optional HTTP header name for `api_key` (defaults to `Authorization: Bearer <key>` when omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_header_name: Option<String>,
    /// Optional provider API key (injected in-memory from OS secure storage; never persisted to JSON).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Whether `/v1/search` and `/v1/lyrics/{candidateId}` are implemented by this provider.
    #[serde(default = "default_true")]
    pub supports_search: bool,
}

impl LyricsProviderConfig {
    /// Returns the default built-in LRCLIB provider configuration.
    pub fn default_lrclib() -> Self {
        Self {
            id: "lrclib".to_string(),
            display_name: "LRCLIB (Built-in)".to_string(),
            kind: LyricsProviderKind::BuiltInLrclib,
            enabled: true,
            priority: 0,
            base_url: Some("https://lrclib.net".to_string()),
            auth_header_name: None,
            api_key: None,
            supports_search: true,
        }
    }
}

/// Connectivity and schema verification result returned by `test_lyrics_provider`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsProviderTestResult {
    /// Identifier of the tested provider.
    pub provider_id: String,
    /// Round-trip latency in milliseconds.
    pub latency_ms: u64,
    /// Whether the probe track returned a matching lyrics document (`false` on clean `404`).
    pub matched: bool,
    /// Whether the matched document contains synced timestamps.
    pub is_synced: bool,
    /// Number of parsed lyric lines (0 when `matched` is `false`).
    pub line_count: u32,
    /// First non-empty lyric line preview, if matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_line: Option<String>,
}

/// User-authored translation override for a single lyric line persisted in `userdata.db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserTranslationOverride {
    /// Associated [`LyricDocument`] ID.
    pub lyric_doc_id: String,
    /// Target language code (e.g. `"zh-CN"`).
    pub target_lang: String,
    /// Zero-based line index.
    pub line_index: u32,
    /// User-corrected translation text.
    pub text: String,
}

/// Unified user correction request for editing a single lyric line's text, Furigana/Romaji,
/// and/or translation from the desktop or mobile UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineCorrectionRequest {
    /// Track metadata owning the active lyric document.
    pub track: TrackIdentity,
    /// Content ID of the active [`LyricDocument`].
    pub lyric_doc_id: String,
    /// Zero-based index of the lyric line being edited.
    pub line_index: u32,
    /// Optional updated lyric text (forks the song into `manual_lyrics` when changed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_text: Option<String>,
    /// Optional user-edited Ruby segments (concatenated `surface` must match final line text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<RubySegment>>,
    /// Optional explicit custom Romaji override (`None` or blank auto-computes from segments).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_romaji: Option<String>,
    /// Optional user-edited translation text (empty string clears any user translation override).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

fn default_true() -> bool {
    true
}
