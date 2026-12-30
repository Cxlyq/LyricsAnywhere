//! Shared cross-platform DTOs, errors, configurations, and events for LyricsAnywhere.
//!
//! All types in this crate obey strict FFI/IPC compatibility rules so they can be
//! exchanged seamlessly between Rust Core, Tauri v2 (TypeScript), and Android Kotlin (UniFFI).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ai;
pub mod asset;
pub mod config;
pub mod error;
pub mod event;
pub mod ja;
pub mod lyrics;
pub mod media;

/// Frozen schema version for v1 core contracts.
pub const CONTRACT_SCHEMA_VERSION: u32 = 1;

pub use ai::*;
pub use asset::*;
pub use config::*;
pub use error::*;
pub use event::*;
pub use ja::*;
pub use lyrics::*;
pub use media::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_config_roundtrip_and_camel_case_json() {
        let cfg = CoreConfig {
            schema_version: CONTRACT_SCHEMA_VERSION,
            storage: StoragePaths {
                cache_dir: "/tmp/cache".to_string(),
                data_dir: "/tmp/data".to_string(),
                assets_dir: "/tmp/assets".to_string(),
            },
            network: NetConfig {
                proxy: ProxyConfig::Custom {
                    scheme: ProxyScheme::Socks5,
                    host: "127.0.0.1".to_string(),
                    port: 10808,
                    username: None,
                    password: None,
                },
                ..NetConfig::default()
            },
            annotator: AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: Some(TranslatorConfig::LlmBatch {
                llm_profile_id: "gemini-flash".to_string(),
                include_ruby_refinement: true,
            }),
            llm_profiles: vec![LlmProfile {
                id: "gemini-flash".to_string(),
                display_name: "Gemini Flash".to_string(),
                kind: LlmKind::GeminiNative,
                base_url: "https://generativelanguage.googleapis.com".to_string(),
                api_key: "test-key".to_string(),
                model: "gemini-2.5-flash".to_string(),
                temperature: 0.3,
                max_tokens: Some(2048),
            }],
            default_llm_profile_id: Some("gemini-flash".to_string()),
            lyrics_providers: default_lyrics_providers(),
        };

        let json = serde_json::to_string(&cfg).expect("serialize CoreConfig");
        assert!(json.contains("\"schemaVersion\":1"));
        assert!(json.contains("\"cacheDir\":\"/tmp/cache\""));
        assert!(json.contains("\"mode\":\"custom\""));
        assert!(json.contains("\"provider\":\"llmBatch\""));

        let decoded: CoreConfig = serde_json::from_str(&json).expect("deserialize CoreConfig");
        assert_eq!(decoded, cfg);
    }

    #[test]
    fn core_event_tagged_serialization() {
        let evt = CoreEvent::AssetStateChanged {
            asset_id: "ja-unidic-compact-v1".to_string(),
            state: AssetState::Loaded {
                installed_bytes: 28_000_000,
            },
        };

        let json = serde_json::to_string(&evt).expect("serialize CoreEvent");
        assert!(json.contains("\"event\":\"assetStateChanged\""));
        assert!(json.contains("\"status\":\"loaded\""));

        let decoded: CoreEvent = serde_json::from_str(&json).expect("deserialize CoreEvent");
        assert_eq!(decoded, evt);
    }

    #[test]
    fn core_error_format_and_serialization() {
        let err = CoreError::retryable(ErrorCode::ProxyError, "Proxy unreachable")
            .with_detail("127.0.0.1:7890 connection refused");

        assert!(err.retryable);
        assert_eq!(err.code, ErrorCode::ProxyError);

        let json = serde_json::to_string(&err).expect("serialize CoreError");
        assert!(json.contains("\"code\":\"PROXY_ERROR\""));

        let decoded: CoreError = serde_json::from_str(&json).expect("deserialize CoreError");
        assert_eq!(decoded, err);
    }

    #[test]
    fn annotator_config_deserializes_legacy_json_with_safe_defaults() {
        let legacy_json = r#"{"romajiStyle":"kunrei","autoLoadOnJapaneseTrack":true,"enableLlmRefinement":false}"#;
        let decoded: AnnotatorConfig =
            serde_json::from_str(legacy_json).expect("deserialize legacy AnnotatorConfig");
        assert_eq!(decoded.romaji_style, RomajiStyle::Kunrei);
        assert!(decoded.auto_load_on_japanese_track);
        assert!(!decoded.enable_llm_refinement);
        assert_eq!(decoded.preferred_dictionary_id, None);
        assert_eq!(decoded.idle_unload_secs, 300);
    }
}
