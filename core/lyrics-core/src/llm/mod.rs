//! LLM protocol adapters and on-demand contextual lyric line explainer (M5).
//!
//! Architecture separation:
//! - [`provider`]: Pure protocol transport layer (`OpenAiCompatible`, `GeminiNative`, `Anthropic`).
//!   Contains zero lyrics/translation prompts.
//! - [`explainer`]: Business-layer on-demand single-line grammar & vocabulary breakdown.

pub mod explainer;
pub mod provider;
mod sse;

pub use self::explainer::{compute_explain_context_hash, LyricExplainer, EXPLAINER_PROMPT_VERSION};
pub use self::provider::{
    build_llm_provider, AnthropicProvider, GeminiNativeProvider, LlmCompletionRequest, LlmProvider,
    OpenAiCompatibleProvider, StreamChunkCallback,
};

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use lyrics_types::{
        CoreEvent, ExplainLineRequest, LlmKind, LlmProfile, NetConfig, ProxyConfig, StoragePaths,
        TrackIdentity,
    };
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_util::sync::CancellationToken;

    use crate::facade::CoreEventListener;
    use crate::net::NetClient;
    use crate::storage::StorageManager;

    use super::*;

    struct RecordingListener {
        events: Mutex<Vec<CoreEvent>>,
    }

    impl RecordingListener {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl CoreEventListener for RecordingListener {
        fn on_event(&self, event: CoreEvent) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(event);
            }
        }
    }

    async fn spawn_mock_llm_server<F>(handler: F) -> (String, Arc<AtomicUsize>)
    where
        F: Fn(&str, &str) -> (String, Vec<Vec<u8>>) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock LLM server");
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
                    let mut buf = vec![0u8; 16 * 1024];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_string();
                    c.fetch_add(1, Ordering::SeqCst);

                    let (header, chunks) = h(&path, &req);
                    let _ = socket.write_all(header.as_bytes()).await;
                    for chunk in chunks {
                        let _ = socket.write_all(&chunk).await;
                    }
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

    #[tokio::test]
    async fn openai_compatible_streams_sse_and_explainer_caches_result() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));
        let listener = Arc::new(RecordingListener::new());

        let (base_url, hits) = spawn_mock_llm_server(|path, req| {
            assert_eq!(path, "/v1/chat/completions");
            assert!(req
                .to_ascii_lowercase()
                .contains("authorization: bearer sk-test-openai"));

            let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n".to_string();
            let json_part_1 = r#"{"literalTranslation":"As if sinking","idiomaticTranslation":"#;
            let json_part_2 = r#""Like gently melting away","vocabulary":[{"surface":"沈む","baseForm":"沈む","reading":"しずむ","partOfSpeech":"verb","meaning":"to sink"}],"grammarPoints":[{"pattern":"ように","explanation":"Indicates simile","jlptLevel":"N4"}]}"#;

            let c1 = format!(
                "data: {}\n\n",
                serde_json::json!({ "choices": [{ "delta": { "content": json_part_1 } }] })
            );
            let c2 = format!(
                "data: {}\n\ndata: [DONE]\n\n",
                serde_json::json!({ "choices": [{ "delta": { "content": json_part_2 } }] })
            );
            // Split across multiple writes to verify incremental SSE buffer reassembly.
            let mid = c1.len() / 2;
            (
                header,
                vec![
                    c1.as_bytes()[..mid].to_vec(),
                    c1.as_bytes()[mid..].to_vec(),
                    c2.into_bytes(),
                ],
            )
        })
        .await;

        let profile = LlmProfile {
            id: "deepseek-test".to_string(),
            display_name: "DeepSeek Test".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-test-openai".to_string(),
            model: "deepseek-chat".to_string(),
            temperature: 0.2,
            max_tokens: Some(1024),
        };

        let provider = build_llm_provider(profile, direct_net()).expect("build openai provider");
        let explainer = LyricExplainer::new(storage, listener.clone());

        let req = ExplainLineRequest {
            request_id: "req-100".to_string(),
            lyric_doc_id: "doc-yoasobi".to_string(),
            track: TrackIdentity {
                title: "夜に駆ける".to_string(),
                artist: "YOASOBI".to_string(),
                album: None,
                duration_ms: None,
                source_app: "spotify".to_string(),
            },
            target_line_index: 0,
            target_line: "沈むように溶けてゆくように".to_string(),
            prev_lines: Vec::new(),
            next_lines: vec!["二人だけの空が広がる夜に".to_string()],
            target_lang: "zh-CN".to_string(),
            llm_profile_id: Some("deepseek-test".to_string()),
            stream: true,
        };

        let cancel = CancellationToken::new();
        let exp = explainer
            .explain_line(&req, provider.as_ref(), &cancel)
            .await
            .expect("explain should succeed");

        assert_eq!(exp.literal_translation, "As if sinking");
        assert_eq!(exp.idiomatic_translation, "Like gently melting away");
        assert_eq!(exp.vocabulary.len(), 1);
        assert_eq!(exp.grammar_points.len(), 1);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Verify streaming chunks AND final ExplainCompleted were emitted.
        {
            let events = listener.events.lock().expect("lock events");
            let chunk_count = events
                .iter()
                .filter(|e| matches!(e, CoreEvent::ExplainStreamChunk { .. }))
                .count();
            assert_eq!(chunk_count, 2);
            assert!(events
                .iter()
                .any(|e| matches!(e, CoreEvent::ExplainCompleted(_))));
        }

        // Repeat call must hit cache.db with ZERO additional HTTP requests!
        let mut req2 = req.clone();
        req2.request_id = "req-101".to_string();
        let cached = explainer
            .explain_line(&req2, provider.as_ref(), &cancel)
            .await
            .expect("cached explain");
        assert_eq!(cached.request_id, "req-101");
        assert_eq!(cached.idiomatic_translation, "Like gently melting away");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn gemini_native_sends_header_key_and_handles_json_and_sse() {
        let (base_url, _hits) = spawn_mock_llm_server(|path, req| {
            assert!(req.contains("x-goog-api-key: gem-secret-key"));
            if path.contains("streamGenerateContent?alt=sse") {
                let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n".to_string();
                let ev = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hello Gemini\"}]}}]}\n\n".to_string();
                (header, vec![ev.into_bytes()])
            } else {
                let body = r#"{"candidates":[{"content":{"parts":[{"text":"{\"ok\":true}"}]}}]}"#;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                (header, vec![body.as_bytes().to_vec()])
            }
        })
        .await;

        let profile = LlmProfile {
            id: "gemini-flash".to_string(),
            display_name: "Gemini Flash".to_string(),
            kind: LlmKind::GeminiNative,
            base_url,
            api_key: "gem-secret-key".to_string(),
            model: "gemini-2.5-flash".to_string(),
            temperature: 0.3,
            max_tokens: Some(512),
        };

        let provider = build_llm_provider(profile, direct_net()).expect("gemini provider");
        let cancel = CancellationToken::new();
        let req = LlmCompletionRequest {
            system_prompt: "sys".to_string(),
            user_prompt: "usr".to_string(),
            json_mode: true,
        };

        let unary = provider
            .complete_text(&req, &cancel)
            .await
            .expect("gemini complete");
        assert_eq!(unary, r#"{"ok":true}"#);

        let streamed = provider
            .stream_text(&req, Box::new(|_| {}), &cancel)
            .await
            .expect("gemini stream");
        assert_eq!(streamed, "Hello Gemini");
    }

    #[tokio::test]
    async fn anthropic_provider_handles_messages_api_and_explainer_falls_back_to_markdown() {
        let (base_url, _hits) = spawn_mock_llm_server(|path, req| {
            assert_eq!(path, "/v1/messages");
            assert!(req.contains("x-api-key: ant-key"));
            let body = r###"{"content":[{"type":"text","text":"## Plain Markdown Explanation\nGreat line!"}]}"###;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            (header, vec![body.as_bytes().to_vec()])
        })
        .await;

        let profile = LlmProfile {
            id: "claude-test".to_string(),
            display_name: "Anthropic Test".to_string(),
            kind: LlmKind::Anthropic,
            base_url,
            api_key: "ant-key".to_string(),
            model: "claude-sonnet".to_string(),
            temperature: 0.3,
            max_tokens: Some(512),
        };

        let provider = build_llm_provider(profile, direct_net()).expect("anthropic provider");
        let req = ExplainLineRequest {
            request_id: "req-md".to_string(),
            lyric_doc_id: "doc-md".to_string(),
            track: TrackIdentity {
                title: "Lemon".to_string(),
                artist: "Kenshi Yonezu".to_string(),
                album: None,
                duration_ms: None,
                source_app: "spotify".to_string(),
            },
            target_line_index: 0,
            target_line: "夢ならばどれほどよかったでしょう".to_string(),
            prev_lines: Vec::new(),
            next_lines: Vec::new(),
            target_lang: "zh-CN".to_string(),
            llm_profile_id: None,
            stream: false,
        };

        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));
        let explainer = LyricExplainer::new(storage, Arc::new(RecordingListener::new()));

        let res = explainer
            .explain_line(&req, provider.as_ref(), &CancellationToken::new())
            .await
            .expect("markdown fallback should succeed");
        assert!(res.raw_markdown.contains("Plain Markdown Explanation"));
    }

    #[tokio::test]
    async fn gemini_native_skips_thought_parts_and_keeps_json_clean() {
        let (base_url, _hits) = spawn_mock_llm_server(|_path, _req| {
            let body = r#"{"candidates":[{"content":{"parts":[{"text":"Let me think about {this} carefully...","thought":true},{"text":"{\"literalTranslation\":\"A\",\"idiomaticTranslation\":\"B\"}"}]}}]}"#;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            (header, vec![body.as_bytes().to_vec()])
        })
        .await;

        let profile = LlmProfile {
            id: "gemini-thinking".to_string(),
            display_name: "Gemini Thinking".to_string(),
            kind: LlmKind::GeminiNative,
            base_url,
            api_key: "gem-key".to_string(),
            model: "gemini-2.5-flash".to_string(),
            temperature: 0.3,
            max_tokens: None,
        };

        let provider = build_llm_provider(profile, direct_net()).expect("gemini provider");
        let req = LlmCompletionRequest {
            system_prompt: "sys".to_string(),
            user_prompt: "usr".to_string(),
            json_mode: true,
        };

        let out = provider
            .complete_text(&req, &CancellationToken::new())
            .await
            .expect("complete should skip thought part");
        assert_eq!(
            out,
            r#"{"literalTranslation":"A","idiomaticTranslation":"B"}"#
        );
    }

    #[tokio::test]
    async fn explainer_rejects_truncated_json_and_does_not_cache_it() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(make_paths(dir.path())).expect("storage"));
        let listener = Arc::new(RecordingListener::new());

        let (base_url, hits) = spawn_mock_llm_server(|_path, _req| {
            let truncated = r#"{"literalTranslation":"Halfway output","idiomaticTranslation":"cut off"#;
            let body = serde_json::json!({
                "choices": [{ "message": { "content": truncated } }]
            })
            .to_string();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            (header, vec![body.into_bytes()])
        })
        .await;

        let profile = LlmProfile {
            id: "trunc-test".to_string(),
            display_name: "Trunc Test".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-test".to_string(),
            model: "gpt-4.1-mini".to_string(),
            temperature: 0.3,
            max_tokens: None,
        };

        let provider = build_llm_provider(profile, direct_net()).expect("provider");
        let explainer = LyricExplainer::new(storage.clone(), listener);
        let req = ExplainLineRequest {
            request_id: "req-trunc".to_string(),
            lyric_doc_id: "doc-trunc".to_string(),
            track: TrackIdentity {
                title: "魔性".to_string(),
                artist: "Yorushika".to_string(),
                album: None,
                duration_ms: None,
                source_app: "spotify".to_string(),
            },
            target_line_index: 3,
            target_line: "オマージュと文脈のない引用を見間違える".to_string(),
            prev_lines: Vec::new(),
            next_lines: Vec::new(),
            target_lang: "zh-CN".to_string(),
            llm_profile_id: None,
            stream: false,
        };

        let err = explainer
            .explain_line(&req, provider.as_ref(), &CancellationToken::new())
            .await
            .expect_err("truncated JSON must error rather than return empty cards");
        assert_eq!(err.code, lyrics_types::ErrorCode::ProviderError);
        assert!(err.retryable);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Must NOT have been written to cache.db.
        let ctx_hash = compute_explain_context_hash(&req);
        let cached = storage
            .cache()
            .get_explanation("doc-trunc", 3, &ctx_hash, EXPLAINER_PROMPT_VERSION)
            .expect("cache lookup");
        assert!(cached.is_none());
    }

    #[tokio::test]
    async fn engine_test_llm_profile_probes_endpoint_and_returns_reply_preview() {
        let dir = tempdir().expect("tempdir");
        let (base_url, hits) = spawn_mock_llm_server(|path, _req| {
            assert_eq!(path, "/v1/chat/completions");
            let body = serde_json::json!({
                "choices": [{ "message": { "content": "OK! Ready to help.\n" } }]
            })
            .to_string();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            (header, vec![body.into_bytes()])
        })
        .await;

        let config = lyrics_types::CoreConfig {
            schema_version: lyrics_types::CONTRACT_SCHEMA_VERSION,
            storage: make_paths(dir.path()),
            network: NetConfig {
                proxy: ProxyConfig::Direct,
                max_retries: 0,
                ..NetConfig::default()
            },
            annotator: lyrics_types::AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: None,
            llm_profiles: Vec::new(),
            default_llm_profile_id: None,
            lyrics_providers: lyrics_types::default_lyrics_providers(),
        };
        let engine =
            crate::LyricsEngine::new(config, Arc::new(RecordingListener::new())).expect("engine");
        let profile = LlmProfile {
            id: "probe-llm".to_string(),
            display_name: "Probe LLM".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: format!("{base_url}/v1"),
            api_key: "sk-probe".to_string(),
            model: "deepseek-chat".to_string(),
            temperature: 0.3,
            max_tokens: None,
        };

        let result = engine
            .test_llm_profile(&profile, &CancellationToken::new())
            .await
            .expect("probe should succeed");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(result.model, "deepseek-chat");
        assert_eq!(result.reply_preview, "OK! Ready to help.");
    }

    #[tokio::test]
    async fn gemini_native_stream_surfaces_max_tokens_truncation_clearly() {
        let (base_url, _hits) = spawn_mock_llm_server(|_path, _req| {
            let header =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n"
                    .to_string();
            let ev = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"literalTranslation\\\":\\\"cut\"}]},\"finishReason\":\"MAX_TOKENS\"}]}\n\n".to_string();
            (header, vec![ev.into_bytes()])
        })
        .await;

        let profile = LlmProfile {
            id: "gemini-trunc".to_string(),
            display_name: "Gemini Trunc".to_string(),
            kind: LlmKind::GeminiNative,
            base_url,
            api_key: "gem-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            temperature: 0.3,
            max_tokens: Some(2048),
        };
        let provider = build_llm_provider(profile, direct_net()).expect("provider");
        let req = LlmCompletionRequest {
            system_prompt: "sys".to_string(),
            user_prompt: "usr".to_string(),
            json_mode: true,
        };

        let err = provider
            .stream_text(&req, Box::new(|_| {}), &CancellationToken::new())
            .await
            .expect_err("MAX_TOKENS in json_mode must error clearly");
        assert_eq!(err.code, lyrics_types::ErrorCode::ProviderError);
        assert!(err.message.contains("MAX_TOKENS"));
    }
}
