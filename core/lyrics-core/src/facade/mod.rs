//! Top-level orchestration facade exposed to Desktop (Tauri v2) and Android (UniFFI).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use lyrics_types::{
    AnnotationResult, AnnotationStatus, AnnotatorConfig, AssetDescriptor, AssetKind, AssetState,
    CacheScope, CoreConfig, CoreError, CoreEvent, CoreResult, ErrorCode, ExplainLineRequest,
    IndexedText, LineExplanation, LineRubyOverride, LlmProfile, LyricDocument, LyricsQuery,
    LyricsSearchCandidate, ManualSearchQuery, MediaPlaybackInput, NetConfig, RomajiStyle,
    StorageStats, SyncSnapshot, TrackIdentity, TranslateRequest, TranslationResult,
    TranslatorConfig,
};
use tokio_util::sync::CancellationToken;

use crate::assets::AssetManager;
use crate::ja_annotator::{
    JapaneseAnnotator, LLM_REFINED_ANNOTATOR_VERSION, OFFLINE_ANNOTATOR_VERSION,
};
use crate::llm::{build_llm_provider, LlmProvider, LyricExplainer};
use crate::lyrics::{LyricProvider, LyricsService};
use crate::media_sync::{Clock, MediaSyncEngine, SyncStepOutcome, DEFAULT_TRACK_DEBOUNCE_MS};
use crate::net::NetClient;
use crate::storage::StorageManager;
use crate::translator::{build_translator, refine_ateji_with_llm, TranslationService};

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
    ja_annotator: JapaneseAnnotator,
    explainer: LyricExplainer,
    translator: TranslationService,
    lyrics: LyricsService,
    media_sync: MediaSyncEngine,
    active_track_cancel: Mutex<CancellationToken>,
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
        let ja_annotator = JapaneseAnnotator::new();
        let explainer = LyricExplainer::new(storage.clone(), listener.clone());
        let translator = TranslationService::new(storage.clone());
        let lyrics = LyricsService::new(storage.clone(), net.clone());
        let media_sync = MediaSyncEngine::with_clock(clock, debounce_ms);
        Ok(Self {
            config: RwLock::new(config),
            net,
            storage,
            assets,
            ja_annotator,
            explainer,
            translator,
            lyrics,
            media_sync,
            active_track_cancel: Mutex::new(CancellationToken::new()),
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
        self.assets.uninstall_asset(asset_id, |id| {
            if self.ja_annotator.loaded_asset_id().as_deref() == Some(id) {
                let _ = self.ja_annotator.unload();
            }
        })
    }

    /// Loads an installed Japanese dictionary asset from `assets_dir` into memory.
    pub fn load_asset(&self, asset_id: &str) -> CoreResult<()> {
        let Some(path) = self.assets.installed_asset_path(asset_id)? else {
            return Err(CoreError::new(
                ErrorCode::DictionaryNotReady,
                format!("Asset '{asset_id}' is not installed on disk"),
            ));
        };

        let previous_id = self.ja_annotator.loaded_asset_id();
        self.assets
            .set_memory_state(asset_id, AssetState::Loading)?;

        match self.ja_annotator.load_from_file(asset_id, &path) {
            Ok(()) => {
                if let Some(prev) = previous_id.filter(|p| p != asset_id) {
                    let prev_bytes = self
                        .assets
                        .installed_asset_path(&prev)
                        .ok()
                        .flatten()
                        .and_then(|p| fs::metadata(p).ok())
                        .map(|m| m.len())
                        .unwrap_or(0);
                    let _ = self.assets.set_memory_state(
                        &prev,
                        AssetState::Installed {
                            installed_bytes: prev_bytes,
                        },
                    );
                }
                let installed_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                self.assets
                    .set_memory_state(asset_id, AssetState::Loaded { installed_bytes })
            }
            Err(err) => {
                let installed_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let _ = self
                    .assets
                    .set_memory_state(asset_id, AssetState::Installed { installed_bytes });
                Err(err)
            }
        }
    }

    /// Unloads an in-memory dictionary asset to immediately reclaim RAM while keeping disk files.
    pub fn unload_asset(&self, asset_id: &str) -> CoreResult<()> {
        if self.ja_annotator.loaded_asset_id().as_deref() == Some(asset_id) {
            let _ = self.ja_annotator.unload()?;
            if let Some(path) = self.assets.installed_asset_path(asset_id)? {
                let installed_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                self.assets
                    .set_memory_state(asset_id, AssetState::Installed { installed_bytes })?;
            }
        }
        Ok(())
    }

    /// Releases resident heavy assets (such as the Japanese dictionary) under OS memory pressure
    /// (e.g. Android `ComponentCallbacks2.onTrimMemory`).
    pub fn on_memory_pressure(&self) -> CoreResult<()> {
        if let Some(unloaded_id) = self.ja_annotator.unload()? {
            if let Ok(Some(path)) = self.assets.installed_asset_path(&unloaded_id) {
                let installed_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let _ = self
                    .assets
                    .set_memory_state(&unloaded_id, AssetState::Installed { installed_bytes });
            }
        }
        Ok(())
    }

    /// Returns a reference to the Japanese Furigana & Romaji [`JapaneseAnnotator`].
    pub fn ja_annotator(&self) -> &JapaneseAnnotator {
        &self.ja_annotator
    }

    /// Updates Japanese annotator preferences (including the single `enable_llm_refinement` switch).
    pub fn update_annotator_config(&self, annotator_config: AnnotatorConfig) -> CoreResult<()> {
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.annotator = annotator_config;
        Ok(())
    }

    /// Updates configured LLM profiles and default profile selection in memory.
    pub fn update_llm_profiles(
        &self,
        profiles: Vec<LlmProfile>,
        default_profile_id: Option<String>,
    ) -> CoreResult<()> {
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.llm_profiles = profiles;
        guard.default_llm_profile_id = default_profile_id;
        Ok(())
    }

    /// Updates the active third-party translation provider configuration at runtime.
    pub fn update_active_translator(
        &self,
        translator: Option<TranslatorConfig>,
        target_lang: Option<String>,
    ) -> CoreResult<()> {
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.active_translator = translator;
        if let Some(lang) = target_lang.filter(|l| !l.trim().is_empty()) {
            guard.target_lang = lang;
        }
        Ok(())
    }

    /// Translates `doc` as a cohesive whole-song batch using the configured translator,
    /// emits [`CoreEvent::TranslationReady`], and automatically triggers M4 Ateji ruby fusion
    /// when `config.annotator.enable_llm_refinement` is enabled and `ruby_overrides` are returned.
    pub async fn translate_lyrics(
        &self,
        doc: &LyricDocument,
        track: &TrackIdentity,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult> {
        let cfg = self.config()?;
        let translator_cfg = cfg.active_translator.as_ref().ok_or_else(|| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                "No active translation provider configured",
            )
        })?;

        let provider = build_translator(translator_cfg, &cfg.llm_profiles, self.net.clone())?;
        let req = TranslateRequest {
            lyric_doc_id: doc.id.clone(),
            track: track.clone(),
            lines: doc
                .lines
                .iter()
                .map(|l| IndexedText {
                    index: l.index,
                    text: l.text.clone(),
                })
                .collect(),
            source_lang: doc.language_hint.clone(),
            target_lang: cfg.target_lang.clone(),
        };

        // Single Source of Truth: `config.annotator.enable_llm_refinement` controls Ateji refinement.
        let include_ruby = cfg.annotator.enable_llm_refinement;
        let result = self
            .translator
            .translate(&req, provider.as_ref(), include_ruby, cancel)
            .await?;

        self.emit(CoreEvent::TranslationReady(result.clone()));

        if include_ruby {
            if let Some(ref overrides) = result.ruby_overrides {
                if !overrides.is_empty() {
                    let _ = self.apply_llm_ruby_overrides(doc, overrides);
                }
            }
        }

        Ok(result)
    }

    /// Runs a lightweight standalone LLM Ateji refinement pass (sending only Kanji lines)
    /// for users who use traditional MT (Azure/Google/DeepL) or no translator while enabling
    /// `config.annotator.enable_llm_refinement`.
    pub async fn refine_japanese_annotations(
        &self,
        doc: &LyricDocument,
        cancel: &CancellationToken,
    ) -> CoreResult<AnnotationResult> {
        let cfg = self.config()?;
        if !cfg.annotator.enable_llm_refinement {
            return self.annotate_lyrics(doc);
        }

        let llm = self.resolve_llm_provider(None)?;
        let overrides = refine_ateji_with_llm(llm.as_ref(), doc, cancel).await?;
        self.apply_llm_ruby_overrides(doc, &overrides)
    }

    /// Explains a user-selected lyric line on demand using the configured LLM profile,
    /// streaming chunks via [`CoreEvent::ExplainStreamChunk`] and caching results in `cache.db`.
    pub async fn explain_line(
        &self,
        req: &ExplainLineRequest,
        cancel: &CancellationToken,
    ) -> CoreResult<LineExplanation> {
        let provider = self.resolve_llm_provider(req.llm_profile_id.as_deref())?;
        self.explainer
            .explain_line(req, provider.as_ref(), cancel)
            .await
    }

    pub(crate) fn resolve_llm_provider(
        &self,
        explicit_profile_id: Option<&str>,
    ) -> CoreResult<Arc<dyn LlmProvider>> {
        let cfg = self.config()?;
        let target_id = explicit_profile_id
            .or(cfg.default_llm_profile_id.as_deref())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    "No LLM profile specified and no default_llm_profile_id configured",
                )
            })?;

        let profile = cfg
            .llm_profiles
            .into_iter()
            .find(|p| p.id == target_id)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!("Configured LLM profile '{target_id}' not found"),
                )
            })?;

        build_llm_provider(profile, self.net.clone())
    }

    /// Produces Japanese Furigana & Romaji annotations for `doc` using layered cache composition:
    ///
    /// - When `config.annotator.enable_llm_refinement` is `true` and a cached LLM-refined result
    ///   exists, returns it immediately without overwriting the offline baseline.
    /// - Otherwise returns (and caches) the offline Vibrato result, or degrades gracefully to
    ///   `AnnotationStatus::DictionaryNotReady` when no dictionary is loaded.
    pub fn annotate_lyrics(&self, doc: &LyricDocument) -> CoreResult<AnnotationResult> {
        let annotator_cfg = self.config()?.annotator;
        let style = annotator_cfg.romaji_style;

        if annotator_cfg.enable_llm_refinement {
            let refined_key = cache_key_for_style(LLM_REFINED_ANNOTATOR_VERSION, style);
            if let Some(refined) = self.storage.cache().get_annotation(&doc.id, &refined_key)? {
                self.emit(CoreEvent::AnnotationReady(refined.clone()));
                return Ok(refined);
            }
        }

        let offline_key = cache_key_for_style(OFFLINE_ANNOTATOR_VERSION, style);
        if let Some(cached) = self.storage.cache().get_annotation(&doc.id, &offline_key)? {
            self.emit(CoreEvent::AnnotationReady(cached.clone()));
            return Ok(cached);
        }

        let result = self.ja_annotator.annotate_document(doc, style)?;
        if result.status == AnnotationStatus::Ready {
            let _ = self.storage.cache().put_annotation(&offline_key, &result);
        }
        self.emit(CoreEvent::AnnotationReady(result.clone()));
        Ok(result)
    }

    /// Merges LLM-supplied Ateji overrides onto the offline baseline for `doc` when
    /// `config.annotator.enable_llm_refinement` is enabled, persists them separately in
    /// `cache.db`, and emits an updated [`CoreEvent::AnnotationReady`].
    pub fn apply_llm_ruby_overrides(
        &self,
        doc: &LyricDocument,
        overrides: &[LineRubyOverride],
    ) -> CoreResult<AnnotationResult> {
        let annotator_cfg = self.config()?.annotator;
        let style = annotator_cfg.romaji_style;
        let offline_key = cache_key_for_style(OFFLINE_ANNOTATOR_VERSION, style);

        let base = match self.storage.cache().get_annotation(&doc.id, &offline_key)? {
            Some(cached) => cached,
            None => {
                let fresh = self.ja_annotator.annotate_document(doc, style)?;
                if fresh.status == AnnotationStatus::Ready {
                    let _ = self.storage.cache().put_annotation(&offline_key, &fresh);
                }
                fresh
            }
        };

        if !annotator_cfg.enable_llm_refinement || overrides.is_empty() {
            self.emit(CoreEvent::AnnotationReady(base.clone()));
            return Ok(base);
        }

        let merged = JapaneseAnnotator::apply_llm_overrides(&base, &doc.lines, overrides, style);
        if merged.status == AnnotationStatus::Ready {
            let refined_key = cache_key_for_style(LLM_REFINED_ANNOTATOR_VERSION, style);
            let _ = self.storage.cache().put_annotation(&refined_key, &merged);
        }
        self.emit(CoreEvent::AnnotationReady(merged.clone()));
        Ok(merged)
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

    /// Returns a cloned [`CancellationToken`] scoped to the currently active track.
    ///
    /// Automatically cancelled the moment the user skips to another track or calls
    /// [`Self::cancel_active_track_tasks`].
    pub fn current_track_cancel_token(&self) -> CancellationToken {
        self.active_track_cancel
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| CancellationToken::new())
    }

    /// Cancels all in-flight asynchronous tasks associated with the current track.
    pub fn cancel_active_track_tasks(&self) {
        if let Ok(mut guard) = self.active_track_cancel.lock() {
            guard.cancel();
            *guard = CancellationToken::new();
        }
    }

    /// Executes the full per-track pipeline (`fetch_lyrics` -> optional dictionary auto-load
    /// -> `annotate_lyrics` -> optional `translate_lyrics` + M4 Ateji merge) guarded by `cancel`.
    ///
    /// Cancellation errors caused by rapid track skips are silently suppressed; non-cancellation
    /// failures are surfaced via [`CoreEvent::ErrorOccurred`].
    pub async fn run_track_pipeline(&self, track: &TrackIdentity, cancel: &CancellationToken) {
        let query = LyricsQuery {
            track: track.clone(),
            force_refresh: false,
            preferred_provider: None,
        };

        let doc = match self.fetch_lyrics(&query, cancel).await {
            Ok(doc) => doc,
            Err(err) if err.code == ErrorCode::Cancelled => return,
            Err(err) => {
                self.emit(CoreEvent::ErrorOccurred(err));
                return;
            }
        };

        if cancel.is_cancelled() {
            return;
        }

        // Auto-load an installed Japanese dictionary on demand when configured.
        if let Ok(cfg) = self.config() {
            if cfg.annotator.auto_load_on_japanese_track
                && doc.language_hint.as_deref() == Some("ja")
                && !self.ja_annotator.is_loaded()
            {
                let _ = self.try_autoload_installed_japanese_dict();
            }
        }

        if let Err(err) = self.annotate_lyrics(&doc) {
            if err.code != ErrorCode::Cancelled {
                self.emit(CoreEvent::ErrorOccurred(err));
            }
        }

        if cancel.is_cancelled() {
            return;
        }

        let has_translator = self
            .config()
            .ok()
            .and_then(|c| c.active_translator)
            .is_some();

        if has_translator {
            if let Err(err) = self.translate_lyrics(&doc, track, cancel).await {
                if err.code != ErrorCode::Cancelled {
                    self.emit(CoreEvent::ErrorOccurred(err));
                }
            }
        }
    }

    fn try_autoload_installed_japanese_dict(&self) -> CoreResult<bool> {
        let assets = self.assets.list_assets()?;
        for asset in assets {
            if asset.kind == AssetKind::JapaneseDictionary
                && matches!(asset.state, AssetState::Installed { .. })
            {
                self.load_asset(&asset.id)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn rotate_track_cancel_token(&self) -> CancellationToken {
        if let Ok(mut guard) = self.active_track_cancel.lock() {
            guard.cancel();
            let next = CancellationToken::new();
            *guard = next.clone();
            next
        } else {
            CancellationToken::new()
        }
    }

    fn handle_sync_outcome(&self, outcome: SyncStepOutcome) -> CoreResult<Option<SyncSnapshot>> {
        let mut snapshot = outcome.snapshot;

        if let Some(transition) = outcome.track_changed {
            // Immediately cancel any stale lyrics/translation tasks from the previous track!
            let _ = self.rotate_track_cancel_token();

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

fn cache_key_for_style(prefix: &str, style: RomajiStyle) -> String {
    let suffix = match style {
        RomajiStyle::Hepburn => "hepburn",
        RomajiStyle::Kunrei => "kunrei",
    };
    format!("{prefix}:{suffix}")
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

    #[test]
    fn engine_toggles_llm_refinement_switch_with_layered_cache_and_memory_pressure() {
        use std::io::Cursor;

        use lyrics_types::{AnnotationSource, RubySegment};
        use vibrato::SystemDictionaryBuilder;

        let dir = tempdir().expect("create tempdir");
        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::new(sample_config(dir.path()), listener).expect("init engine");

        // Build a minimal real Vibrato dictionary and load it into the engine.
        let dict = SystemDictionaryBuilder::from_readers(
            Cursor::new("運命,1,1,100,名詞,一般,*,*,*,*,運命,ウンメイ,ウンメイ\n"),
            Cursor::new("2 2\n0 1 0\n1 0 0\n"),
            Cursor::new("DEFAULT 0 1 0\nKANJI 0 0 2\n0x4E00..0x9FFF KANJI\n"),
            Cursor::new("DEFAULT,0,0,5000,名詞,一般,*,*,*,*,*,*,*\nKANJI,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n"),
        )
        .expect("build tiny dict");
        engine
            .ja_annotator()
            .load_dictionary("test-dict", dict)
            .expect("load dict");

        let track = TrackIdentity {
            title: "Unmei".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let doc = engine
            .import_manual_lyrics(&track, "[00:01.00]運命")
            .expect("import lyrics");

        // 1. Offline baseline renders immediately (`うんめい`).
        let mut ja_doc = doc.clone();
        ja_doc.language_hint = Some("ja".to_string());
        let offline = engine.annotate_lyrics(&ja_doc).expect("offline annotate");
        assert_eq!(offline.lines[0].source, AnnotationSource::Offline);
        assert_eq!(offline.lines[0].full_romaji, "unmei");

        // 2. Apply LLM Ateji override (`運命` -> `さだめ`).
        let overrides = vec![LineRubyOverride {
            line_index: 0,
            segments: vec![RubySegment {
                surface: "運命".to_string(),
                furigana: Some("さだめ".to_string()),
                romaji: String::new(),
                is_kanji: true,
            }],
        }];
        let refined = engine
            .apply_llm_ruby_overrides(&ja_doc, &overrides)
            .expect("apply override");
        assert_eq!(refined.lines[0].source, AnnotationSource::LlmRefined);
        assert_eq!(refined.lines[0].full_romaji, "sadame");

        // 3. Unload dictionary under memory pressure (simulating Android onTrimMemory).
        engine.on_memory_pressure().expect("memory pressure unload");
        assert!(!engine.ja_annotator().is_loaded());

        // 4. Turning OFF `enable_llm_refinement` instantly serves cached Offline baseline (even unloaded!).
        let mut cfg = engine.config().expect("cfg").annotator;
        cfg.enable_llm_refinement = false;
        engine
            .update_annotator_config(cfg.clone())
            .expect("disable llm");
        let switched_off = engine.annotate_lyrics(&ja_doc).expect("cached offline");
        assert_eq!(switched_off.lines[0].source, AnnotationSource::Offline);
        assert_eq!(switched_off.lines[0].full_romaji, "unmei");

        // 5. Turning ON `enable_llm_refinement` instantly restores cached LlmRefined overlay!
        cfg.enable_llm_refinement = true;
        engine.update_annotator_config(cfg).expect("enable llm");
        let switched_on = engine.annotate_lyrics(&ja_doc).expect("cached refined");
        assert_eq!(switched_on.lines[0].source, AnnotationSource::LlmRefined);
        assert_eq!(switched_on.lines[0].full_romaji, "sadame");
    }

    #[test]
    fn rapid_track_skip_cancels_previous_track_token() {
        use crate::media_sync::MockClock;
        use lyrics_types::PlaybackStatus;

        let dir = tempdir().expect("create tempdir");
        let clock = Arc::new(MockClock::new(10_000));
        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::with_clock(sample_config(dir.path()), listener, clock, 0)
            .expect("init engine");

        let track_a = TrackIdentity {
            title: "Song A".to_string(),
            artist: "Artist A".to_string(),
            album: None,
            duration_ms: Some(180_000),
            source_app: "spotify".to_string(),
        };
        let track_b = TrackIdentity {
            title: "Song B".to_string(),
            artist: "Artist B".to_string(),
            album: None,
            duration_ms: Some(200_000),
            source_app: "spotify".to_string(),
        };

        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_a),
                status: PlaybackStatus::Playing,
                position_ms: 0,
                playback_rate: 1.0,
                captured_at_ms: 10_000,
            })
            .expect("track A");
        let token_a = engine.current_track_cancel_token();
        assert!(!token_a.is_cancelled());

        // Switching to Track B must immediately cancel Track A's token and issue a fresh token.
        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_b),
                status: PlaybackStatus::Playing,
                position_ms: 0,
                playback_rate: 1.0,
                captured_at_ms: 10_500,
            })
            .expect("track B");
        let token_b = engine.current_track_cancel_token();
        assert!(token_a.is_cancelled());
        assert!(!token_b.is_cancelled());
    }
}
