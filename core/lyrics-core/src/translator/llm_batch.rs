//! Whole-song contextual LLM batch translator and standalone Japanese Ateji refiner.
//!
//! Owns its own prompts, line-index alignment verification, and JSON fallback handling,
//! delegating raw HTTP/protocol transport exclusively to [`crate::llm::LlmProvider`].

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LineRubyOverride, LyricDocument, TranslateRequest,
    TranslatedLine, TranslationResult,
};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::ja_annotator::contains_kanji;
use crate::llm::explainer::extract_json_payload;
use crate::llm::{LlmCompletionRequest, LlmProvider};
use crate::translator::provider::TranslationProvider;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBatchTranslationResponse {
    #[serde(default)]
    lines: Vec<TranslatedLine>,
    #[serde(default)]
    ruby_overrides: Option<Vec<LineRubyOverride>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAtejiResponse {
    #[serde(default)]
    ruby_overrides: Vec<LineRubyOverride>,
}

/// Whole-song contextual translator powered by any configured [`LlmProvider`].
pub struct LlmBatchTranslator {
    provider_id: String,
    llm: Arc<dyn LlmProvider>,
}

impl LlmBatchTranslator {
    /// Wraps an [`LlmProvider`] into a contextual whole-song [`LlmBatchTranslator`].
    pub fn new(llm: Arc<dyn LlmProvider>) -> Self {
        let provider_id = format!("llm-batch:{}", llm.profile_id());
        Self { provider_id, llm }
    }
}

#[async_trait]
impl TranslationProvider for LlmBatchTranslator {
    fn id(&self) -> &str {
        &self.provider_id
    }

    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        if req.lines.is_empty() {
            return Ok(TranslationResult {
                lyric_doc_id: req.lyric_doc_id.clone(),
                provider_id: self.provider_id.clone(),
                target_lang: req.target_lang.clone(),
                lines: Vec::new(),
                ruby_overrides: None,
            });
        }

        let llm_req = build_batch_translation_prompt(req, include_ruby_refinement);
        let raw_output = self.llm.complete_text(&llm_req, cancel).await?;
        let candidate_json = extract_json_payload(&raw_output);

        let parsed: RawBatchTranslationResponse =
            serde_json::from_str(candidate_json).map_err(|err| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "LLM batch translation returned invalid JSON payload",
                )
                .with_detail(err.to_string())
            })?;

        // Validate and align output lines strictly against requested line indices.
        let by_index: HashMap<u32, String> = parsed
            .lines
            .into_iter()
            .map(|l| (l.line_index, l.text))
            .collect();

        let aligned_lines: Vec<TranslatedLine> = req
            .lines
            .iter()
            .map(|src| TranslatedLine {
                line_index: src.index,
                text: by_index.get(&src.index).cloned().unwrap_or_default(),
            })
            .collect();

        let ruby_overrides = if include_ruby_refinement {
            parsed.ruby_overrides.filter(|v| !v.is_empty())
        } else {
            None
        };

        Ok(TranslationResult {
            lyric_doc_id: req.lyric_doc_id.clone(),
            provider_id: self.provider_id.clone(),
            target_lang: req.target_lang.clone(),
            lines: aligned_lines,
            ruby_overrides,
        })
    }
}

/// Lightweight standalone Ateji (artistic Kanji reading) refinement pass for users who use
/// traditional MT (Azure/Google/DeepL) or no translator while enabling `enable_llm_refinement`.
///
/// Sends ONLY lines containing Kanji characters to minimize token cost.
pub async fn refine_ateji_with_llm(
    llm: &dyn LlmProvider,
    doc: &LyricDocument,
    cancel: &CancellationToken,
) -> CoreResult<Vec<LineRubyOverride>> {
    let kanji_lines: Vec<serde_json::Value> = doc
        .lines
        .iter()
        .filter(|l| contains_kanji(&l.text))
        .map(|l| serde_json::json!({ "lineIndex": l.index, "text": l.text }))
        .collect();

    if kanji_lines.is_empty() {
        return Ok(Vec::new());
    }

    let system_prompt = "You are an expert Japanese lyricist and phonetics specialist. \
        Inspect the provided Japanese lyric lines and identify ONLY lines that contain non-standard \
        artistic readings (Ateji) or context-dependent Kanji pronunciations in this song. \
        Return ONLY a JSON object: \
        {\"rubyOverrides\": [{\"lineIndex\": number, \"segments\": [{\"surface\": string, \"furigana\": string | null, \"romaji\": \"\", \"isKanji\": boolean}]}]}. \
        CRITICAL: For every overridden line, concatenating all `surface` strings MUST equal the exact original `text` character-for-character. \
        If no lines require Ateji correction, return {\"rubyOverrides\": []}.";

    let user_prompt = serde_json::to_string(&kanji_lines).map_err(|err| {
        CoreError::new(
            ErrorCode::InvalidConfig,
            "Failed to serialize Kanji lines for Ateji refinement",
        )
        .with_detail(err.to_string())
    })?;

    let llm_req = LlmCompletionRequest {
        system_prompt: system_prompt.to_string(),
        user_prompt,
        json_mode: true,
    };

    let raw_output = llm.complete_text(&llm_req, cancel).await?;
    let candidate_json = extract_json_payload(&raw_output);
    let parsed: RawAtejiResponse = serde_json::from_str(candidate_json).map_err(|err| {
        CoreError::new(
            ErrorCode::ProviderError,
            "LLM Ateji refinement returned invalid JSON payload",
        )
        .with_detail(err.to_string())
    })?;

    Ok(parsed.ruby_overrides)
}

fn build_batch_translation_prompt(
    req: &TranslateRequest,
    include_ruby_refinement: bool,
) -> LlmCompletionRequest {
    let ruby_instruction = if include_ruby_refinement {
        " Additionally, if the song contains Japanese lyrics with non-standard artistic readings \
         (Ateji) or ambiguous Kanji readings, include an optional \"rubyOverrides\" array containing \
         ONLY the lines needing correction: \
         [{\"lineIndex\": number, \"segments\": [{\"surface\": string, \"furigana\": string | null, \"romaji\": \"\", \"isKanji\": boolean}]}]. \
         CRITICAL: Concatenating all `surface` values in a line override MUST strictly equal the exact original line text."
    } else {
        ""
    };

    let system_prompt = format!(
        "You are an expert song lyric translator. Translate the entire song cohesively into {target_lang}, \
         preserving lyrical tone, omitted Japanese subjects, and poetic continuity across lines. \
         Return ONLY a JSON object with exact schema:\n\
         {{\"lines\": [{{\"lineIndex\": number, \"text\": string}}]}}.{ruby_instruction}",
        target_lang = req.target_lang
    );

    let input_payload = serde_json::json!({
        "song": {
            "title": req.track.title,
            "artist": req.track.artist,
            "sourceLang": req.source_lang,
        },
        "lines": req.lines,
    });

    let user_prompt = input_payload.to_string();

    LlmCompletionRequest {
        system_prompt,
        user_prompt,
        json_mode: true,
    }
}
