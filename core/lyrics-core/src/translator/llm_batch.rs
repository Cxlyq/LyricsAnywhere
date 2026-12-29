//! Whole-song contextual LLM batch translator and standalone Japanese Ateji refiner.
//!
//! Owns its own prompts, line-index alignment verification, chunking for long songs,
//! and JSON fallback handling, delegating raw HTTP/protocol transport exclusively to
//! [`crate::llm::LlmProvider`].

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use lyrics_types::{
    CoreError, CoreResult, ErrorCode, IndexedText, LineRubyOverride, LyricDocument,
    TranslateRequest, TranslatedLine, TranslationResult,
};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use crate::ja_annotator::contains_kanji;
use crate::llm::explainer::extract_json_payload;
use crate::llm::{LlmCompletionRequest, LlmProvider};
use crate::translator::provider::TranslationProvider;

/// Maximum number of lyric lines translated in a single LLM request.
///
/// Keeping batches bounded prevents long songs (60–120+ lines) from exhausting model output
/// token budgets (especially on thinking models) while still preserving multi-verse context.
const MAX_LINES_PER_BATCH: usize = 45;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTranslatedLine {
    #[serde(alias = "index", alias = "line_index")]
    line_index: u32,
    #[serde(alias = "translation")]
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBatchTranslationResponse {
    #[serde(default)]
    lines: Vec<RawTranslatedLine>,
    #[serde(default, alias = "ruby_overrides")]
    ruby_overrides: Option<Vec<LineRubyOverride>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAtejiResponse {
    #[serde(default, alias = "ruby_overrides")]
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

    async fn translate_chunk(
        &self,
        req: &TranslateRequest,
        chunk: &[IndexedText],
        context_prev: &[String],
        include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<(HashMap<u32, String>, Vec<LineRubyOverride>)> {
        let llm_req =
            build_batch_translation_prompt(req, chunk, context_prev, include_ruby_refinement);

        // Use SSE streaming instead of unary `complete_text` so long whole-song generations
        // (especially on thinking models) are not killed by the 30 s unary HTTP total timeout.
        let raw_output = match self
            .llm
            .stream_text(&llm_req, Box::new(|_| {}), cancel)
            .await
        {
            Ok(out) => out,
            Err(err) if include_ruby_refinement && is_token_truncation_error(&err) => {
                // Retry pure translation without Ateji overrides if output hit token limits.
                let fallback_req = build_batch_translation_prompt(req, chunk, context_prev, false);
                self.llm
                    .stream_text(&fallback_req, Box::new(|_| {}), cancel)
                    .await?
            }
            Err(err) => return Err(err),
        };

        let candidate_json = extract_json_payload(&raw_output);
        let parsed: RawBatchTranslationResponse =
            serde_json::from_str(candidate_json).map_err(|err| {
                CoreError::retryable(
                    ErrorCode::ProviderError,
                    "LLM batch translation returned invalid JSON payload",
                )
                .with_detail(err.to_string())
            })?;

        let by_index: HashMap<u32, String> = parsed
            .lines
            .into_iter()
            .map(|l| (l.line_index, l.text))
            .collect();

        let overrides = if include_ruby_refinement {
            parsed.ruby_overrides.unwrap_or_default()
        } else {
            Vec::new()
        };

        Ok((by_index, overrides))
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

        let mut merged_lines: HashMap<u32, String> = HashMap::with_capacity(req.lines.len());
        let mut merged_overrides: Vec<LineRubyOverride> = Vec::new();

        for (chunk_idx, chunk) in req.lines.chunks(MAX_LINES_PER_BATCH).enumerate() {
            if cancel.is_cancelled() {
                return Err(CoreError::new(
                    ErrorCode::Cancelled,
                    "LLM batch translation cancelled",
                ));
            }

            let start_offset = chunk_idx * MAX_LINES_PER_BATCH;
            let context_prev: Vec<String> = if start_offset == 0 {
                Vec::new()
            } else {
                let ctx_start = start_offset.saturating_sub(2);
                req.lines[ctx_start..start_offset]
                    .iter()
                    .map(|l| l.text.clone())
                    .collect()
            };

            let (chunk_map, chunk_overrides) = self
                .translate_chunk(req, chunk, &context_prev, include_ruby_refinement, cancel)
                .await?;

            merged_lines.extend(chunk_map);
            merged_overrides.extend(chunk_overrides);
        }

        let aligned_lines: Vec<TranslatedLine> = req
            .lines
            .iter()
            .map(|src| TranslatedLine {
                line_index: src.index,
                text: merged_lines.get(&src.index).cloned().unwrap_or_default(),
            })
            .collect();

        let has_non_empty_source = req.lines.iter().any(|l| !l.text.trim().is_empty());
        let has_non_empty_translation = aligned_lines.iter().any(|l| !l.text.trim().is_empty());
        if has_non_empty_source && !has_non_empty_translation {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "LLM batch translation returned no matched translated lines",
            ));
        }

        let ruby_overrides = if include_ruby_refinement && !merged_overrides.is_empty() {
            Some(merged_overrides)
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

    let raw_output = llm.stream_text(&llm_req, Box::new(|_| {}), cancel).await?;
    let candidate_json = extract_json_payload(&raw_output);
    let parsed: RawAtejiResponse = serde_json::from_str(candidate_json).map_err(|err| {
        CoreError::retryable(
            ErrorCode::ProviderError,
            "LLM Ateji refinement returned invalid JSON payload",
        )
        .with_detail(err.to_string())
    })?;

    Ok(parsed.ruby_overrides)
}

fn is_token_truncation_error(err: &CoreError) -> bool {
    if err.code != ErrorCode::ProviderError {
        return false;
    }
    let hay = format!("{} {}", err.message, err.detail.as_deref().unwrap_or(""));
    hay.contains("MAX_TOKENS")
        || hay.contains("max_tokens")
        || hay.contains("maxOutputTokens")
        || hay.contains("finish_reason=length")
}

fn build_batch_translation_prompt(
    req: &TranslateRequest,
    chunk: &[IndexedText],
    context_prev: &[String],
    include_ruby_refinement: bool,
) -> LlmCompletionRequest {
    let ruby_instruction = if include_ruby_refinement {
        " Additionally, ONLY if a Japanese line genuinely uses rare artistic/non-standard Kanji \
         readings (Ateji), include a sparse \"rubyOverrides\" array for those specific lines ONLY \
         (omit \"rubyOverrides\" or return [] for standard dictionary readings): \
         [{\"lineIndex\": number, \"segments\": [{\"surface\": string, \"furigana\": string | null, \"romaji\": \"\", \"isKanji\": boolean}]}]. \
         CRITICAL: Concatenating all `surface` values in a line override MUST strictly equal the exact original line text."
    } else {
        ""
    };

    let system_prompt = format!(
        "You are an expert song lyric translator. Translate every entry in \"lines\" cohesively into {target_lang}, \
         preserving lyrical tone, omitted Japanese subjects, and poetic continuity across lines. \
         Do NOT translate \"contextPrevLines\"; use it only as preceding context. \
         Return ONLY a valid JSON object matching this exact schema:\n\
         {{\"lines\": [{{\"lineIndex\": number, \"text\": string}}]}}.{ruby_instruction}",
        target_lang = req.target_lang
    );

    let indexed_lines: Vec<serde_json::Value> = chunk
        .iter()
        .map(|l| serde_json::json!({ "lineIndex": l.index, "text": l.text }))
        .collect();

    let mut input_payload = serde_json::json!({
        "song": {
            "title": req.track.title,
            "artist": req.track.artist,
            "sourceLang": req.source_lang,
        },
        "lines": indexed_lines,
    });

    if !context_prev.is_empty() {
        input_payload["contextPrevLines"] = serde_json::json!(context_prev);
    }

    LlmCompletionRequest {
        system_prompt,
        user_prompt: input_payload.to_string(),
        json_mode: true,
    }
}
