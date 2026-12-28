//! Traditional third-party Machine Translation batch adapters (Azure, Google, DeepL, Custom HTTP).
//!
//! All outbound calls route strictly through [`NetClient`] to honor the global proxy configuration.

use std::sync::Arc;

use async_trait::async_trait;
use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LlmProfile, TranslateRequest, TranslatedLine,
    TranslationResult, TranslatorConfig,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::llm::build_llm_provider;
use crate::net::NetClient;
use crate::translator::llm_batch::LlmBatchTranslator;
use crate::translator::provider::TranslationProvider;

const DEFAULT_AZURE_ENDPOINT: &str = "https://api.cognitive.microsofttranslator.com";
const DEFAULT_GOOGLE_ENDPOINT: &str = "https://translation.googleapis.com";
const DEFAULT_DEEPL_PRO_ENDPOINT: &str = "https://api.deepl.com";
const DEFAULT_DEEPL_FREE_ENDPOINT: &str = "https://api-free.deepl.com";

/// Builds the concrete [`TranslationProvider`] matching `config`.
pub fn build_translator(
    config: &TranslatorConfig,
    llm_profiles: &[LlmProfile],
    net: NetClient,
) -> CoreResult<Arc<dyn TranslationProvider>> {
    match config {
        TranslatorConfig::LlmBatch { llm_profile_id, .. } => {
            let profile = llm_profiles
                .iter()
                .find(|p| p.id == *llm_profile_id)
                .cloned()
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::InvalidConfig,
                        format!(
                            "LlmBatch translator references unknown LLM profile '{llm_profile_id}'"
                        ),
                    )
                })?;
            let llm = build_llm_provider(profile, net)?;
            Ok(Arc::new(LlmBatchTranslator::new(llm)))
        }
        TranslatorConfig::Azure {
            api_key,
            region,
            endpoint,
        } => {
            if api_key.trim().is_empty() || region.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::Unauthorized,
                    "Azure Translator requires non-empty api_key and region",
                ));
            }
            Ok(Arc::new(AzureTranslator {
                api_key: api_key.clone(),
                region: region.clone(),
                endpoint: endpoint
                    .clone()
                    .unwrap_or_else(|| DEFAULT_AZURE_ENDPOINT.to_string()),
                net,
            }))
        }
        TranslatorConfig::Google { api_key } => {
            if api_key.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::Unauthorized,
                    "Google Cloud Translation requires a non-empty api_key",
                ));
            }
            Ok(Arc::new(GoogleTranslator {
                api_key: api_key.clone(),
                endpoint: DEFAULT_GOOGLE_ENDPOINT.to_string(),
                net,
            }))
        }
        TranslatorConfig::DeepL { api_key, endpoint } => {
            if api_key.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::Unauthorized,
                    "DeepL Translator requires a non-empty api_key",
                ));
            }
            let resolved_endpoint = endpoint.clone().unwrap_or_else(|| {
                if api_key.trim().ends_with(":fx") {
                    DEFAULT_DEEPL_FREE_ENDPOINT.to_string()
                } else {
                    DEFAULT_DEEPL_PRO_ENDPOINT.to_string()
                }
            });
            Ok(Arc::new(DeepLTranslator {
                api_key: api_key.clone(),
                endpoint: resolved_endpoint,
                net,
            }))
        }
        TranslatorConfig::CustomHttp {
            provider_id,
            endpoint,
            api_key,
        } => {
            if provider_id.trim().is_empty() || endpoint.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::InvalidConfig,
                    "CustomHttp translator requires non-empty provider_id and endpoint",
                ));
            }
            Ok(Arc::new(CustomHttpTranslator {
                provider_id: format!("custom:{}", provider_id.trim()),
                endpoint: endpoint.clone(),
                api_key: api_key.clone(),
                net,
            }))
        }
    }
}

/// Microsoft Azure AI Translator v3 batch adapter.
pub struct AzureTranslator {
    api_key: String,
    region: String,
    endpoint: String,
    net: NetClient,
}

#[async_trait]
impl TranslationProvider for AzureTranslator {
    fn id(&self) -> &str {
        "azure"
    }

    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        _include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        let base = self.endpoint.trim_end_matches('/');
        let mut url = Url::parse(&format!("{base}/translate")).map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                "Invalid Azure Translator endpoint",
            )
            .with_detail(err.to_string())
        })?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("api-version", "3.0");
            qp.append_pair("to", &req.target_lang);
            if let Some(src) = req.source_lang.as_deref().filter(|s| !s.is_empty()) {
                qp.append_pair("from", src);
            }
        }

        let mut translated = Vec::with_capacity(req.lines.len());
        // Azure Translator v3 supports up to 100 array elements per request.
        for chunk in req.lines.chunks(100) {
            let body: Vec<Value> = chunk
                .iter()
                .map(|line| serde_json::json!({ "Text": line.text }))
                .collect();
            let payload = serde_json::to_vec(&body).map_err(|err| {
                CoreError::new(ErrorCode::InvalidConfig, "Failed to encode Azure request")
                    .with_detail(err.to_string())
            })?;

            let url_str = url.to_string();
            let key = self.api_key.clone();
            let region = self.region.clone();
            let resp = self
                .net
                .execute_with_retry(cancel, |client| {
                    client
                        .post(&url_str)
                        .header(reqwest::header::CONTENT_TYPE, "application/json")
                        .header("Ocp-Apim-Subscription-Key", key.trim())
                        .header("Ocp-Apim-Subscription-Region", region.trim())
                        .body(payload.clone())
                })
                .await?;

            let items: Vec<Value> = read_json(resp, cancel).await?;
            for (src_line, item) in chunk.iter().zip(items) {
                let text = item
                    .pointer("/translations/0/text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                translated.push(TranslatedLine {
                    line_index: src_line.index,
                    text,
                });
            }
        }

        Ok(TranslationResult {
            lyric_doc_id: req.lyric_doc_id.clone(),
            provider_id: self.id().to_string(),
            target_lang: req.target_lang.clone(),
            lines: translated,
            ruby_overrides: None,
        })
    }
}

/// Google Cloud Translation Basic v2 batch adapter.
pub struct GoogleTranslator {
    api_key: String,
    endpoint: String,
    net: NetClient,
}

impl GoogleTranslator {
    /// Creates a [`GoogleTranslator`] pointing to a custom endpoint (for tests/mirrors).
    #[cfg(test)]
    pub(crate) fn with_endpoint(api_key: String, endpoint: String, net: NetClient) -> Self {
        Self {
            api_key,
            endpoint,
            net,
        }
    }
}

#[async_trait]
impl TranslationProvider for GoogleTranslator {
    fn id(&self) -> &str {
        "google"
    }

    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        _include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        let base = self.endpoint.trim_end_matches('/');
        let url = format!("{base}/language/translate/v2");

        let mut translated = Vec::with_capacity(req.lines.len());
        for chunk in req.lines.chunks(100) {
            let texts: Vec<&str> = chunk.iter().map(|l| l.text.as_str()).collect();
            let mut body = serde_json::json!({
                "q": texts,
                "target": req.target_lang,
                "format": "text"
            });
            if let Some(src) = req.source_lang.as_deref().filter(|s| !s.is_empty()) {
                body["source"] = serde_json::json!(src);
            }
            let payload = serde_json::to_vec(&body).map_err(|err| {
                CoreError::new(ErrorCode::InvalidConfig, "Failed to encode Google request")
                    .with_detail(err.to_string())
            })?;

            let key = self.api_key.clone();
            let resp = self
                .net
                .execute_with_retry(cancel, |client| {
                    client
                        .post(&url)
                        .header(reqwest::header::CONTENT_TYPE, "application/json")
                        .header("x-goog-api-key", key.trim())
                        .body(payload.clone())
                })
                .await?;

            let root: Value = read_json(resp, cancel).await?;
            let entries = root
                .pointer("/data/translations")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::ProviderError,
                        "Google Translation response missing data.translations array",
                    )
                })?;

            for (src_line, entry) in chunk.iter().zip(entries.iter()) {
                let text = entry
                    .get("translatedText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                translated.push(TranslatedLine {
                    line_index: src_line.index,
                    text,
                });
            }
        }

        Ok(TranslationResult {
            lyric_doc_id: req.lyric_doc_id.clone(),
            provider_id: self.id().to_string(),
            target_lang: req.target_lang.clone(),
            lines: translated,
            ruby_overrides: None,
        })
    }
}

/// DeepL API v2 batch adapter.
pub struct DeepLTranslator {
    api_key: String,
    endpoint: String,
    net: NetClient,
}

#[async_trait]
impl TranslationProvider for DeepLTranslator {
    fn id(&self) -> &str {
        "deepl"
    }

    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        _include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        let base = self.endpoint.trim_end_matches('/');
        let url = format!("{base}/v2/translate");
        let target_lang = normalize_deepl_lang(&req.target_lang);

        let mut translated = Vec::with_capacity(req.lines.len());
        for chunk in req.lines.chunks(50) {
            let texts: Vec<&str> = chunk.iter().map(|l| l.text.as_str()).collect();
            let mut body = serde_json::json!({
                "text": texts,
                "target_lang": target_lang,
            });
            if let Some(src) = req.source_lang.as_deref().filter(|s| !s.is_empty()) {
                body["source_lang"] = serde_json::json!(src.to_uppercase());
            }
            let payload = serde_json::to_vec(&body).map_err(|err| {
                CoreError::new(ErrorCode::InvalidConfig, "Failed to encode DeepL request")
                    .with_detail(err.to_string())
            })?;

            let auth_header = format!("DeepL-Auth-Key {}", self.api_key.trim());
            let resp = self
                .net
                .execute_with_retry(cancel, |client| {
                    client
                        .post(&url)
                        .header(reqwest::header::CONTENT_TYPE, "application/json")
                        .header(reqwest::header::AUTHORIZATION, auth_header.clone())
                        .body(payload.clone())
                })
                .await?;

            let root: Value = read_json(resp, cancel).await?;
            let entries = root
                .get("translations")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::ProviderError,
                        "DeepL response missing translations array",
                    )
                })?;

            for (src_line, entry) in chunk.iter().zip(entries.iter()) {
                let text = entry
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                translated.push(TranslatedLine {
                    line_index: src_line.index,
                    text,
                });
            }
        }

        Ok(TranslationResult {
            lyric_doc_id: req.lyric_doc_id.clone(),
            provider_id: self.id().to_string(),
            target_lang: req.target_lang.clone(),
            lines: translated,
            ruby_overrides: None,
        })
    }
}

/// Extensible user-defined HTTP JSON translator adapter.
pub struct CustomHttpTranslator {
    provider_id: String,
    endpoint: String,
    api_key: Option<String>,
    net: NetClient,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CustomHttpRequest<'a> {
    source_lang: Option<&'a str>,
    target_lang: &'a str,
    lines: &'a [lyrics_types::IndexedText],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CustomHttpResponse {
    lines: Vec<TranslatedLine>,
}

#[async_trait]
impl TranslationProvider for CustomHttpTranslator {
    fn id(&self) -> &str {
        &self.provider_id
    }

    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        _include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        let payload = serde_json::to_vec(&CustomHttpRequest {
            source_lang: req.source_lang.as_deref(),
            target_lang: &req.target_lang,
            lines: &req.lines,
        })
        .map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                "Failed to serialize CustomHttp translation request",
            )
            .with_detail(err.to_string())
        })?;

        let url = self.endpoint.clone();
        let api_key = self.api_key.clone();
        let resp = self
            .net
            .execute_with_retry(cancel, |client| {
                let mut builder = client
                    .post(&url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(payload.clone());
                if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
                    builder = builder.bearer_auth(key.trim());
                }
                builder
            })
            .await?;

        let parsed: CustomHttpResponse = read_json(resp, cancel).await?;
        Ok(TranslationResult {
            lyric_doc_id: req.lyric_doc_id.clone(),
            provider_id: self.provider_id.clone(),
            target_lang: req.target_lang.clone(),
            lines: parsed.lines,
            ruby_overrides: None,
        })
    }
}

fn normalize_deepl_lang(code: &str) -> String {
    let upper = code.trim().to_uppercase();
    match upper.as_str() {
        "ZH-CN" | "ZH-HANS" => "ZH-HANS".to_string(),
        "ZH-TW" | "ZH-HANT" => "ZH-HANT".to_string(),
        other => other.to_string(),
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
    cancel: &CancellationToken,
) -> CoreResult<T> {
    let text = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            return Err(CoreError::new(ErrorCode::Cancelled, "Translation response read cancelled"));
        }
        res = resp.text() => {
            res.map_err(|err| {
                CoreError::retryable(ErrorCode::NetworkError, "Failed to read translation response")
                    .with_detail(err.to_string())
            })?
        }
    };

    serde_json::from_str(&text).map_err(|err| {
        CoreError::new(
            ErrorCode::ProviderError,
            "Failed to decode translation provider JSON response",
        )
        .with_detail(err.to_string())
    })
}
