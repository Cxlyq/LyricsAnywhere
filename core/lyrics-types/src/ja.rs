//! Japanese morphological annotation (Furigana / Ruby & Romaji) contracts.

use serde::{Deserialize, Serialize};

/// Supported Japanese Romanization conventions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RomajiStyle {
    /// Modified Hepburn Romanization (default, most readable for singing/learning).
    #[default]
    Hepburn,
    /// Kunrei-shiki Romanization.
    Kunrei,
}

/// Provenance of a line's Furigana / Romaji reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnnotationSource {
    /// Generated instantaneously by the offline morphological analyzer (Vibrato + UniDic).
    #[default]
    Offline,
    /// Refined by an LLM to correct lyric-specific Ateji (当て字) readings.
    LlmRefined,
    /// Manually edited by the user.
    UserEdited,
}

/// High-level status of an annotation pass (supports graceful degradation when no dictionary is loaded).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnnotationStatus {
    /// Annotation succeeded normally.
    Ready,
    /// Japanese dictionary is not installed or currently unloaded; caller should gracefully degrade.
    DictionaryNotReady,
    /// Track does not appear to contain Japanese script requiring Furigana.
    NotApplicable,
}

/// Atomic ruby segment aligning Furigana strictly above Kanji characters (never covering okurigana).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RubySegment {
    /// Surface substring as it appears in the original lyric line (e.g. `"食"` or `"べる"`).
    pub surface: String,
    /// Hiragana reading placed above `surface` when `is_kanji` is `true` (e.g. `Some("た")`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub furigana: Option<String>,
    /// Romanized pronunciation for this segment.
    pub romaji: String,
    /// Whether this segment contains Kanji requiring ruby annotation.
    pub is_kanji: bool,
}

/// Annotated representation of a single lyric line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotatedLine {
    /// Zero-based line index matching [`crate::lyrics::LyricLine::index`].
    pub line_index: u32,
    /// Ordered ruby segments whose concatenated `surface` equals the original line text.
    pub segments: Vec<RubySegment>,
    /// Full human-readable Romanized lyric line with natural word spacing.
    pub full_romaji: String,
    /// Provenance of this annotation.
    #[serde(default)]
    pub source: AnnotationSource,
}

/// Optional LLM-supplied override correcting Ateji / artistic readings on a specific line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRubyOverride {
    /// Zero-based line index to refine.
    pub line_index: u32,
    /// Corrected ruby segments for this line.
    pub segments: Vec<RubySegment>,
}

/// User-authored Furigana / Romaji correction persisted in `userdata.db` (highest priority).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserAnnotationOverride {
    /// Associated [`crate::lyrics::LyricDocument`] ID.
    pub lyric_doc_id: String,
    /// Zero-based line index.
    pub line_index: u32,
    /// Corrected ruby segments whose concatenated `surface` equals the lyric line text.
    pub segments: Vec<RubySegment>,
    /// Optional explicit Romaji string; when `None`, Romaji is auto-computed from `segments`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_romaji: Option<String>,
}

/// Output of annotating an entire [`crate::lyrics::LyricDocument`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationResult {
    /// Content hash / ID of the associated [`crate::lyrics::LyricDocument`].
    pub lyric_doc_id: String,
    /// Overall annotation status.
    pub status: AnnotationStatus,
    /// Annotated lines (empty when `status != AnnotationStatus::Ready`).
    #[serde(default)]
    pub lines: Vec<AnnotatedLine>,
}
