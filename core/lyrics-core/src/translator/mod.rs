//! Whole-song contextual batch translation adapters (LLM batch + traditional MT) (M5).

pub mod llm_batch;
pub mod mt_adapters;
pub mod provider;

use std::sync::Arc;

use lyrics_types::{CoreResult, TranslateRequest, TranslationResult};
use tokio_util::sync::CancellationToken;

use crate::storage::StorageManager;

pub use self::llm_batch::{refine_ateji_with_llm, LlmBatchTranslator};
pub use self::mt_adapters::{
    build_translator, AzureTranslator, CustomHttpTranslator, DeepLTranslator, GoogleTranslator,
};
pub use self::provider::TranslationProvider;

/// Coordinates `cache.db` lookup/persistence with any active [`TranslationProvider`].
pub struct TranslationService {
    storage: Arc<StorageManager>,
}

impl TranslationService {
    /// Creates a new [`TranslationService`] backed by `storage`.
    pub fn new(storage: Arc<StorageManager>) -> Self {
        Self { storage }
    }

    /// Translates `req` using `provider`, serving hits from `cache.db` and persisting misses.
    pub async fn translate(
        &self,
        req: &TranslateRequest,
        provider: &dyn TranslationProvider,
        include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        if let Some(cached) = self.storage.cache().get_translation(
            &req.lyric_doc_id,
            &req.target_lang,
            provider.id(),
        )? {
            return Ok(cached);
        }

        let result = provider
            .translate_batch(req, include_ruby_refinement, cancel)
            .await?;

        let _ = self.storage.cache().put_translation(&result);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use lyrics_types::{
        IndexedText, LlmKind, LlmProfile, LyricDocument, LyricLine, NetConfig, ProxyConfig,
        StoragePaths, TrackIdentity, TranslatorConfig,
    };
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use crate::llm::build_llm_provider;
    use crate::net::NetClient;

    use super::*;

    async fn spawn_mock_server<F>(handler: F) -> (String, Arc<AtomicUsize>)
    where
        F: Fn(&str, &str) -> String + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock translator");
        let addr = listener.local_addr().expect("addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let h = handler.clone();
                let c = hits_clone.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut expected_total: Option<usize> = None;
                    loop {
                        let n = socket.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        raw.extend_from_slice(&tmp[..n]);
                        if expected_total.is_none() {
                            if let Some(hdr_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                let hdr_str = String::from_utf8_lossy(&raw[..hdr_end]);
                                let content_len = hdr_str
                                    .lines()
                                    .find_map(|line| {
                                        let (k, v) = line.split_once(':')?;
                                        if k.trim().eq_ignore_ascii_case("content-length") {
                                            v.trim().parse::<usize>().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                expected_total = Some(hdr_end + 4 + content_len);
                            }
                        }
                        if let Some(total) = expected_total {
                            if raw.len() >= total {
                                break;
                            }
                        }
                    }
                    let req = String::from_utf8_lossy(&raw).to_string();
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_string();
                    c.fetch_add(1, Ordering::SeqCst);
                    let body = h(&path, &req);
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        (format!("http://{addr}"), hits)
    }

    fn direct_net() -> NetClient {
        NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("direct net")
    }

    fn make_paths(base: &Path) -> StoragePaths {
        StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        }
    }

    fn sample_req() -> TranslateRequest {
        TranslateRequest {
            lyric_doc_id: "doc-unmei".to_string(),
            track: TrackIdentity {
                title: "Unmei".to_string(),
                artist: "Test".to_string(),
                album: None,
                duration_ms: None,
                source_app: "spotify".to_string(),
            },
            lines: vec![
                IndexedText {
                    index: 0,
                    text: "運命の夜".to_string(),
                },
                IndexedText {
                    index: 1,
                    text: "また明日".to_string(),
                },
            ],
            source_lang: Some("ja".to_string()),
            target_lang: "zh-CN".to_string(),
        }
    }

    #[tokio::test]
    async fn llm_batch_translator_returns_translations_with_ateji_overrides_and_caches() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));

        let (base_url, hits) = spawn_mock_server(|_path, _req| {
            let inner = serde_json::json!({
                "lines": [
                    { "lineIndex": 0, "text": "宿命之夜" },
                    { "lineIndex": 1, "text": "明天见" }
                ],
                "rubyOverrides": [{
                    "lineIndex": 0,
                    "segments": [
                        { "surface": "運命", "furigana": "さだめ", "romaji": "", "isKanji": true },
                        { "surface": "の", "furigana": null, "romaji": "", "isKanji": false },
                        { "surface": "夜", "furigana": "よる", "romaji": "", "isKanji": true }
                    ]
                }]
            })
            .to_string();

            let chunk = serde_json::json!({
                "choices": [{ "delta": { "content": inner }, "finish_reason": "stop" }]
            })
            .to_string();
            format!("data: {chunk}\n\ndata: [DONE]\n\n")
        })
        .await;

        let profile = LlmProfile {
            id: "deepseek".to_string(),
            display_name: "DeepSeek".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-test".to_string(),
            model: "deepseek-chat".to_string(),
            temperature: 0.2,
            max_tokens: None,
        };

        let translator = build_translator(
            &TranslatorConfig::LlmBatch {
                llm_profile_id: "deepseek".to_string(),
                include_ruby_refinement: false,
            },
            &[profile],
            direct_net(),
        )
        .expect("build llm batch translator");

        let service = TranslationService::new(storage);
        let cancel = CancellationToken::new();

        // Controlled by the single `include_ruby_refinement = true` parameter (from AnnotatorConfig).
        let res = service
            .translate(&sample_req(), translator.as_ref(), true, &cancel)
            .await
            .expect("translate batch");
        assert_eq!(res.lines.len(), 2);
        assert_eq!(res.lines[0].text, "宿命之夜");
        assert_eq!(res.ruby_overrides.as_ref().map(Vec::len), Some(1));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Repeat call hits cache.db with zero HTTP traffic.
        let cached = service
            .translate(&sample_req(), translator.as_ref(), true, &cancel)
            .await
            .expect("cached translation");
        assert_eq!(cached, res);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn azure_deepl_google_and_standalone_ateji_adapters_work() {
        let (azure_url, _) = spawn_mock_server(|path, req| {
            assert!(path.starts_with("/translate?api-version=3.0"));
            assert!(req
                .to_ascii_lowercase()
                .contains("ocp-apim-subscription-key: az-key"));
            r#"[{"translations":[{"text":"命运之夜"}]},{"translations":[{"text":"明天见"}]}]"#
                .to_string()
        })
        .await;

        let azure = build_translator(
            &TranslatorConfig::Azure {
                api_key: "az-key".to_string(),
                region: "eastasia".to_string(),
                endpoint: Some(azure_url),
            },
            &[],
            direct_net(),
        )
        .expect("azure translator");

        let cancel = CancellationToken::new();
        let az_res = azure
            .translate_batch(&sample_req(), false, &cancel)
            .await
            .expect("azure translate");
        assert_eq!(az_res.lines[0].text, "命运之夜");

        let (deepl_url, _) = spawn_mock_server(|path, req| {
            assert_eq!(path, "/v2/translate");
            assert!(req
                .to_ascii_lowercase()
                .contains("authorization: deepl-auth-key dl-key:fx"));
            r#"{"translations":[{"text":"宿命之夜"},{"text":"明天见"}]}"#.to_string()
        })
        .await;

        let deepl = build_translator(
            &TranslatorConfig::DeepL {
                api_key: "dl-key:fx".to_string(),
                endpoint: Some(deepl_url),
            },
            &[],
            direct_net(),
        )
        .expect("deepl translator");
        let dl_res = deepl
            .translate_batch(&sample_req(), false, &cancel)
            .await
            .expect("deepl translate");
        assert_eq!(dl_res.lines[1].text, "明天见");

        let (google_url, _) = spawn_mock_server(|path, req| {
            assert_eq!(path, "/language/translate/v2");
            assert!(req.to_ascii_lowercase().contains("x-goog-api-key: g-key"));
            r#"{"data":{"translations":[{"translatedText":"命运夜"},{"translatedText":"明天见"}]}}"#
                .to_string()
        })
        .await;
        let google = GoogleTranslator::with_endpoint("g-key".to_string(), google_url, direct_net());
        let g_res = google
            .translate_batch(&sample_req(), false, &cancel)
            .await
            .expect("google translate");
        assert_eq!(g_res.lines[0].text, "命运夜");

        // Standalone Ateji refiner sends only Kanji lines.
        let (ateji_url, _) = spawn_mock_server(|_path, req| {
            assert!(req.contains("運命の夜"));
            let inner = serde_json::json!({
                "rubyOverrides": [{
                    "lineIndex": 0,
                    "segments": [
                        { "surface": "運命", "furigana": "さだめ", "romaji": "", "isKanji": true },
                        { "surface": "の", "furigana": null, "romaji": "", "isKanji": false },
                        { "surface": "夜", "furigana": "よる", "romaji": "", "isKanji": true }
                    ]
                }]
            })
            .to_string();
            let chunk = serde_json::json!({
                "choices": [{ "delta": { "content": inner }, "finish_reason": "stop" }]
            })
            .to_string();
            format!("data: {chunk}\n\ndata: [DONE]\n\n")
        })
        .await;

        let llm = build_llm_provider(
            LlmProfile {
                id: "ateji-llm".to_string(),
                display_name: "Ateji".to_string(),
                kind: LlmKind::OpenAiCompatible,
                base_url: format!("{ateji_url}/v1"),
                api_key: "k".to_string(),
                model: "m".to_string(),
                temperature: 0.1,
                max_tokens: None,
            },
            direct_net(),
        )
        .expect("llm");

        let doc = LyricDocument {
            id: "doc-1".to_string(),
            track_fingerprint: "fp-1".to_string(),
            source_provider: "lrclib".to_string(),
            is_synced: true,
            lines: vec![
                LyricLine {
                    index: 0,
                    start_ms: Some(0),
                    end_ms: None,
                    text: "運命の夜".to_string(),
                    embedded_translation: None,
                    words: None,
                },
                LyricLine {
                    index: 1,
                    start_ms: Some(5000),
                    end_ms: None,
                    text: "lalala".to_string(),
                    embedded_translation: None,
                    words: None,
                },
            ],
            raw_lrc: None,
            language_hint: Some("ja".to_string()),
        };

        let overrides = refine_ateji_with_llm(llm.as_ref(), &doc, &cancel)
            .await
            .expect("standalone ateji refinement");
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].line_index, 0);
    }

    #[tokio::test]
    async fn llm_batch_translator_chunks_long_songs_accepts_aliases_and_falls_back_on_max_tokens() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));

        let call_count = Arc::new(AtomicUsize::new(0));
        let call_count_srv = call_count.clone();
        let (base_url, _hits) = spawn_mock_server(move |_path, req| {
            let n = call_count_srv.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                // First chunk hits MAX_TOKENS when ruby refinement is requested; should auto-retry cleanly.
                let chunk = serde_json::json!({
                    "choices": [{ "delta": { "content": "{\"lines\": [" }, "finish_reason": "length" }]
                })
                .to_string();
                return format!("data: {chunk}\n\ndata: [DONE]\n\n");
            }

            // Parse requested lineIndex values from the body and respond using alias keys ("index"/"translation").
            let body_start = req.find("\r\n\r\n").map(|i| i + 4).unwrap_or(0);
            let outer: serde_json::Value =
                serde_json::from_str(&req[body_start..]).expect("outer request json");
            let user_str = outer["messages"][1]["content"].as_str().unwrap_or("{}");
            let user_json: serde_json::Value =
                serde_json::from_str(user_str).expect("user prompt json");
            let out_lines: Vec<serde_json::Value> = user_json["lines"]
                .as_array()
                .expect("lines array")
                .iter()
                .map(|item| {
                    let idx = item["lineIndex"].as_u64().expect("lineIndex");
                    serde_json::json!({
                        "index": idx,
                        "translation": format!("译文-{idx}")
                    })
                })
                .collect();

            let inner = serde_json::json!({ "lines": out_lines }).to_string();
            let chunk = serde_json::json!({
                "choices": [{ "delta": { "content": inner }, "finish_reason": "stop" }]
            })
            .to_string();
            format!("data: {chunk}\n\ndata: [DONE]\n\n")
        })
        .await;

        let profile = LlmProfile {
            id: "chunk-llm".to_string(),
            display_name: "ChunkLLM".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-test".to_string(),
            model: "test-model".to_string(),
            temperature: 0.2,
            max_tokens: None,
        };

        let translator = build_translator(
            &TranslatorConfig::LlmBatch {
                llm_profile_id: "chunk-llm".to_string(),
                include_ruby_refinement: true,
            },
            &[profile],
            direct_net(),
        )
        .expect("build translator");

        // 60 lines triggers 2 chunks (45 + 15); first chunk retries once after finish_reason=length -> 3 calls total.
        let mut long_req = sample_req();
        long_req.lyric_doc_id = "doc-long-60".to_string();
        long_req.lines = (0..60)
            .map(|i| IndexedText {
                index: i,
                text: format!("日本語の歌詞行 {i}"),
            })
            .collect();

        let service = TranslationService::new(storage);
        let cancel = CancellationToken::new();
        let res = service
            .translate(&long_req, translator.as_ref(), true, &cancel)
            .await
            .expect("chunked translation with MAX_TOKENS fallback should succeed");

        assert_eq!(res.lines.len(), 60);
        assert_eq!(res.lines[0].text, "译文-0");
        assert_eq!(res.lines[59].text, "译文-59");
        assert_eq!(call_count.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn llm_batch_translator_rejects_all_empty_payload_without_caching() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));

        let (base_url, _) = spawn_mock_server(|_path, _req| {
            let chunk = serde_json::json!({
                "choices": [{ "delta": { "content": "{\"lines\": []}" }, "finish_reason": "stop" }]
            })
            .to_string();
            format!("data: {chunk}\n\ndata: [DONE]\n\n")
        })
        .await;

        let profile = LlmProfile {
            id: "empty-llm".to_string(),
            display_name: "EmptyLLM".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-test".to_string(),
            model: "test-model".to_string(),
            temperature: 0.2,
            max_tokens: None,
        };

        let translator = build_translator(
            &TranslatorConfig::LlmBatch {
                llm_profile_id: "empty-llm".to_string(),
                include_ruby_refinement: false,
            },
            &[profile],
            direct_net(),
        )
        .expect("build translator");

        let service = TranslationService::new(storage.clone());
        let cancel = CancellationToken::new();
        let err = service
            .translate(&sample_req(), translator.as_ref(), false, &cancel)
            .await
            .expect_err("empty translation must fail");
        assert_eq!(err.code, lyrics_types::ErrorCode::ProviderError);
        assert!(storage
            .cache()
            .get_translation("doc-unmei", "zh-CN", translator.id())
            .expect("cache query")
            .is_none());
    }
}
