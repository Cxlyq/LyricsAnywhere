//! Pure protocol-only LLM transport adapters (OpenAI-compatible, Gemini Native, Anthropic).
//!
//! These adapters deliberately contain ZERO domain prompts or lyrics business logic:
//! callers (`LyricExplainer`, `LlmBatchTranslator`, `AtejiRefiner`) own their own prompts
//! and pass [`LlmCompletionRequest`] through [`LlmProvider`].

use std::sync::Arc;

use async_trait::async_trait;
use lyrics_types::{CoreError, CoreResult, ErrorCode, LlmKind, LlmProfile};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::llm::sse::consume_sse_data;
use crate::net::NetClient;

/// Domain-agnostic text completion request dispatched to any [`LlmProvider`].
#[derive(Debug, Clone)]
pub struct LlmCompletionRequest {
    /// System-level instruction prompt.
    pub system_prompt: String,
    /// User-level input prompt.
    pub user_prompt: String,
    /// Hints the provider to enforce JSON output format when supported.
    pub json_mode: bool,
}

/// Callback invoked incrementally as streaming text deltas arrive from an LLM.
pub type StreamChunkCallback = Box<dyn Fn(String) + Send + Sync>;

/// Pure protocol abstraction implemented by each supported LLM wire API.
#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Returns the profile ID configured by the user.
    fn profile_id(&self) -> &str;

    /// Returns the model identifier configured on this profile.
    fn model(&self) -> &str;

    /// Executes a non-streaming completion and returns the assembled text response.
    async fn complete_text(
        &self,
        req: &LlmCompletionRequest,
        cancel: &CancellationToken,
    ) -> CoreResult<String>;

    /// Executes a streaming completion, invoking `on_chunk` on every incremental delta
    /// and returning the full concatenated output once finished.
    async fn stream_text(
        &self,
        req: &LlmCompletionRequest,
        on_chunk: StreamChunkCallback,
        cancel: &CancellationToken,
    ) -> CoreResult<String>;
}

/// Instantiates the concrete [`LlmProvider`] matching `profile.kind`.
pub fn build_llm_provider(profile: LlmProfile, net: NetClient) -> CoreResult<Arc<dyn LlmProvider>> {
    validate_llm_profile(&profile)?;
    match profile.kind {
        LlmKind::OpenAiCompatible => Ok(Arc::new(OpenAiCompatibleProvider { profile, net })),
        LlmKind::GeminiNative => Ok(Arc::new(GeminiNativeProvider { profile, net })),
        LlmKind::Anthropic => Ok(Arc::new(AnthropicProvider { profile, net })),
    }
}

fn validate_llm_profile(profile: &LlmProfile) -> CoreResult<()> {
    if profile.id.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "LLM profile id must not be empty",
        ));
    }
    if profile.base_url.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "LLM profile base_url must not be empty",
        ));
    }
    if profile.model.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "LLM profile model must not be empty",
        ));
    }
    // Note: OpenAI-compatible local servers (e.g. Ollama) may legitimately omit `api_key`.
    if profile.kind != LlmKind::OpenAiCompatible && profile.api_key.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::Unauthorized,
            format!("LLM profile '{}' requires a non-empty api_key", profile.id),
        ));
    }
    Ok(())
}

/// Adapter for OpenAI Chat Completions compatible APIs (ChatGPT, DeepSeek, OpenRouter, Ollama, etc.).
pub struct OpenAiCompatibleProvider {
    profile: LlmProfile,
    net: NetClient,
}

impl OpenAiCompatibleProvider {
    fn endpoint_url(&self) -> String {
        let base = self.profile.base_url.trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        }
    }

    fn build_payload(&self, req: &LlmCompletionRequest, stream: bool) -> Value {
        let mut body = json!({
            "model": self.profile.model,
            "temperature": self.profile.temperature,
            "stream": stream,
            "messages": [
                { "role": "system", "content": req.system_prompt },
                { "role": "user", "content": req.user_prompt }
            ]
        });

        if let Some(max_tokens) = self.profile.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if req.json_mode {
            body["response_format"] = json!({ "type": "json_object" });
        }
        body
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn profile_id(&self) -> &str {
        &self.profile.id
    }

    fn model(&self) -> &str {
        &self.profile.model
    }

    async fn complete_text(
        &self,
        req: &LlmCompletionRequest,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url();
        let payload = serialize_body(&self.build_payload(req, false))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .execute_with_retry(cancel, |client| {
                let mut builder = client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(payload.clone());
                if !api_key.trim().is_empty() {
                    builder = builder.bearer_auth(api_key.trim());
                }
                builder
            })
            .await?;

        let value = parse_response_json(resp, cancel).await?;
        if req.json_mode
            && value
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str)
                == Some("length")
        {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "OpenAI-compatible response was truncated by max_tokens limit (finish_reason=length)",
            )
            .with_detail("finish_reason=length (max_tokens limit reached)"));
        }
        let text = value
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "OpenAI-compatible response missing choices[0].message.content",
                )
            })?;
        Ok(text.to_string())
    }

    async fn stream_text(
        &self,
        req: &LlmCompletionRequest,
        on_chunk: StreamChunkCallback,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url();
        let payload = serialize_body(&self.build_payload(req, true))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .open_stream(cancel, |client| {
                let mut builder = client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .header(reqwest::header::ACCEPT, "text/event-stream")
                    .body(payload.clone());
                if !api_key.trim().is_empty() {
                    builder = builder.bearer_auth(api_key.trim());
                }
                builder
            })
            .await?;

        let mut full = String::new();
        let mut truncated_by_limit = false;
        consume_sse_data(resp, cancel, |data| {
            let parsed: Value = serde_json::from_str(data).map_err(|err| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "Malformed JSON chunk inside OpenAI-compatible SSE stream",
                )
                .with_detail(err.to_string())
            })?;
            if parsed
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str)
                == Some("length")
            {
                truncated_by_limit = true;
            }
            if let Some(delta) = parsed
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
            {
                if !delta.is_empty() {
                    full.push_str(delta);
                    on_chunk(delta.to_string());
                }
            }
            Ok(())
        })
        .await?;

        if req.json_mode && truncated_by_limit {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "OpenAI-compatible stream was truncated by max_tokens limit (finish_reason=length)",
            )
            .with_detail("finish_reason=length (max_tokens limit reached)"));
        }

        Ok(full)
    }
}

/// Adapter for Google Gemini Native REST API (`generateContent` / `streamGenerateContent`).
pub struct GeminiNativeProvider {
    profile: LlmProfile,
    net: NetClient,
}

impl GeminiNativeProvider {
    fn endpoint_url(&self, stream: bool) -> String {
        let base = self.profile.base_url.trim_end_matches('/');
        let model = self.profile.model.trim().trim_start_matches("models/");
        let prefix = if base.ends_with("/v1beta") || base.ends_with("/v1") {
            base.to_string()
        } else {
            format!("{base}/v1beta")
        };

        if stream {
            format!("{prefix}/models/{model}:streamGenerateContent?alt=sse")
        } else {
            format!("{prefix}/models/{model}:generateContent")
        }
    }

    fn build_payload(&self, req: &LlmCompletionRequest) -> Value {
        let mut gen_cfg = json!({
            "temperature": self.profile.temperature
        });
        if let Some(max_tokens) = self.profile.max_tokens {
            gen_cfg["maxOutputTokens"] = json!(max_tokens);
        }
        if req.json_mode {
            gen_cfg["responseMimeType"] = json!("application/json");
        }

        json!({
            "systemInstruction": {
                "parts": [{ "text": req.system_prompt }]
            },
            "contents": [{
                "role": "user",
                "parts": [{ "text": req.user_prompt }]
            }],
            "generationConfig": gen_cfg
        })
    }
}

#[async_trait]
impl LlmProvider for GeminiNativeProvider {
    fn profile_id(&self) -> &str {
        &self.profile.id
    }

    fn model(&self) -> &str {
        &self.profile.model
    }

    async fn complete_text(
        &self,
        req: &LlmCompletionRequest,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url(false);
        let payload = serialize_body(&self.build_payload(req))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .execute_with_retry(cancel, |client| {
                client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .header("x-goog-api-key", api_key.trim())
                    .body(payload.clone())
            })
            .await?;

        let value = parse_response_json(resp, cancel).await?;
        if req.json_mode
            && value
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str)
                == Some("MAX_TOKENS")
        {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "Gemini response was truncated by maxOutputTokens limit (finishReason=MAX_TOKENS)",
            )
            .with_detail("finishReason=MAX_TOKENS (maxOutputTokens limit reached)"));
        }
        extract_gemini_text(&value).ok_or_else(|| {
            CoreError::new(
                ErrorCode::ProviderError,
                "Gemini response missing candidates[0].content.parts text",
            )
        })
    }

    async fn stream_text(
        &self,
        req: &LlmCompletionRequest,
        on_chunk: StreamChunkCallback,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url(true);
        let payload = serialize_body(&self.build_payload(req))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .open_stream(cancel, |client| {
                client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .header(reqwest::header::ACCEPT, "text/event-stream")
                    .header("x-goog-api-key", api_key.trim())
                    .body(payload.clone())
            })
            .await?;

        let mut full = String::new();
        let mut truncated_by_limit = false;
        consume_sse_data(resp, cancel, |data| {
            let parsed: Value = serde_json::from_str(data).map_err(|err| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "Malformed JSON chunk inside Gemini SSE stream",
                )
                .with_detail(err.to_string())
            })?;
            if parsed
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str)
                == Some("MAX_TOKENS")
            {
                truncated_by_limit = true;
            }
            if let Some(delta) = extract_gemini_text(&parsed) {
                if !delta.is_empty() {
                    full.push_str(&delta);
                    on_chunk(delta);
                }
            }
            Ok(())
        })
        .await?;

        if req.json_mode && truncated_by_limit {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "Gemini stream was truncated by maxOutputTokens limit (finishReason=MAX_TOKENS)",
            )
            .with_detail("finishReason=MAX_TOKENS (maxOutputTokens limit reached)"));
        }

        Ok(full)
    }
}

fn extract_gemini_text(value: &Value) -> Option<String> {
    let parts = value.pointer("/candidates/0/content/parts")?.as_array()?;
    let mut combined = String::new();
    for part in parts {
        // Gemini 2.5+ thinking models emit internal thought chunks marked `"thought": true`.
        // Skip them so reasoning prose never contaminates structured JSON responses.
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            combined.push_str(text);
        }
    }
    if combined.is_empty() {
        None
    } else {
        Some(combined)
    }
}

/// Adapter for Anthropic Messages API (`/v1/messages`).
pub struct AnthropicProvider {
    profile: LlmProfile,
    net: NetClient,
}

impl AnthropicProvider {
    fn endpoint_url(&self) -> String {
        let base = self.profile.base_url.trim_end_matches('/');
        if base.ends_with("/messages") {
            base.to_string()
        } else if base.ends_with("/v1") {
            format!("{base}/messages")
        } else {
            format!("{base}/v1/messages")
        }
    }

    fn build_payload(&self, req: &LlmCompletionRequest, stream: bool) -> Value {
        json!({
            "model": self.profile.model,
            "max_tokens": self.profile.max_tokens.unwrap_or(4096),
            "temperature": self.profile.temperature,
            "stream": stream,
            "system": req.system_prompt,
            "messages": [
                { "role": "user", "content": req.user_prompt }
            ]
        })
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn profile_id(&self) -> &str {
        &self.profile.id
    }

    fn model(&self) -> &str {
        &self.profile.model
    }

    async fn complete_text(
        &self,
        req: &LlmCompletionRequest,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url();
        let payload = serialize_body(&self.build_payload(req, false))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .execute_with_retry(cancel, |client| {
                client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .header("x-api-key", api_key.trim())
                    .header("anthropic-version", "2023-06-01")
                    .body(payload.clone())
            })
            .await?;

        let value = parse_response_json(resp, cancel).await?;
        if req.json_mode && value.get("stop_reason").and_then(Value::as_str) == Some("max_tokens") {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "Anthropic response was truncated by max_tokens limit (stop_reason=max_tokens)",
            )
            .with_detail("stop_reason=max_tokens (max_tokens limit reached)"));
        }
        let blocks = value
            .get("content")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "Anthropic response missing content array",
                )
            })?;

        let mut text = String::new();
        for block in blocks {
            if block.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
        }
        Ok(text)
    }

    async fn stream_text(
        &self,
        req: &LlmCompletionRequest,
        on_chunk: StreamChunkCallback,
        cancel: &CancellationToken,
    ) -> CoreResult<String> {
        let url = self.endpoint_url();
        let payload = serialize_body(&self.build_payload(req, true))?;
        let api_key = self.profile.api_key.clone();

        let resp = self
            .net
            .open_stream(cancel, |client| {
                client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .header(reqwest::header::ACCEPT, "text/event-stream")
                    .header("x-api-key", api_key.trim())
                    .header("anthropic-version", "2023-06-01")
                    .body(payload.clone())
            })
            .await?;

        let mut full = String::new();
        let mut truncated_by_limit = false;
        consume_sse_data(resp, cancel, |data| {
            let parsed: Value = serde_json::from_str(data).map_err(|err| {
                CoreError::new(
                    ErrorCode::ProviderError,
                    "Malformed JSON chunk inside Anthropic SSE stream",
                )
                .with_detail(err.to_string())
            })?;
            if parsed.get("type").and_then(Value::as_str) == Some("message_delta")
                && parsed.pointer("/delta/stop_reason").and_then(Value::as_str)
                    == Some("max_tokens")
            {
                truncated_by_limit = true;
            }
            if parsed.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                if let Some(delta) = parsed.pointer("/delta/text").and_then(Value::as_str) {
                    if !delta.is_empty() {
                        full.push_str(delta);
                        on_chunk(delta.to_string());
                    }
                }
            }
            Ok(())
        })
        .await?;

        if req.json_mode && truncated_by_limit {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "Anthropic stream was truncated by max_tokens limit (stop_reason=max_tokens)",
            )
            .with_detail("stop_reason=max_tokens (max_tokens limit reached)"));
        }

        Ok(full)
    }
}

fn serialize_body(value: &Value) -> CoreResult<Vec<u8>> {
    serde_json::to_vec(value).map_err(|err| {
        CoreError::new(
            ErrorCode::InvalidConfig,
            "Failed to serialize outbound LLM JSON payload",
        )
        .with_detail(err.to_string())
    })
}

async fn parse_response_json(
    resp: reqwest::Response,
    cancel: &CancellationToken,
) -> CoreResult<Value> {
    let text = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            return Err(CoreError::new(ErrorCode::Cancelled, "LLM response read cancelled"));
        }
        res = resp.text() => {
            res.map_err(|err| {
                CoreError::retryable(ErrorCode::NetworkError, "Failed to read LLM response body")
                    .with_detail(err.to_string())
            })?
        }
    };

    serde_json::from_str(&text).map_err(|err| {
        CoreError::new(
            ErrorCode::ProviderError,
            "Failed to decode LLM JSON response",
        )
        .with_detail(err.to_string())
    })
}
