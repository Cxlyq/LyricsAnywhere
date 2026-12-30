//! UniFFI binding facade exposing LyricsAnywhere Core to Android (Kotlin Compose).
//!
//! Architecture notes:
//! - Owns an embedded Tokio multi-threaded runtime so Android Kotlin callers do not need
//!   to bridge async executors.
//! - Uses strongly typed UniFFI objects, records, and callback interfaces while exchanging
//!   versioned camelCase JSON payloads for rich DTOs and [`CoreEvent`]s—guaranteeing the
//!   exact same contract schema across Desktop (Tauri v2) and Android (Kotlinx Serialization).

#![warn(missing_docs)]

use std::sync::Arc;

use lyrics_core::{CoreEventListener, LyricsEngine};
use lyrics_types::{
    AnnotatorConfig, CacheScope, CoreConfig, CoreError, CoreEvent, ExplainLineRequest, LlmProfile,
    ManualSearchQuery, MediaPlaybackInput, NetConfig, StorageStats, TrackIdentity,
    TranslatorConfig, CONTRACT_SCHEMA_VERSION,
};
use thiserror::Error;
use tokio::runtime::{Builder, Runtime};
use tokio_util::sync::CancellationToken;

uniffi::setup_scaffolding!();

/// FFI-safe error surfaced to Android Kotlin callers.
#[derive(Debug, Error, uniffi::Error)]
pub enum FfiError {
    /// Structured error propagated from `lyrics-core` (`code` is SCREAMING_SNAKE_CASE).
    #[error("[{code}] {message}")]
    Core {
        /// Machine-readable error code matching `lyrics_types::ErrorCode`.
        code: String,
        /// English human-readable summary.
        message: String,
        /// Whether retrying the operation may succeed.
        retryable: bool,
        /// Optional safe diagnostic detail.
        detail: Option<String>,
    },
    /// Invalid JSON payload supplied across the FFI boundary.
    #[error("JSON serialization/deserialization failed: {reason}")]
    Json {
        /// Serialization failure reason.
        reason: String,
    },
    /// Embedded async runtime initialization failed.
    #[error("Failed to start embedded async runtime: {reason}")]
    Runtime {
        /// Runtime failure reason.
        reason: String,
    },
}

impl From<CoreError> for FfiError {
    fn from(err: CoreError) -> Self {
        let code = serde_json::to_value(err.code)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| format!("{:?}", err.code));
        Self::Core {
            code,
            message: err.message,
            retryable: err.retryable,
            detail: err.detail,
        }
    }
}

/// Disk usage breakdown returned across UniFFI to Android settings UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiStorageStats {
    /// Total bytes inside `cache_dir`.
    pub cache_bytes: u64,
    /// Total bytes inside `data_dir`.
    pub userdata_bytes: u64,
    /// Total bytes inside `assets_dir`.
    pub assets_bytes: u64,
}

impl From<StorageStats> for FfiStorageStats {
    fn from(s: StorageStats) -> Self {
        Self {
            cache_bytes: s.cache_bytes,
            userdata_bytes: s.userdata_bytes,
            assets_bytes: s.assets_bytes,
        }
    }
}

/// Callback interface implemented by Android Kotlin to receive asynchronous core events.
#[uniffi::export(callback_interface)]
pub trait FfiEventListener: Send + Sync {
    /// Invoked whenever `LyricsEngine` emits a [`CoreEvent`], encoded as camelCase JSON.
    fn on_event_json(&self, event_json: String);
}

struct EventListenerBridge {
    inner: Box<dyn FfiEventListener>,
}

impl CoreEventListener for EventListenerBridge {
    fn on_event(&self, event: CoreEvent) {
        if let Ok(json) = serde_json::to_string(&event) {
            self.inner.on_event_json(json);
        }
    }
}

/// Returns the frozen core contract schema version for cross-platform compatibility checks.
#[uniffi::export]
pub fn contract_schema_version() -> u32 {
    CONTRACT_SCHEMA_VERSION
}

/// Thread-safe UniFFI wrapper around [`LyricsEngine`] with an embedded Tokio runtime.
#[derive(uniffi::Object)]
pub struct FfiLyricsEngine {
    engine: Arc<LyricsEngine>,
    runtime: Runtime,
}

#[uniffi::export]
impl FfiLyricsEngine {
    /// Creates and initializes a new [`FfiLyricsEngine`] from a camelCase `CoreConfig` JSON string.
    #[uniffi::constructor]
    pub fn new(
        config_json: String,
        listener: Box<dyn FfiEventListener>,
    ) -> Result<Arc<Self>, FfiError> {
        let config: CoreConfig = decode_json(&config_json)?;
        let runtime = Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .thread_name("lyrics-core-worker")
            .build()
            .map_err(|err| FfiError::Runtime {
                reason: err.to_string(),
            })?;

        let bridge = Arc::new(EventListenerBridge { inner: listener });
        let engine = Arc::new(LyricsEngine::new(config, bridge)?);

        Ok(Arc::new(Self { engine, runtime }))
    }

    /// Pushes a host `MediaPlaybackInput` JSON snapshot and automatically launches the
    /// cancellation-guarded track pipeline whenever a new track stabilizes.
    pub fn update_media_state_json(&self, input_json: String) -> Result<Option<String>, FfiError> {
        let input: MediaPlaybackInput = decode_json(&input_json)?;
        let prev_fp = self.engine.media_sync().active_track_fingerprint()?;
        let snapshot = self.engine.update_media_state(input.clone())?;
        let next_fp = self.engine.media_sync().active_track_fingerprint()?;

        if next_fp.is_some() && next_fp != prev_fp {
            if let Some(track) = input.track {
                self.spawn_track_pipeline(track);
            }
        }

        encode_opt_json(&snapshot)
    }

    /// Advances timeline interpolation and returns an optional `SyncSnapshot` JSON string.
    pub fn tick_sync_json(&self) -> Result<Option<String>, FfiError> {
        let snapshot = self.engine.tick_sync()?;
        encode_opt_json(&snapshot)
    }

    /// Adjusts the active track timing offset by `delta_ms` and persists it in `userdata.db`.
    pub fn adjust_offset(&self, delta_ms: i64) -> Result<i64, FfiError> {
        Ok(self.engine.adjust_offset(delta_ms)?)
    }

    /// Sets the active track timing offset to `offset_ms` and persists it in `userdata.db`.
    pub fn set_offset(&self, offset_ms: i64) -> Result<i64, FfiError> {
        Ok(self.engine.set_offset(offset_ms)?)
    }

    /// Hot-reloads `NetConfig` (including HTTP/HTTPS/SOCKS5 proxy settings) without restart.
    pub fn update_network_config_json(&self, net_config_json: String) -> Result<(), FfiError> {
        let net_cfg: NetConfig = decode_json(&net_config_json)?;
        Ok(self.engine.update_network_config(net_cfg)?)
    }

    /// Probes connectivity to `target_url` through the active proxy and returns latency in ms.
    pub fn test_connectivity(&self, target_url: String) -> Result<u64, FfiError> {
        let cancel = CancellationToken::new();
        self.runtime
            .block_on(self.engine.test_connectivity(&target_url, &cancel))
            .map_err(FfiError::from)
    }

    /// Updates `AnnotatorConfig` (including the single `enableLlmRefinement` switch).
    pub fn update_annotator_config_json(
        &self,
        annotator_config_json: String,
    ) -> Result<(), FfiError> {
        let cfg: AnnotatorConfig = decode_json(&annotator_config_json)?;
        Ok(self.engine.update_annotator_config(cfg)?)
    }

    /// Updates configured `LlmProfile` entries and optional default profile ID in memory.
    pub fn update_llm_profiles_json(
        &self,
        profiles_json: String,
        default_profile_id: Option<String>,
    ) -> Result<(), FfiError> {
        let profiles: Vec<LlmProfile> = decode_json(&profiles_json)?;
        Ok(self
            .engine
            .update_llm_profiles(profiles, default_profile_id)?)
    }

    /// Updates the active translation backend and optional target language.
    pub fn update_active_translator_json(
        &self,
        translator_json: Option<String>,
        target_lang: Option<String>,
    ) -> Result<(), FfiError> {
        let translator: Option<TranslatorConfig> = match translator_json {
            Some(raw) => Some(decode_json(&raw)?),
            None => None,
        };
        Ok(self
            .engine
            .update_active_translator(translator, target_lang)?)
    }

    /// Runs a manual keyword search across registered lyrics providers.
    pub fn search_lyrics_manual_json(&self, query_json: String) -> Result<String, FfiError> {
        let query: ManualSearchQuery = decode_json(&query_json)?;
        let cancel = CancellationToken::new();
        let candidates = self
            .runtime
            .block_on(self.engine.search_lyrics_manual(&query, &cancel))?;
        encode_json(&candidates)
    }

    /// Selects a specific lyrics candidate, caches it, and returns the `LyricDocument` JSON.
    pub fn select_lyrics_candidate_json(
        &self,
        track_json: String,
        provider_id: String,
        candidate_id: String,
    ) -> Result<String, FfiError> {
        let track: TrackIdentity = decode_json(&track_json)?;
        let cancel = self.engine.current_track_cancel_token();
        let doc = self.runtime.block_on(self.engine.select_lyrics_candidate(
            &track,
            &provider_id,
            &candidate_id,
            &cancel,
        ))?;
        encode_json(&doc)
    }

    /// Imports user-supplied raw `.lrc` text into protected `userdata.db`.
    pub fn import_manual_lyrics_json(
        &self,
        track_json: String,
        raw_lrc: String,
    ) -> Result<String, FfiError> {
        let track: TrackIdentity = decode_json(&track_json)?;
        let doc = self.engine.import_manual_lyrics(&track, &raw_lrc)?;
        encode_json(&doc)
    }

    /// Runs an on-demand LLM grammar/vocabulary breakdown for a selected lyric line.
    pub fn explain_line_json(&self, request_json: String) -> Result<String, FfiError> {
        let req: ExplainLineRequest = decode_json(&request_json)?;
        let cancel = CancellationToken::new();
        let explanation = self
            .runtime
            .block_on(self.engine.explain_line(&req, &cancel))?;
        encode_json(&explanation)
    }

    /// Lists all manageable large assets with live installation/memory status as JSON.
    pub fn list_assets_json(&self) -> Result<String, FfiError> {
        let assets = self.engine.list_assets()?;
        encode_json(&assets)
    }

    /// Downloads and verifies a manageable asset via the active proxy, returning its disk path.
    pub fn download_asset(&self, asset_id: String) -> Result<String, FfiError> {
        let cancel = CancellationToken::new();
        let path = self
            .runtime
            .block_on(self.engine.download_asset(&asset_id, &cancel))?;
        Ok(path.to_string_lossy().to_string())
    }

    /// Cancels an active download for `asset_id` and cleans up its `.part` file.
    pub fn cancel_asset_download(&self, asset_id: String) -> Result<bool, FfiError> {
        Ok(self.engine.cancel_asset_download(&asset_id)?)
    }

    /// Imports a locally downloaded asset file into `assets_dir` after verifying SHA-256.
    pub fn import_local_asset(
        &self,
        asset_id: String,
        src_path: String,
    ) -> Result<String, FfiError> {
        let path = self.engine.import_local_asset(&asset_id, &src_path)?;
        Ok(path.to_string_lossy().to_string())
    }

    /// Loads an installed Japanese dictionary asset into RAM.
    pub fn load_asset(&self, asset_id: String) -> Result<(), FfiError> {
        Ok(self.engine.load_asset(&asset_id)?)
    }

    /// Unloads an in-memory Japanese dictionary asset to immediately reclaim RAM.
    pub fn unload_asset(&self, asset_id: String) -> Result<(), FfiError> {
        Ok(self.engine.unload_asset(&asset_id)?)
    }

    /// Safely uninstalls an asset from disk (unloading RAM handles first).
    pub fn uninstall_asset(&self, asset_id: String) -> Result<(), FfiError> {
        Ok(self.engine.uninstall_asset(&asset_id)?)
    }

    /// Returns storage usage breakdown across `cache_dir`, `data_dir`, and `assets_dir`.
    pub fn storage_stats(&self) -> Result<FfiStorageStats, FfiError> {
        Ok(self.engine.storage_stats()?.into())
    }

    /// Clears disposable cache records matching `scope_json` (e.g. `"all"`, `"lyrics"`).
    pub fn clear_cache_json(&self, scope_json: String) -> Result<(), FfiError> {
        let scope: CacheScope = decode_json(&scope_json)?;
        Ok(self.engine.clear_cache(scope)?)
    }

    /// Releases resident heavy assets under OS memory pressure (Android `onTrimMemory`).
    pub fn on_memory_pressure(&self) -> Result<(), FfiError> {
        Ok(self.engine.on_memory_pressure()?)
    }

    /// Cancels active track background tasks (call from Android Service `onDestroy`).
    pub fn shutdown(&self) {
        self.engine.cancel_active_track_tasks();
    }
}

impl FfiLyricsEngine {
    fn spawn_track_pipeline(&self, track: TrackIdentity) {
        let engine = self.engine.clone();
        let cancel = engine.current_track_cancel_token();
        self.runtime.spawn(async move {
            engine.run_track_pipeline(&track, &cancel).await;
        });
    }
}

fn decode_json<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, FfiError> {
    serde_json::from_str(raw).map_err(|err| FfiError::Json {
        reason: err.to_string(),
    })
}

fn encode_json<T: serde::Serialize>(val: &T) -> Result<String, FfiError> {
    serde_json::to_string(val).map_err(|err| FfiError::Json {
        reason: err.to_string(),
    })
}

fn encode_opt_json<T: serde::Serialize>(val: &Option<T>) -> Result<Option<String>, FfiError> {
    match val {
        Some(v) => encode_json(v).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use lyrics_types::{AnnotatorConfig, NetConfig, StoragePaths};
    use tempfile::tempdir;

    use super::*;

    struct TestFfiListener {
        events: Arc<Mutex<Vec<String>>>,
    }

    impl FfiEventListener for TestFfiListener {
        fn on_event_json(&self, event_json: String) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(event_json);
            }
        }
    }

    #[test]
    fn ffi_exposes_contract_version_and_runs_lifecycle() {
        assert_eq!(contract_schema_version(), 1);

        let dir = tempdir().expect("tempdir");
        let cfg = CoreConfig {
            schema_version: CONTRACT_SCHEMA_VERSION,
            storage: StoragePaths {
                cache_dir: dir.path().join("cache").to_string_lossy().to_string(),
                data_dir: dir.path().join("data").to_string_lossy().to_string(),
                assets_dir: dir.path().join("assets").to_string_lossy().to_string(),
            },
            network: NetConfig::default(),
            annotator: AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: None,
            llm_profiles: Vec::new(),
            default_llm_profile_id: None,
            lyrics_providers: lyrics_types::default_lyrics_providers(),
        };

        let events = Arc::new(Mutex::new(Vec::new()));
        let listener = Box::new(TestFfiListener {
            events: events.clone(),
        });
        let engine = FfiLyricsEngine::new(serde_json::to_string(&cfg).expect("cfg json"), listener)
            .expect("init FfiLyricsEngine");

        let stats = engine.storage_stats().expect("stats");
        assert!(stats.cache_bytes > 0);
        assert!(stats.userdata_bytes > 0);

        let assets_json = engine.list_assets_json().expect("list assets");
        assert!(assets_json.contains("ja-ipadic-v1"));

        engine.on_memory_pressure().expect("memory pressure");
        engine.shutdown();
    }
}
