//! Top-level orchestration facade exposed to Desktop (Tauri v2) and Android (UniFFI).

use std::sync::{Arc, RwLock};

use lyrics_types::{
    CacheScope, CoreConfig, CoreError, CoreEvent, CoreResult, ErrorCode, LyricDocument,
    LyricsQuery, LyricsSearchCandidate, ManualSearchQuery, NetConfig, StorageStats, TrackIdentity,
};
use tokio_util::sync::CancellationToken;

use crate::lyrics::{LyricProvider, LyricsService};
use crate::net::NetClient;
use crate::storage::StorageManager;

/// Callback interface implemented by platform shells to receive asynchronous [`CoreEvent`]s.
///
/// - Desktop (Tauri v2): forwards events via `app_handle.emit(...)`.
/// - Android (UniFFI): bridges events into a Kotlin `SharedFlow` / `StateFlow`.
pub trait CoreEventListener: Send + Sync + 'static {
    /// Invoked whenever `LyricsEngine` emits a state update or asynchronous event.
    fn on_event(&self, event: CoreEvent);
}

/// Unified entry point owning all decoupled core subsystems and cancellation lifecycles.
pub struct LyricsEngine {
    config: RwLock<CoreConfig>,
    net: NetClient,
    storage: Arc<StorageManager>,
    lyrics: LyricsService,
    listener: Arc<dyn CoreEventListener>,
}

impl LyricsEngine {
    /// Initializes a new [`LyricsEngine`] after validating platform-injected configuration.
    pub fn new(config: CoreConfig, listener: Arc<dyn CoreEventListener>) -> CoreResult<Self> {
        let storage = Arc::new(StorageManager::open(config.storage.clone())?);
        let net = NetClient::new(config.network.clone())?;
        let lyrics = LyricsService::new(storage.clone(), net.clone());
        Ok(Self {
            config: RwLock::new(config),
            net,
            storage,
            lyrics,
            listener,
        })
    }

    /// Returns a cloned snapshot of the active [`CoreConfig`].
    pub fn config(&self) -> CoreResult<CoreConfig> {
        let guard = self
            .config
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        Ok(guard.clone())
    }

    /// Returns a cloned handle to the shared outbound [`NetClient`].
    pub fn net_client(&self) -> NetClient {
        self.net.clone()
    }

    /// Returns a reference to the dual-DB [`StorageManager`].
    pub fn storage(&self) -> &StorageManager {
        &self.storage
    }

    /// Returns a reference to the multi-level [`LyricsService`].
    pub fn lyrics_service(&self) -> &LyricsService {
        &self.lyrics
    }

    /// Registers an additional L2 [`LyricProvider`] into the waterfall pipeline.
    pub fn register_lyric_provider(&self, provider: Arc<dyn LyricProvider>) -> CoreResult<()> {
        self.lyrics.register_provider(provider)
    }

    /// Fetches lyrics across the L0 -> L1 -> L2 waterfall and emits [`CoreEvent::LyricsLoaded`].
    pub async fn fetch_lyrics(
        &self,
        query: &LyricsQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricDocument> {
        let doc = self.lyrics.fetch_lyrics(query, cancel).await?;
        self.emit(CoreEvent::LyricsLoaded(doc.clone()));
        Ok(doc)
    }

    /// Runs a manual keyword search across all registered lyrics providers.
    pub async fn search_lyrics_manual(
        &self,
        query: &ManualSearchQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LyricsSearchCandidate>> {
        self.lyrics.search_manual(query, cancel).await
    }

    /// Selects a candidate from manual search, caches it, and emits [`CoreEvent::LyricsLoaded`].
    pub async fn select_lyrics_candidate(
        &self,
        track: &TrackIdentity,
        provider_id: &str,
        candidate_id: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricDocument> {
        let doc = self
            .lyrics
            .select_candidate(track, provider_id, candidate_id, cancel)
            .await?;
        self.emit(CoreEvent::LyricsLoaded(doc.clone()));
        Ok(doc)
    }

    /// Imports user-supplied raw `.lrc` or plain lyrics into protected `userdata.db`.
    pub fn import_manual_lyrics(
        &self,
        track: &TrackIdentity,
        raw_lrc: &str,
    ) -> CoreResult<LyricDocument> {
        let doc = self.lyrics.import_manual_lrc(track, raw_lrc)?;
        self.emit(CoreEvent::LyricsLoaded(doc.clone()));
        Ok(doc)
    }

    /// Atomically hot-reloads global network and proxy settings across all subsystems.
    pub fn update_network_config(&self, net_config: NetConfig) -> CoreResult<()> {
        self.net.update_config(net_config.clone())?;
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.network = net_config;
        Ok(())
    }

    /// Probes connectivity to `target_url` through the active proxy and returns latency in ms.
    pub async fn test_connectivity(
        &self,
        target_url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<u64> {
        self.net.test_connectivity(target_url, cancel).await
    }

    /// Computes disk usage across `cache_dir`, `data_dir`, and `assets_dir`.
    pub fn storage_stats(&self) -> CoreResult<StorageStats> {
        self.storage.stats()
    }

    /// Clears disposable cached records for the requested [`CacheScope`].
    pub fn clear_cache(&self, scope: CacheScope) -> CoreResult<()> {
        self.storage.clear_cache(scope)
    }

    /// Emits an event through the registered platform listener.
    pub fn emit(&self, event: CoreEvent) {
        self.listener.on_event(event);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use lyrics_types::{
        AnnotatorConfig, CoreConfig, CoreEvent, NetConfig, StoragePaths, TrackIdentity,
        CONTRACT_SCHEMA_VERSION,
    };
    use tempfile::tempdir;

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

    fn sample_config(base: &std::path::Path) -> CoreConfig {
        CoreConfig {
            schema_version: CONTRACT_SCHEMA_VERSION,
            storage: StoragePaths {
                cache_dir: base.join("cache").to_string_lossy().to_string(),
                data_dir: base.join("data").to_string_lossy().to_string(),
                assets_dir: base.join("assets").to_string_lossy().to_string(),
            },
            network: NetConfig::default(),
            annotator: AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: None,
            llm_profiles: Vec::new(),
            default_llm_profile_id: None,
        }
    }

    #[test]
    fn engine_rejects_empty_storage_paths() {
        let dir = tempdir().expect("create tempdir");
        let mut cfg = sample_config(dir.path());
        cfg.storage.cache_dir = "   ".to_string();

        let listener = Arc::new(RecordingListener::new());
        let err = LyricsEngine::new(cfg, listener)
            .err()
            .expect("empty cache_dir must fail validation");
        assert_eq!(err.code, ErrorCode::InvalidConfig);
    }

    #[test]
    fn engine_initializes_storage_and_emits_events() {
        let dir = tempdir().expect("create tempdir");
        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::new(sample_config(dir.path()), listener.clone())
            .expect("valid config must init");

        let stats = engine.storage_stats().expect("storage stats");
        assert!(stats.cache_bytes > 0);
        assert!(stats.userdata_bytes > 0);

        engine.emit(CoreEvent::TrackChanged {
            track_fingerprint: "fp-demo".to_string(),
            track: TrackIdentity {
                title: "夜に駆ける".to_string(),
                artist: "YOASOBI".to_string(),
                album: None,
                duration_ms: Some(261_000),
                source_app: "spotify".to_string(),
            },
        });

        let events = listener.events.lock().expect("lock recorded events");
        assert_eq!(events.len(), 1);
    }
}
