//! Third-party translation and LLM explanation contracts.

use serde::{Deserialize, Serialize};

use crate::ja::LineRubyOverride;
use crate::media::TrackIdentity;

/// Configuration for a translation backend (BYOK; credentials injected in-memory by the shell).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "camelCase")]
pub enum TranslatorConfig {
    /// Whole-song contextual batch translation powered by a configured [`LlmProfile`].
    #[serde(rename_all = "camelCase")]
    LlmBatch {
        /// Profile ID referencing an entry in `CoreConfig.llm_profiles`.
        llm_profile_id: String,
        /// Also ask the LLM to flag/correct Japanese Ateji (当て字) readings in the same call.
        #[serde(default)]
        include_ruby_refinement: bool,
    },
    /// Microsoft Azure AI Translator.
    #[serde(rename_all = "camelCase")]
    Azure {
        /// Azure subscription key.
        api_key: String,
        /// Azure resource region (e.g. `"eastasia"`).
        region: String,
        /// Optional custom endpoint URL.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
    },
    /// Google Cloud Translation API.
    #[serde(rename_all = "camelCase")]
    Google {
        /// Google Cloud API key.
        api_key: String,
    },
    /// DeepL API.
    #[serde(rename_all = "camelCase")]
    DeepL {
        /// DeepL API auth key.
        api_key: String,
        /// Optional custom endpoint (free vs pro endpoint).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
    },
    /// Custom HTTP JSON translator endpoint for user extensibility.
    #[serde(rename_all = "camelCase")]
    CustomHttp {
        /// Display/cache identifier for this provider.
        provider_id: String,
        /// Target HTTP endpoint URL.
        endpoint: String,
        /// Optional bearer token or API key.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        api_key: Option<String>,
    },
}

/// Minimal indexed lyric line sent in batch translation requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedText {
    /// Zero-based line index matching [`crate::lyrics::LyricLine::index`].
    pub index: u32,
    /// Source line text.
    pub text: String,
}

/// Batch translation request for an entire song (preserves lyrical context).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslateRequest {
    /// Content ID of the associated [`crate::lyrics::LyricDocument`].
    pub lyric_doc_id: String,
    /// Track metadata giving the translator stylistic/contextual hints.
    pub track: TrackIdentity,
    /// Ordered lines to translate.
    pub lines: Vec<IndexedText>,
    /// Optional source language hint (e.g. `"ja"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_lang: Option<String>,
    /// Target language code (e.g. `"zh-CN"`).
    pub target_lang: String,
}

/// Single translated lyric line aligned by index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedLine {
    /// Zero-based line index.
    pub line_index: u32,
    /// Translated text.
    pub text: String,
}

/// Complete batch translation response persisted in `cache.db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResult {
    /// Associated [`crate::lyrics::LyricDocument`] ID.
    pub lyric_doc_id: String,
    /// Provider identifier used to produce this translation.
    pub provider_id: String,
    /// Target language code.
    pub target_lang: String,
    /// Line-aligned translations.
    pub lines: Vec<TranslatedLine>,
    /// Optional Ateji reading refinements returned alongside an LLM batch translation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruby_overrides: Option<Vec<LineRubyOverride>>,
}

/// Supported LLM wire protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LlmKind {
    /// OpenAI Chat Completions compatible API (ChatGPT, DeepSeek, OpenRouter, Ollama, Gemini OpenAI endpoint, etc.).
    OpenAiCompatible,
    /// Native Google Gemini API (`generateContent` / `streamGenerateContent`).
    GeminiNative,
    /// Anthropic Messages API.
    Anthropic,
}

/// User-configured LLM endpoint profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProfile {
    /// Unique user/profile identifier (e.g. `"deepseek-chat"`, `"gemini-flash"`).
    pub id: String,
    /// Human-readable display name.
    pub display_name: String,
    /// Wire protocol adapter to use.
    pub kind: LlmKind,
    /// Base API URL (e.g. `"https://api.deepseek.com/v1"`).
    pub base_url: String,
    /// API key injected in memory from OS secure storage.
    pub api_key: String,
    /// Model identifier (e.g. `"gemini-2.5-flash"`, `"deepseek-chat"`, `"gpt-4.1-mini"`).
    pub model: String,
    /// Sampling temperature (`0.0..=2.0`).
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    /// Optional maximum output tokens cap to control cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

/// Request to explain grammar, vocabulary, and nuance of a selected lyric line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainLineRequest {
    /// Caller-generated request ID used to correlate streaming chunks and completion events.
    pub request_id: String,
    /// Associated [`crate::lyrics::LyricDocument`] ID.
    pub lyric_doc_id: String,
    /// Track metadata for thematic context.
    pub track: TrackIdentity,
    /// Zero-based index of the target lyric line.
    pub target_line_index: u32,
    /// Exact text of the selected lyric line.
    pub target_line: String,
    /// Preceding 2–3 lines for grammatical context (Japanese lyrics often omit subjects across lines).
    #[serde(default)]
    pub prev_lines: Vec<String>,
    /// Following 2–3 lines for grammatical context.
    #[serde(default)]
    pub next_lines: Vec<String>,
    /// Explanation output language (e.g. `"zh-CN"`).
    pub target_lang: String,
    /// Optional explicit LLM profile ID (falls back to `CoreConfig.default_llm_profile_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm_profile_id: Option<String>,
    /// Whether to emit incremental `CoreEvent::ExplainStreamChunk` events.
    #[serde(default = "default_true")]
    pub stream: bool,
}

/// Vocabulary entry inside a [`LineExplanation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabItem {
    /// Surface form as it appears in the lyric line.
    pub surface: String,
    /// Dictionary/base form (e.g. `"食べる"`).
    pub base_form: String,
    /// Hiragana reading.
    pub reading: String,
    /// Part of speech (e.g. `"動詞"`, `"助詞"`).
    pub part_of_speech: String,
    /// Contextual meaning in `target_lang`.
    pub meaning: String,
}

/// Grammar point entry inside a [`LineExplanation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrammarPoint {
    /// Pattern or colloquial contraction (e.g. `"〜てしまう → 〜ちゃう"`).
    pub pattern: String,
    /// Explanation in `target_lang`.
    pub explanation: String,
    /// Optional JLPT level tag (e.g. `"N3"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jlpt_level: Option<String>,
}

/// Structured LLM breakdown of a lyric line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineExplanation {
    /// Correlating request ID.
    pub request_id: String,
    /// Associated [`crate::lyrics::LyricDocument`] ID.
    pub lyric_doc_id: String,
    /// Zero-based line index.
    pub target_line_index: u32,
    /// Literal translation preserving original structure.
    pub literal_translation: String,
    /// Natural/poetic idiomatic translation.
    pub idiomatic_translation: String,
    /// Key vocabulary breakdown.
    #[serde(default)]
    pub vocabulary: Vec<VocabItem>,
    /// Key grammar structures and lyrical contractions.
    #[serde(default)]
    pub grammar_points: Vec<GrammarPoint>,
    /// Optional cultural, poetic, or double-meaning note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cultural_note: Option<String>,
    /// Full Markdown representation for direct rendering or streaming fallback.
    pub raw_markdown: String,
}

/// Connectivity probe result returned after sending a lightweight hello request to an LLM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmConnectivityResult {
    /// Round-trip latency in milliseconds.
    pub latency_ms: u64,
    /// Model identifier tested by the probe.
    pub model: String,
    /// Short trimmed reply preview returned by the model.
    pub reply_preview: String,
}

fn default_temperature() -> f32 {
    0.3
}

fn default_true() -> bool {
    true
}
