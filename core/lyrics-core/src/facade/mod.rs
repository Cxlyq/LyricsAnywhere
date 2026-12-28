//! Top-level orchestration facade exposed to Desktop (Tauri v2) and Android (UniFFI).

use std::sync::{Arc, RwLock};

use lyrics_types::{
    AssetDescriptor, CacheScope, CoreConfig, CoreError, CoreEvent, CoreResult, ErrorCode,
    LyricDocument, LyricsQuery, LyricsSearchCandidate, ManualSearchQuery, MediaPlaybackInput,
    NetConfig, StorageStats, SyncSnapshot, TrackIdentity,
};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

use crate::assets::AssetManager;
use crate::lyrics::{LyricProvider, LyricsService};
use crate::media_sync::{Clock, MediaSyncEngine, SyncStepOutcome, DEFAULT_TRACK_DEBOUNCE_MS};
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
    assets: AssetManager,
    lyrics: LyricsService,
    media_sync: MediaSyncEngine,
    listener: Arc<dyn CoreEventListener>,
}

impl LyricsEngine {
    /// Initializes a new [`LyricsEngine`] after validating platform-injected configuration.
    pub fn new(config: CoreConfig, listener: Arc<dyn CoreEventListener>) -> CoreResult<Self> {
        Self::with_clock(
            config,
            listener,
            Arc::new(crate::media_sync::SystemClock),
            DEFAULT_TRACK_DEBOUNCE_MS,
        )
    }

    /// Initializes a [`LyricsEngine`] with a custom [`Clock`] and debounce window (for tests/CLI).
    pub fn with_clock(
        config: CoreConfig,
        listener: Arc<dyn CoreEventListener>,
        clock: Arc<dyn Clock>,
        debounce_ms: u64,
    ) -> CoreResult<Self> {
        let storage = Arc::new(StorageManager::open(config.storage.clone())?);
        let net = NetClient::new(config.network.clone())?;
        let assets = AssetManager::new(config.storage.clone(), net.clone(), listener.clone());
        let lyrics = LyricsService::new(storage.clone(), net.clone());
        let media_sync = MediaSyncEngine::with_clock(clock, debounce_ms);
        Ok(Self {
            config: RwLock::new(config),
            net,
            storage,
            assets,
            lyrics,
            media_sync,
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

    /// Returns a reference to the large-file [`AssetManager`].
    pub fn assets(&self) -> &AssetManager {
        &self.assets
    }

    /// Lists all manageable large assets with their current installation/memory status.
    pub fn list_assets(&self) -> CoreResult<Vec<AssetDescriptor>> {
        self.assets.list_assets()
    }

    /// Downloads and verifies a manageable asset via the active proxy configuration.
    pub async fn download_asset(
        &self,
        asset_id: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<PathBuf> {
        self.assets.download_asset(asset_id, cancel).await
    }

    /// Cancels an active download for `asset_id` and cleans up its temporary `.part` file.
    pub fn cancel_asset_download(&self, asset_id: &str) -> CoreResult<bool> {
        self.assets.cancel_download(asset_id)
    }

    /// Imports an offline-downloaded asset file into `assets_dir` after verifying SHA-256.
    pub fn import_local_asset(
        &self,
        asset_id: &str,
        src_path: impl AsRef<Path>,
    ) -> CoreResult<PathBuf> {
        self.assets.import_local_asset(asset_id, src_path)
    }

    /// Uninstalls an asset from disk (releasing any loaded in-memory dictionary first).
    pub fn uninstall_asset(&self, asset_id: &str) -> CoreResult<()> {
        self.assets.uninstall_asset(asset_id, |_id| {})
    }

    /// Returns a reference to the multi-level [`LyricsService`].
    pub fn lyrics_service(&self) -> &LyricsService {
        &self.lyrics
    }

    /// Returns a reference to the timeline [`MediaSyncEngine`].
    pub fn media_sync(&self) -> &MediaSyncEngine {
        &self.media_sync
    }

    /// Pushes a host media playback snapshot into the sync engine.
    ///
    /// Automatically restores persisted per-track timing offsets from `userdata.db` whenever
    /// a track change stabilizes, and emits [`CoreEvent::TrackChanged`] / [`CoreEvent::SyncTick`].
    pub fn update_media_state(
        &self,
        input: MediaPlaybackInput,
    ) -> CoreResult<Option<SyncSnapshot>> {
        let outcome = self.media_sync.update_media_state(input)?;
        self.handle_sync_outcome(outcome)
    }

    /// Advances timeline interpolation using the configured clock and emits sync events.
    pub fn tick_sync(&self) -> CoreResult<Option<SyncSnapshot>> {
        let outcome = self.media_sync.tick()?;
        self.handle_sync_outcome(outcome)
    }

    /// Adjusts the active track's timing offset by `delta_ms` and persists it in `userdata.db`.
    pub fn adjust_offset(&self, delta_ms: i64) -> CoreResult<i64> {
        let (new_offset, snapshot) = self.media_sync.adjust_offset(delta_ms)?;
        if let Some(fp) = self.media_sync.active_track_fingerprint()? {
            self.storage.userdata().set_track_offset(&fp, new_offset)?;
        }
        if let Some(snap) = snapshot {
            self.emit(CoreEvent::SyncTick(snap));
        }
        Ok(new_offset)
    }

    /// Sets the active track's timing offset to `offset_ms` and persists it in `userdata.db`.
    pub fn set_offset(&self, offset_ms: i64) -> CoreResult<i64> {
        let snapshot = self.media_sync.set_offset(offset_ms)?;
        if let Some(fp) = self.media_sync.active_track_fingerprint()? {
            self.storage.userdata().set_track_offset(&fp, offset_ms)?;
        }
        if let Some(snap) = snapshot {
            self.emit(CoreEvent::SyncTick(snap));
        }
        Ok(offset_ms)
    }

    /// Registers an additional L2 [`LyricProvider`] into the waterfall pipeline.
    pub fn register_lyric_provider(&self, provider: Arc<dyn LyricProvider>) -> CoreResult<()> {
        self.lyrics.register_provider(provider)
    }

    /// Fetches lyrics across the L0 -> L1 -> L2 waterfall, binds them if active, and emits [`CoreEvent::LyricsLoaded`].
    pub async fn fetch_lyrics(
        &self,
        query: &LyricsQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricDocument> {
        let doc = self.lyrics.fetch_lyrics(query, cancel).await?;
        let _ = self.media_sync.set_active_lyrics(doc.clone());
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

    /// Selects a candidate from manual search, caches it, binds it if active, and emits [`CoreEvent::LyricsLoaded`].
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
        let _ = self.media_sync.set_active_lyrics(doc.clone());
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
        let _ = self.media_sync.set_active_lyrics(doc.clone());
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

    fn handle_sync_outcome(&self, outcome: SyncStepOutcome) -> CoreResult<Option<SyncSnapshot>> {
        let mut snapshot = outcome.snapshot;

        if let Some(transition) = outcome.track_changed {
            // Restore persisted per-track timing offset from userdata.db.
            let persisted_offset = self
                .storage
                .userdata()
                .get_track_preference(&transition.track_fingerprint)?
                .map(|pref| pref.offset_ms)
                .unwrap_or(0);

            if persisted_offset != 0 {
                snapshot = self.media_sync.set_offset(persisted_offset)?;
            }

            self.emit(CoreEvent::TrackChanged {
                track_fingerprint: transition.track_fingerprint,
                track: transition.track,
            });
        }

        if let Some(ref snap) = snapshot {
            self.emit(CoreEvent::SyncTick(snap.clone()));
        }

        Ok(snapshot)
    }
}

/// Default track-change debounce duration re-exported for platform shells.
pub const ENGINE_DEFAULT_DEBOUNCE_MS: u64 = DEFAULT_TRACK_DEBOUNCE_MS;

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

    #[test]
    fn engine_persists_and_restores_per_track_offset_across_restarts() {
        use crate::media_sync::MockClock;
        use lyrics_types::PlaybackStatus;

        let dir = tempdir().expect("create tempdir");
        let track = TrackIdentity {
            title: "夜に駆ける".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: Some(261_000),
            source_app: "spotify".to_string(),
        };

        // Session 1: play track, import lyrics, adjust offset to -300ms.
        {
            let clock = Arc::new(MockClock::new(100_000));
            let listener = Arc::new(RecordingListener::new());
            let engine = LyricsEngine::with_clock(sample_config(dir.path()), listener, clock, 0)
                .expect("init session 1");

            engine
                .update_media_state(MediaPlaybackInput {
                    track: Some(track.clone()),
                    status: PlaybackStatus::Playing,
                    position_ms: 10_000,
                    playback_rate: 1.0,
                    captured_at_ms: 100_000,
                })
                .expect("update state");
            engine
                .import_manual_lyrics(&track, "[00:09.50]Line A\n[00:15.00]Line B")
                .expect("import lyrics");
            assert_eq!(engine.adjust_offset(-300).expect("adjust offset"), -300);
        }

        // Session 2 (fresh engine instance): playing same track automatically restores -300ms offset!
        {
            let clock = Arc::new(MockClock::new(200_000));
            let listener = Arc::new(RecordingListener::new());
            let engine = LyricsEngine::with_clock(sample_config(dir.path()), listener, clock, 0)
                .expect("init session 2");

            let snap = engine
                .update_media_state(MediaPlaybackInput {
                    track: Some(track),
                    status: PlaybackStatus::Playing,
                    position_ms: 10_000,
                    playback_rate: 1.0,
                    captured_at_ms: 200_000,
                })
                .expect("update state")
                .expect("snapshot");

            assert_eq!(snap.applied_offset_ms, -300);
            assert_eq!(snap.current_position_ms, 9_700);
        }
    }
}
