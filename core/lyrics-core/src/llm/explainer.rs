//! On-demand contextual lyric line grammar & vocabulary explainer.
//!
//! Invoked strictly when the user selects a specific lyric line (`ExplainLineRequest`).
//! Owns its own prompt engineering, context hashing, `cache.db` persistence, streaming
//! event emission, and resilient JSON-with-Markdown-fallback parsing.

use std::sync::Arc;

use lyrics_types::{
    CoreError, CoreEvent, CoreResult, ErrorCode, ExplainLineRequest, GrammarPoint, LineExplanation,
    VocabItem,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::facade::CoreEventListener;
use crate::llm::provider::{LlmCompletionRequest, LlmProvider};
use crate::storage::StorageManager;

/// Prompt template version embedded in `cached_explanations` primary keys.
/// Bumped to `explain-v2` after removing redundant `rawMarkdown` from the LLM JSON schema
/// and hardening truncation detection so stale empty v1 cache rows are bypassed cleanly.
pub const EXPLAINER_PROMPT_VERSION: &str = "explain-v2";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawExplanationJson {
    #[serde(default)]
    literal_translation: String,
    #[serde(default)]
    idiomatic_translation: String,
    #[serde(default)]
    vocabulary: Vec<VocabItem>,
    #[serde(default)]
    grammar_points: Vec<GrammarPoint>,
    #[serde(default)]
    cultural_note: Option<String>,
    #[serde(default)]
    raw_markdown: Option<String>,
}

/// On-demand single-line lyric explanation service backed by any [`LlmProvider`] and `cache.db`.
pub struct LyricExplainer {
    storage: Arc<StorageManager>,
    listener: Arc<dyn CoreEventListener>,
}

impl LyricExplainer {
    /// Creates a new [`LyricExplainer`].
    pub fn new(storage: Arc<StorageManager>, listener: Arc<dyn CoreEventListener>) -> Self {
        Self { storage, listener }
    }

    /// Explains the selected lyric line using surrounding context, streaming incremental chunks
    /// when `req.stream == true` and caching completed explanations in `cache.db`.
    pub async fn explain_line(
        &self,
        req: &ExplainLineRequest,
        provider: &dyn LlmProvider,
        cancel: &CancellationToken,
    ) -> CoreResult<LineExplanation> {
        let context_hash = compute_explain_context_hash(req);

        // 1. Check disposable cache.db first (zero API spend on repeated lookups).
        if let Some(mut cached) = self.storage.cache().get_explanation(
            &req.lyric_doc_id,
            req.target_line_index,
            &context_hash,
            EXPLAINER_PROMPT_VERSION,
        )? {
            cached.request_id = req.request_id.clone();
            self.listener
                .on_event(CoreEvent::ExplainCompleted(cached.clone()));
            return Ok(cached);
        }

        // 2. Build contextual prompt (business logic stays inside explainer, not LlmProvider).
        let llm_req = build_explain_prompt(req);

        let raw_output = if req.stream {
            let listener = self.listener.clone();
            let request_id = req.request_id.clone();
            provider
                .stream_text(
                    &llm_req,
                    Box::new(move |delta_text| {
                        listener.on_event(CoreEvent::ExplainStreamChunk {
                            request_id: request_id.clone(),
                            delta_text,
                        });
                    }),
                    cancel,
                )
                .await?
        } else {
            provider.complete_text(&llm_req, cancel).await?
        };

        // 3. Parse structured JSON, rejecting truncated/corrupted JSON and falling back to
        //    Markdown only for intentional plain-prose responses from smaller local models.
        let (explanation, should_cache) = parse_explanation_output(req, &raw_output)?;

        // 4. Persist valid structured explanations into cache.db and emit ExplainCompleted.
        if should_cache {
            let _ = self.storage.cache().put_explanation(
                &context_hash,
                EXPLAINER_PROMPT_VERSION,
                &explanation,
            );
        }
        self.listener
            .on_event(CoreEvent::ExplainCompleted(explanation.clone()));

        Ok(explanation)
    }
}

/// Computes a deterministic cache key hash over the line text, surrounding context, and target language.
pub fn compute_explain_context_hash(req: &ExplainLineRequest) -> String {
    let mut hasher = Sha256::new();
    hasher.update(req.target_lang.trim().to_lowercase().as_bytes());
    hasher.update(b"\0");
    hasher.update(req.target_line.trim().as_bytes());
    hasher.update(b"\0prev:");
    for line in &req.prev_lines {
        hasher.update(line.trim().as_bytes());
        hasher.update(b"\n");
    }
    hasher.update(b"\0next:");
    for line in &req.next_lines {
        hasher.update(line.trim().as_bytes());
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn build_explain_prompt(req: &ExplainLineRequest) -> LlmCompletionRequest {
    let system_prompt = format!(
        "You are an expert Japanese language teacher and lyricist assistant. \
         Explain the target lyric line concisely and clearly in {target_lang}, accounting for \
         Japanese lyric conventions such as omitted subjects, poetic inversion, and colloquial \
         contractions. Return ONLY a single valid JSON object (no Markdown fences, no extra prose) \
         matching this exact camelCase schema:\n\
         {{\n\
           \"literalTranslation\": string,\n\
           \"idiomaticTranslation\": string,\n\
           \"vocabulary\": [{{\"surface\": string, \"baseForm\": string, \"reading\": string, \"partOfSpeech\": string, \"meaning\": string}}],\n\
           \"grammarPoints\": [{{\"pattern\": string, \"explanation\": string, \"jlptLevel\": string | null}}],\n\
           \"culturalNote\": string | null\n\
         }}",
        target_lang = req.target_lang
    );

    let prev_ctx = if req.prev_lines.is_empty() {
        "(none)".to_string()
    } else {
        req.prev_lines.join("\n")
    };
    let next_ctx = if req.next_lines.is_empty() {
        "(none)".to_string()
    } else {
        req.next_lines.join("\n")
    };

    let user_prompt = format!(
        "Song: {} - {}\n\
         Preceding context:\n{}\n\n\
         Target lyric line (index {}):\n{}\n\n\
         Following context:\n{}",
        req.track.artist,
        req.track.title,
        prev_ctx,
        req.target_line_index,
        req.target_line,
        next_ctx
    );

    LlmCompletionRequest {
        system_prompt,
        user_prompt,
        json_mode: true,
    }
}

/// Extracts JSON (stripping optional Markdown code fences) and builds a [`LineExplanation`].
///
/// Returns `(explanation, should_cache)`:
/// - Valid structured JSON -> `Ok((explanation, true))`.
/// - Truncated or malformed JSON (e.g. hit token cap or dropped mid-stream) -> `Err(ProviderError)`.
/// - Intentional plain-Markdown prose from smaller local models -> `Ok((fallback, false))`.
pub(crate) fn parse_explanation_output(
    req: &ExplainLineRequest,
    raw_output: &str,
) -> CoreResult<(LineExplanation, bool)> {
    let trimmed = raw_output.trim();
    if trimmed.is_empty() {
        return Err(CoreError::retryable(
            ErrorCode::ProviderError,
            "LLM returned an empty explanation response",
        ));
    }

    let candidate_json = extract_json_payload(trimmed);
    match serde_json::from_str::<RawExplanationJson>(candidate_json) {
        Ok(parsed) => {
            let has_structured = !parsed.literal_translation.trim().is_empty()
                || !parsed.idiomatic_translation.trim().is_empty()
                || !parsed.vocabulary.is_empty()
                || !parsed.grammar_points.is_empty();
            let raw_markdown = parsed
                .raw_markdown
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| render_fallback_markdown(&parsed));

            if !has_structured && raw_markdown.trim().is_empty() {
                return Err(CoreError::retryable(
                    ErrorCode::ProviderError,
                    "LLM returned an empty structured explanation",
                ));
            }

            Ok((
                LineExplanation {
                    request_id: req.request_id.clone(),
                    lyric_doc_id: req.lyric_doc_id.clone(),
                    target_line_index: req.target_line_index,
                    literal_translation: parsed.literal_translation.trim().to_string(),
                    idiomatic_translation: parsed.idiomatic_translation.trim().to_string(),
                    vocabulary: parsed.vocabulary,
                    grammar_points: parsed.grammar_points,
                    cultural_note: parsed
                        .cultural_note
                        .map(|n| n.trim().to_string())
                        .filter(|n| !n.is_empty()),
                    raw_markdown,
                },
                has_structured,
            ))
        }
        Err(parse_err) => {
            if looks_like_truncated_or_broken_json(trimmed) {
                return Err(CoreError::retryable(
                    ErrorCode::ProviderError,
                    "LLM response was truncated or returned malformed JSON before completion",
                )
                .with_detail(parse_err.to_string()));
            }

            // Graceful degradation for non-JSON Markdown responses from smaller local models.
            Ok((
                LineExplanation {
                    request_id: req.request_id.clone(),
                    lyric_doc_id: req.lyric_doc_id.clone(),
                    target_line_index: req.target_line_index,
                    literal_translation: String::new(),
                    idiomatic_translation: String::new(),
                    vocabulary: Vec::new(),
                    grammar_points: Vec::new(),
                    cultural_note: None,
                    raw_markdown: trimmed.to_string(),
                },
                false,
            ))
        }
    }
}

fn looks_like_truncated_or_broken_json(trimmed: &str) -> bool {
    trimmed.starts_with('{')
        || trimmed.starts_with("```json")
        || trimmed.starts_with("```JSON")
        || trimmed.contains("\"literalTranslation\"")
        || trimmed.contains("\"idiomaticTranslation\"")
        || trimmed.contains("\"grammarPoints\"")
}

/// Strips optional ```json ... ``` Markdown fences and isolates the outermost JSON object.
pub(crate) fn extract_json_payload(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let after_lang = after_open
            .find('\n')
            .map(|idx| &after_open[idx + 1..])
            .unwrap_or(after_open);
        if let Some(end_fence) = after_lang.rfind("```") {
            return after_lang[..end_fence].trim();
        }
    }

    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if start <= end {
            return &trimmed[start..=end];
        }
    }
    trimmed
}

fn render_fallback_markdown(parsed: &RawExplanationJson) -> String {
    let mut md = String::new();
    if !parsed.idiomatic_translation.is_empty() {
        md.push_str("**Translation:** ");
        md.push_str(&parsed.idiomatic_translation);
        md.push_str("\n\n");
    }
    if !parsed.literal_translation.is_empty() {
        md.push_str("**Literal:** ");
        md.push_str(&parsed.literal_translation);
        md.push_str("\n\n");
    }
    if !parsed.vocabulary.is_empty() {
        md.push_str("### Vocabulary\n");
        for v in &parsed.vocabulary {
            md.push_str(&format!(
                "- **{}** ({}, {}): {}\n",
                v.surface, v.reading, v.part_of_speech, v.meaning
            ));
        }
        md.push('\n');
    }
    if !parsed.grammar_points.is_empty() {
        md.push_str("### Grammar\n");
        for g in &parsed.grammar_points {
            md.push_str(&format!("- **{}**: {}\n", g.pattern, g.explanation));
        }
    }
    md.trim().to_string()
}
