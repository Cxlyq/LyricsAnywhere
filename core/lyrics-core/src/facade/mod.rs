//! Top-level orchestration facade exposed to Desktop (Tauri v2) and Android (UniFFI).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use lyrics_types::{
    AnnotationResult, AnnotationStatus, AnnotatorConfig, AssetDescriptor, AssetKind, AssetState,
    CacheScope, CoreConfig, CoreError, CoreEvent, CoreResult, ErrorCode, ExplainLineRequest,
    IndexedText, LineCorrectionRequest, LineExplanation, LineRubyOverride, LlmConnectivityResult,
    LlmProfile, LyricDocument, LyricsPreviewResult, LyricsProviderConfig, LyricsProviderTestResult,
    LyricsQuery, LyricsSearchCandidate, ManualLyricsSummary, ManualSearchQuery, MediaPlaybackInput,
    NetConfig, RomajiStyle, RubySegment, StorageStats, SyncSnapshot, TrackIdentity,
    TranslateRequest, TranslatedLine, TranslationResult, TranslatorConfig, UserAnnotationOverride,
    UserTranslationOverride,
};
use tokio_util::sync::CancellationToken;

use crate::assets::manifest::required_free_ram_bytes;
use crate::assets::AssetManager;
use crate::ja_annotator::{
    build_user_edited_line, contains_kanji, document_needs_japanese_annotation,
    merge_user_overrides, JapaneseAnnotator, LLM_REFINED_ANNOTATOR_VERSION,
    OFFLINE_ANNOTATOR_VERSION,
};
use crate::llm::{build_llm_provider, LlmProvider, LyricExplainer};
use crate::lyrics::{
    build_providers_from_configs, build_single_provider, compute_content_id,
    compute_track_fingerprint, detect_language_hint, LyricProvider, LyricsService,
    MANUAL_PROVIDER_ID,
};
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

/// Optional platform-injected callback returning currently available OS physical RAM in bytes.
///
/// Used by [`LyricsEngine`] before auto-loading large dictionaries so low-memory devices
/// gracefully fall back to a lighter dictionary or skip loading instead of risking OOM.
pub type AvailableRamProvider = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

/// Unified entry point owning all decoupled core subsystems and cancellation lifecycles.
pub struct LyricsEngine {
    config: RwLock<CoreConfig>,
    clock: Arc<dyn Clock>,
    net: NetClient,
    storage: Arc<StorageManager>,
    assets: AssetManager,
    ja_annotator: JapaneseAnnotator,
    explainer: LyricExplainer,
    translator: TranslationService,
    lyrics: LyricsService,
    media_sync: MediaSyncEngine,
    active_track_cancel: Mutex<CancellationToken>,
    last_annotator_use_ms: AtomicI64,
    available_ram_provider: RwLock<Option<AvailableRamProvider>>,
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
        let initial_providers = if config.lyrics_providers.is_empty() {
            build_providers_from_configs(&lyrics_types::default_lyrics_providers(), &net)?
        } else {
            build_providers_from_configs(&config.lyrics_providers, &net)?
        };
        let lyrics = LyricsService::with_providers(storage.clone(), initial_providers);
        let media_sync = MediaSyncEngine::with_clock(clock.clone(), debounce_ms);
        Ok(Self {
            config: RwLock::new(config),
            clock,
            net,
            storage,
            assets,
            ja_annotator,
            explainer,
            translator,
            lyrics,
            media_sync,
            active_track_cancel: Mutex::new(CancellationToken::new()),
            last_annotator_use_ms: AtomicI64::new(0),
            available_ram_provider: RwLock::new(None),
            listener,
        })
    }

    /// Registers an OS-provided callback reporting currently available physical RAM in bytes.
    pub fn set_available_ram_provider(&self, provider: AvailableRamProvider) -> CoreResult<()> {
        let mut guard = self.available_ram_provider.write().map_err(|_| {
            CoreError::new(
                ErrorCode::InternalError,
                "Available RAM provider lock poisoned",
            )
        })?;
        *guard = Some(provider);
        Ok(())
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
                self.last_annotator_use_ms
                    .store(self.clock.now_ms(), Ordering::Relaxed);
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
            self.last_annotator_use_ms.store(0, Ordering::Relaxed);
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
        self.last_annotator_use_ms.store(0, Ordering::Relaxed);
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

    /// Unloads the resident Japanese dictionary if it has been idle for at least
    /// `config.annotator.idle_unload_secs` seconds.
    ///
    /// Returns `Ok(true)` when a dictionary was unloaded, or `Ok(false)` when idle unloading
    /// is disabled (`0`), no dictionary is loaded, or the idle window has not elapsed yet.
    pub fn unload_if_idle(&self) -> CoreResult<bool> {
        let idle_secs = self.config()?.annotator.idle_unload_secs;
        if idle_secs == 0 || !self.ja_annotator.is_loaded() {
            return Ok(false);
        }

        let last_used = self.last_annotator_use_ms.load(Ordering::Relaxed);
        if last_used <= 0 {
            return Ok(false);
        }

        let idle_ms = i64::try_from(idle_secs.saturating_mul(1_000)).unwrap_or(i64::MAX);
        let elapsed_ms = self.clock.now_ms().saturating_sub(last_used);
        if elapsed_ms >= idle_ms {
            self.on_memory_pressure()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Returns a reference to the Japanese Furigana & Romaji [`JapaneseAnnotator`].
    pub fn ja_annotator(&self) -> &JapaneseAnnotator {
        &self.ja_annotator
    }

    /// Updates Japanese annotator preferences (including `enable_llm_refinement`,
    /// `preferred_dictionary_id`, and `idle_unload_secs`).
    pub fn update_annotator_config(&self, annotator_config: AnnotatorConfig) -> CoreResult<()> {
        let preferred_changed_to = {
            let mut guard = self.config.write().map_err(|_| {
                CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned")
            })?;
            let next_pref = annotator_config.preferred_dictionary_id.clone();
            guard.annotator = annotator_config;
            next_pref
        };

        if let (Some(target_id), Some(loaded_id)) = (
            preferred_changed_to.as_deref(),
            self.ja_annotator.loaded_asset_id(),
        ) {
            if loaded_id != target_id {
                let _ = self.unload_asset(&loaded_id);
            }
        }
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

        let effective = self
            .overlay_user_translations(&doc.id, &cfg.target_lang, Some(result.clone()))?
            .unwrap_or_else(|| result.clone());
        self.emit(CoreEvent::TranslationReady(effective.clone()));

        if include_ruby {
            if let Some(ref overrides) = result.ruby_overrides {
                if !overrides.is_empty() {
                    let _ = self.apply_llm_ruby_overrides(doc, overrides);
                }
            }
        }

        Ok(effective)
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

    /// Probes an [`LlmProfile`] by sending a lightweight `"Hello"` completion request through
    /// the active [`NetClient`] proxy and measuring round-trip latency and reply text.
    pub async fn test_llm_profile(
        &self,
        profile: &LlmProfile,
        cancel: &CancellationToken,
    ) -> CoreResult<LlmConnectivityResult> {
        let provider = build_llm_provider(profile.clone(), self.net.clone())?;
        let probe_req = crate::llm::LlmCompletionRequest {
            system_prompt: "Reply briefly with OK.".to_string(),
            user_prompt: "Hello".to_string(),
            json_mode: false,
        };

        let started = Instant::now();
        let reply = provider.complete_text(&probe_req, cancel).await?;
        let latency_ms = started.elapsed().as_millis() as u64;

        let normalized: String = reply.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            return Err(CoreError::retryable(
                ErrorCode::ProviderError,
                "LLM endpoint responded with an empty reply",
            ));
        }

        let reply_preview: String = if normalized.chars().count() > 80 {
            let truncated: String = normalized.chars().take(77).collect();
            format!("{truncated}...")
        } else {
            normalized
        };

        Ok(LlmConnectivityResult {
            latency_ms,
            model: profile.model.clone(),
            reply_preview,
        })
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
    /// - Always overlays top-priority `UserEdited` corrections from protected `userdata.db`
    ///   without mutating disposable `cache.db` entries.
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
                let effective = self.apply_user_annotation_overlay(doc, refined, style)?;
                self.emit(CoreEvent::AnnotationReady(effective.clone()));
                return Ok(effective);
            }
        }

        let offline_key = cache_key_for_style(OFFLINE_ANNOTATOR_VERSION, style);
        if let Some(cached) = self.storage.cache().get_annotation(&doc.id, &offline_key)? {
            let effective = self.apply_user_annotation_overlay(doc, cached, style)?;
            self.emit(CoreEvent::AnnotationReady(effective.clone()));
            return Ok(effective);
        }

        // Cache miss: lazily auto-load an installed Japanese dictionary only when the track
        // actually needs Japanese annotation and memory budget permits.
        if annotator_cfg.auto_load_on_japanese_track
            && document_needs_japanese_annotation(doc)
            && !self.ja_annotator.is_loaded()
        {
            let _ = self.try_autoload_installed_japanese_dict(&annotator_cfg);
        }

        let result = self.ja_annotator.annotate_document(doc, style)?;
        if result.status == AnnotationStatus::Ready {
            self.last_annotator_use_ms
                .store(self.clock.now_ms(), Ordering::Relaxed);
            let _ = self.storage.cache().put_annotation(&offline_key, &result);
        }
        let effective = self.apply_user_annotation_overlay(doc, result, style)?;
        self.emit(CoreEvent::AnnotationReady(effective.clone()));
        Ok(effective)
    }

    /// Merges LLM-supplied Ateji overrides onto the offline baseline for `doc` when
    /// `config.annotator.enable_llm_refinement` is enabled, persists them separately in
    /// `cache.db`, overlays protected `UserEdited` corrections on top, and emits an updated
    /// [`CoreEvent::AnnotationReady`].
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
            let effective = self.apply_user_annotation_overlay(doc, base, style)?;
            self.emit(CoreEvent::AnnotationReady(effective.clone()));
            return Ok(effective);
        }

        let merged = JapaneseAnnotator::apply_llm_overrides(&base, &doc.lines, overrides, style);
        if merged.status == AnnotationStatus::Ready {
            let refined_key = cache_key_for_style(LLM_REFINED_ANNOTATOR_VERSION, style);
            let _ = self.storage.cache().put_annotation(&refined_key, &merged);
        }
        let effective = self.apply_user_annotation_overlay(doc, merged, style)?;
        self.emit(CoreEvent::AnnotationReady(effective.clone()));
        Ok(effective)
    }

    /// Re-emits the current translation view for `doc` by combining any cached translation
    /// from the active translator with protected user translation overrides in `userdata.db`.
    pub fn refresh_translation_view(
        &self,
        doc: &LyricDocument,
    ) -> CoreResult<Option<TranslationResult>> {
        let cfg = self.config()?;
        let cached_base = if let Some(ref translator_cfg) = cfg.active_translator {
            if let Ok(provider) =
                build_translator(translator_cfg, &cfg.llm_profiles, self.net.clone())
            {
                self.storage
                    .cache()
                    .get_translation(&doc.id, &cfg.target_lang, provider.id())?
            } else {
                None
            }
        } else {
            None
        };

        let effective = self.overlay_user_translations(&doc.id, &cfg.target_lang, cached_base)?;
        match effective {
            Some(res) => {
                self.emit(CoreEvent::TranslationReady(res.clone()));
                Ok(Some(res))
            }
            None => {
                self.emit(CoreEvent::TranslationReady(TranslationResult {
                    lyric_doc_id: doc.id.clone(),
                    provider_id: "none".to_string(),
                    target_lang: cfg.target_lang,
                    lines: Vec::new(),
                    ruby_overrides: None,
                }));
                Ok(None)
            }
        }
    }

    /// Lists all zero-based line indices that have user-edited annotation or translation
    /// overrides stored in `userdata.db` for `lyric_doc_id` (under the active `target_lang`).
    pub fn list_user_override_lines(&self, lyric_doc_id: &str) -> CoreResult<Vec<u32>> {
        let target_lang = self.config()?.target_lang;
        let mut indices = BTreeSet::new();
        for ov in self
            .storage
            .userdata()
            .get_user_annotation_overrides(lyric_doc_id)?
        {
            indices.insert(ov.line_index);
        }
        for ov in self
            .storage
            .userdata()
            .get_user_translation_overrides(lyric_doc_id, &target_lang)?
        {
            indices.insert(ov.line_index);
        }
        Ok(indices.into_iter().collect())
    }

    /// Applies user-authored corrections (lyric text, Furigana/Romaji, and/or translation)
    /// for a single line, persists them in protected `userdata.db`, and immediately emits
    /// updated core events so Main and Overlay windows refresh without refetching.
    pub fn apply_line_correction(
        &self,
        doc: &LyricDocument,
        req: &LineCorrectionRequest,
    ) -> CoreResult<LyricDocument> {
        if doc.id != req.lyric_doc_id {
            return Err(CoreError::new(
                ErrorCode::LyricsNotFound,
                "Requested lyric document is no longer active",
            ));
        }

        let target_pos = doc
            .lines
            .iter()
            .position(|l| l.index == req.line_index)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!("Lyric line index {} does not exist", req.line_index),
                )
            })?;

        let cfg = self.config()?;
        let style = cfg.annotator.romaji_style;

        let mut effective_doc = doc.clone();
        let mut text_changed = false;

        if let Some(ref raw_next) = req.new_text {
            let trimmed = raw_next.trim();
            if trimmed.is_empty() {
                return Err(CoreError::new(
                    ErrorCode::InvalidConfig,
                    "Corrected lyric text cannot be empty",
                ));
            }
            if trimmed != effective_doc.lines[target_pos].text {
                text_changed = true;
                let old_doc_id = effective_doc.id.clone();

                effective_doc.lines[target_pos].text = trimmed.to_string();
                effective_doc.source_provider = MANUAL_PROVIDER_ID.to_string();

                let serialized = serialize_doc_lines_for_hash(&effective_doc);
                effective_doc.id = compute_content_id(MANUAL_PROVIDER_ID, &serialized);
                if effective_doc.language_hint.is_none() {
                    effective_doc.language_hint = detect_language_hint(&effective_doc.lines);
                }

                // Fork into L0a manual_lyrics so edits survive Clear Cache and future reloads.
                self.storage.userdata().put_manual_lyrics_with_meta(
                    &effective_doc,
                    Some(&req.track.title),
                    Some(&req.track.artist),
                )?;

                self.storage.userdata().set_preferred_provider(
                    &effective_doc.track_fingerprint,
                    Some(MANUAL_PROVIDER_ID),
                )?;

                // Preserve user overrides on all other lines (and translation overrides)
                // under the forked document's content hash.
                self.storage.userdata().copy_overrides_to_doc(
                    &old_doc_id,
                    &effective_doc.id,
                    Some(req.line_index),
                )?;

                // Preserve existing cached translation for untouched lines under the forked doc ID.
                if let Some(ref translator_cfg) = cfg.active_translator {
                    if let Ok(provider) =
                        build_translator(translator_cfg, &cfg.llm_profiles, self.net.clone())
                    {
                        if let Ok(Some(mut cached_tr)) = self.storage.cache().get_translation(
                            &old_doc_id,
                            &cfg.target_lang,
                            provider.id(),
                        ) {
                            cached_tr.lyric_doc_id = effective_doc.id.clone();
                            let _ = self.storage.cache().put_translation(&cached_tr);
                        }
                    }
                }

                let active_fp = self.media_sync.active_track_fingerprint()?;
                if active_fp.as_deref() == Some(effective_doc.track_fingerprint.as_str()) {
                    let _ = self.media_sync.set_active_lyrics(effective_doc.clone());
                    self.emit(CoreEvent::LyricsLoaded(effective_doc.clone()));
                }
            }
        }

        let final_line_text = effective_doc.lines[target_pos].text.as_str();

        if req.segments.is_some() || req.custom_romaji.is_some() {
            let segments = match req.segments.clone() {
                Some(segs) => segs,
                None => self.resolve_existing_line_segments(&effective_doc, req.line_index, style),
            };
            let full_romaji = req
                .custom_romaji
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);

            let override_item = UserAnnotationOverride {
                lyric_doc_id: effective_doc.id.clone(),
                line_index: req.line_index,
                segments,
                full_romaji,
            };

            if build_user_edited_line(&override_item, final_line_text, style).is_none() {
                return Err(CoreError::new(
                    ErrorCode::InvalidConfig,
                    "Ruby segments surface text must exactly match the lyric line text",
                ));
            }

            self.storage
                .userdata()
                .put_user_annotation_override(&override_item)?;
            let _ = self.annotate_lyrics(&effective_doc)?;
        } else if text_changed {
            let _ = self.annotate_lyrics(&effective_doc)?;
        }

        if let Some(ref raw_tr) = req.translation {
            let trimmed_tr = raw_tr.trim();
            if trimmed_tr.is_empty() {
                self.storage.userdata().delete_user_translation_override(
                    &effective_doc.id,
                    &cfg.target_lang,
                    req.line_index,
                )?;
            } else {
                self.storage.userdata().put_user_translation_override(
                    &UserTranslationOverride {
                        lyric_doc_id: effective_doc.id.clone(),
                        target_lang: cfg.target_lang.clone(),
                        line_index: req.line_index,
                        text: trimmed_tr.to_string(),
                    },
                )?;
            }
            let _ = self.refresh_translation_view(&effective_doc)?;
        } else if text_changed {
            let _ = self.refresh_translation_view(&effective_doc)?;
        }

        Ok(effective_doc)
    }

    /// Removes user-edited Furigana/Romaji and translation overrides for a single line,
    /// immediately restoring the offline/cached baseline in both Main and Overlay views.
    pub fn reset_line_overrides(&self, doc: &LyricDocument, line_index: u32) -> CoreResult<()> {
        if !doc.lines.iter().any(|l| l.index == line_index) {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                format!("Lyric line index {line_index} does not exist"),
            ));
        }

        let target_lang = self.config()?.target_lang;
        self.storage
            .userdata()
            .delete_user_annotation_override(&doc.id, line_index)?;
        self.storage.userdata().delete_user_translation_override(
            &doc.id,
            &target_lang,
            line_index,
        )?;

        let _ = self.annotate_lyrics(doc)?;
        let _ = self.refresh_translation_view(doc)?;
        Ok(())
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

    /// Validates and hot-reloads the ordered remote lyrics provider list (built-in LRCLIB + custom HTTP).
    pub fn update_lyrics_providers(&self, providers: Vec<LyricsProviderConfig>) -> CoreResult<()> {
        let built = build_providers_from_configs(&providers, &self.net)?;
        self.lyrics.replace_providers(built)?;
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.lyrics_providers = providers;
        Ok(())
    }

    /// Probes a single [`LyricsProviderConfig`] against a well-known track to verify connectivity
    /// and compliance with the LyricsAnywhere lyrics provider contract.
    pub async fn test_lyrics_provider(
        &self,
        provider_cfg: &LyricsProviderConfig,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricsProviderTestResult> {
        let provider = build_single_provider(provider_cfg, self.net.clone())?;
        let probe_track = TrackIdentity {
            title: "夜に駆ける".to_string(),
            artist: "YOASOBI".to_string(),
            album: Some("THE BOOK".to_string()),
            duration_ms: Some(261_000),
            source_app: "probe".to_string(),
        };
        let fp = compute_track_fingerprint(&probe_track);
        let query = LyricsQuery {
            track: probe_track,
            force_refresh: true,
            preferred_provider: Some(provider.id().to_string()),
        };

        let started = Instant::now();
        let maybe_doc = provider.fetch_best(&query, &fp, cancel).await?;
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        match maybe_doc {
            Some(doc) => {
                let sample_line = doc
                    .lines
                    .iter()
                    .find(|l| !l.text.trim().is_empty())
                    .map(|l| l.text.clone());
                Ok(LyricsProviderTestResult {
                    provider_id: provider.id().to_string(),
                    latency_ms,
                    matched: true,
                    is_synced: doc.is_synced,
                    line_count: u32::try_from(doc.lines.len()).unwrap_or(u32::MAX),
                    sample_line,
                })
            }
            None => Ok(LyricsProviderTestResult {
                provider_id: provider.id().to_string(),
                latency_ms,
                matched: false,
                is_synced: false,
                line_count: 0,
                sample_line: None,
            }),
        }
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
    ///
    /// When the imported track matches the currently active track, binds it immediately to
    /// `media_sync` and emits [`CoreEvent::LyricsLoaded`]; importing an offline/other track
    /// persists cleanly without disturbing the currently playing song.
    pub fn import_manual_lyrics(
        &self,
        track: &TrackIdentity,
        raw_lrc: &str,
    ) -> CoreResult<LyricDocument> {
        let doc = self.lyrics.import_manual_lrc(track, raw_lrc)?;
        let active_fp = self.media_sync.active_track_fingerprint()?;
        if active_fp.as_deref() == Some(doc.track_fingerprint.as_str()) {
            let _ = self.media_sync.set_active_lyrics(doc.clone());
            self.emit(CoreEvent::LyricsLoaded(doc.clone()));
        }
        Ok(doc)
    }

    /// Dry-run validates and previews raw `.lrc` or plain text lyrics before importing.
    pub fn preview_manual_lyrics(&self, raw_lrc: &str) -> CoreResult<LyricsPreviewResult> {
        self.lyrics.preview_manual_lrc(raw_lrc)
    }

    /// Lists all user-imported manual lyrics entries stored in `userdata.db`.
    pub fn list_manual_lyrics(&self) -> CoreResult<Vec<ManualLyricsSummary>> {
        self.lyrics.list_manual_lyrics()
    }

    /// Deletes a user-imported manual lyrics entry from `userdata.db` and clears `"manual"` pinning.
    pub fn delete_manual_lyrics(&self, track_fingerprint: &str) -> CoreResult<()> {
        self.lyrics.delete_manual_lyrics(track_fingerprint)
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

        if let Err(err) = self.annotate_lyrics(&doc) {
            if err.code != ErrorCode::Cancelled {
                self.emit(CoreEvent::ErrorOccurred(err));
            }
        }

        if cancel.is_cancelled() {
            return;
        }

        let (has_translator, target_lang) = self
            .config()
            .map(|c| (c.active_translator.is_some(), c.target_lang))
            .unwrap_or_else(|_| (false, "zh-CN".to_string()));

        if has_translator {
            if let Err(err) = self.translate_lyrics(&doc, track, cancel).await {
                if err.code != ErrorCode::Cancelled {
                    self.emit(CoreEvent::ErrorOccurred(err));
                }
            }
        } else if let Ok(Some(user_only)) =
            self.overlay_user_translations(&doc.id, &target_lang, None)
        {
            self.emit(CoreEvent::TranslationReady(user_only));
        }
    }

    fn apply_user_annotation_overlay(
        &self,
        doc: &LyricDocument,
        base: AnnotationResult,
        style: RomajiStyle,
    ) -> CoreResult<AnnotationResult> {
        let overrides = self
            .storage
            .userdata()
            .get_user_annotation_overrides(&doc.id)?;
        if overrides.is_empty() {
            return Ok(base);
        }
        Ok(merge_user_overrides(&base, &doc.lines, &overrides, style))
    }

    fn overlay_user_translations(
        &self,
        lyric_doc_id: &str,
        target_lang: &str,
        base: Option<TranslationResult>,
    ) -> CoreResult<Option<TranslationResult>> {
        let overrides = self
            .storage
            .userdata()
            .get_user_translation_overrides(lyric_doc_id, target_lang)?;
        if overrides.is_empty() {
            return Ok(base);
        }

        let (provider_id, ruby_overrides, mut by_line) = match base {
            Some(tr) => {
                let map: BTreeMap<u32, String> = tr
                    .lines
                    .into_iter()
                    .map(|l| (l.line_index, l.text))
                    .collect();
                (tr.provider_id, tr.ruby_overrides, map)
            }
            None => (
                USER_EDITED_TRANSLATION_PROVIDER_ID.to_string(),
                None,
                BTreeMap::new(),
            ),
        };

        for ov in overrides {
            by_line.insert(ov.line_index, ov.text);
        }

        let lines = by_line
            .into_iter()
            .map(|(line_index, text)| TranslatedLine { line_index, text })
            .collect();

        Ok(Some(TranslationResult {
            lyric_doc_id: lyric_doc_id.to_string(),
            provider_id,
            target_lang: target_lang.to_string(),
            lines,
            ruby_overrides,
        }))
    }

    fn resolve_existing_line_segments(
        &self,
        doc: &LyricDocument,
        line_index: u32,
        style: RomajiStyle,
    ) -> Vec<RubySegment> {
        let Some(line) = doc.lines.iter().find(|l| l.index == line_index) else {
            return Vec::new();
        };

        if let Ok(overrides) = self
            .storage
            .userdata()
            .get_user_annotation_overrides(&doc.id)
        {
            if let Some(existing) = overrides.into_iter().find(|o| o.line_index == line_index) {
                let surface: String = existing
                    .segments
                    .iter()
                    .map(|s| s.surface.as_str())
                    .collect();
                if surface == line.text {
                    return existing.segments;
                }
            }
        }

        let keys = [
            cache_key_for_style(LLM_REFINED_ANNOTATOR_VERSION, style),
            cache_key_for_style(OFFLINE_ANNOTATOR_VERSION, style),
        ];
        for key in keys {
            if let Ok(Some(ann)) = self.storage.cache().get_annotation(&doc.id, &key) {
                if let Some(found) = ann.lines.into_iter().find(|l| l.line_index == line_index) {
                    let surface: String =
                        found.segments.iter().map(|s| s.surface.as_str()).collect();
                    if surface == line.text {
                        return found.segments;
                    }
                }
            }
        }

        vec![RubySegment {
            surface: line.text.clone(),
            furigana: None,
            romaji: String::new(),
            is_kanji: contains_kanji(&line.text),
        }]
    }

    fn available_ram_bytes(&self) -> Option<u64> {
        self.available_ram_provider
            .read()
            .ok()
            .and_then(|guard| guard.as_ref().and_then(|provider| provider()))
    }

    fn try_autoload_installed_japanese_dict(
        &self,
        annotator_cfg: &AnnotatorConfig,
    ) -> CoreResult<bool> {
        let available_ram = self.available_ram_bytes();
        let assets = self.assets.list_assets()?;

        let mut installed: Vec<(String, u64)> = assets
            .into_iter()
            .filter_map(|asset| {
                if asset.kind != AssetKind::JapaneseDictionary {
                    return None;
                }
                match asset.state {
                    AssetState::Installed { installed_bytes } => Some((asset.id, installed_bytes)),
                    _ => None,
                }
            })
            .collect();

        if installed.is_empty() {
            return Ok(false);
        }

        // Order: user's preferred dictionary first, then smallest installed dictionaries first
        // so lightweight IPADIC (~8 MB) is preferred as safe fallback over UniDic (~402 MB).
        installed.sort_by_key(|(id, bytes)| {
            let is_preferred =
                annotator_cfg.preferred_dictionary_id.as_deref() == Some(id.as_str());
            (!is_preferred, *bytes)
        });

        for (asset_id, installed_bytes) in installed {
            if let Some(avail) = available_ram {
                let required = required_free_ram_bytes(&asset_id, installed_bytes);
                if avail < required {
                    continue;
                }
            }
            if self.load_asset(&asset_id).is_ok() {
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

const USER_EDITED_TRANSLATION_PROVIDER_ID: &str = "user-edited";

fn serialize_doc_lines_for_hash(doc: &LyricDocument) -> String {
    doc.lines
        .iter()
        .map(|l| format!("{}:{:?}:{}", l.index, l.start_ms, l.text))
        .collect::<Vec<_>>()
        .join("\n")
}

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
            lyrics_providers: lyrics_types::default_lyrics_providers(),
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

    fn write_tiny_vibrato_dict_file(dest: &std::path::Path) {
        use std::io::Cursor;
        use vibrato::SystemDictionaryBuilder;

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).expect("create assets_dir");
        }
        let dict = SystemDictionaryBuilder::from_readers(
            Cursor::new(
                "運命,1,1,100,名詞,一般,*,*,*,*,運命,ウンメイ,ウンメイ\n\
                 光,1,1,100,名詞,一般,*,*,*,*,光,ヒカリ,ヒカリ\n",
            ),
            Cursor::new("2 2\n0 1 0\n1 0 0\n"),
            Cursor::new("DEFAULT 0 1 0\nKANJI 0 0 2\n0x4E00..0x9FFF KANJI\n"),
            Cursor::new(
                "DEFAULT,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n\
                 KANJI,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n",
            ),
        )
        .expect("build tiny vibrato dict");
        let mut out = fs::File::create(dest).expect("create dict file");
        dict.write(&mut out).expect("write dict binary");
    }

    #[test]
    fn auto_loads_on_cache_miss_skips_on_cache_hit_and_unloads_after_idle_timeout() {
        use crate::assets::{ASSET_ID_JA_IPADIC, ASSET_ID_JA_UNIDIC};
        use crate::media_sync::MockClock;

        let dir = tempdir().expect("create tempdir");
        let mut cfg = sample_config(dir.path());
        cfg.annotator.idle_unload_secs = 300;
        cfg.annotator.auto_load_on_japanese_track = true;

        // Pre-install a lightweight IPADIC dictionary file on disk (initially unloaded).
        let ipadic_path = dir.path().join("assets").join("ipadic-mecab-2_7_0.dic.zst");
        write_tiny_vibrato_dict_file(&ipadic_path);

        let clock = Arc::new(MockClock::new(1_000_000));
        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::with_clock(cfg, listener, clock.clone(), 0).expect("init");

        assert!(!engine.ja_annotator().is_loaded());

        // 1. Non-Japanese track must NEVER load the Japanese dictionary.
        let en_track = TrackIdentity {
            title: "Hello".to_string(),
            artist: "World".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let en_doc = engine
            .import_manual_lyrics(&en_track, "[00:01.00]Hello world")
            .expect("import en");
        let en_res = engine.annotate_lyrics(&en_doc).expect("annotate en");
        assert_eq!(en_res.status, AnnotationStatus::NotApplicable);
        assert!(!engine.ja_annotator().is_loaded());

        // 2. First uncached Japanese track auto-loads IPADIC and annotates.
        let ja_track_1 = TrackIdentity {
            title: "Unmei".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let mut ja_doc_1 = engine
            .import_manual_lyrics(&ja_track_1, "[00:01.00]運命")
            .expect("import ja 1");
        ja_doc_1.language_hint = Some("ja".to_string());

        let res_1 = engine.annotate_lyrics(&ja_doc_1).expect("annotate ja 1");
        assert_eq!(res_1.status, AnnotationStatus::Ready);
        assert_eq!(res_1.lines[0].full_romaji, "unmei");
        assert_eq!(
            engine.ja_annotator().loaded_asset_id().as_deref(),
            Some(ASSET_ID_JA_IPADIC)
        );

        // 3. Before 300s elapses, `unload_if_idle` keeps the dictionary warm.
        clock.advance(299_000);
        assert!(!engine.unload_if_idle().expect("idle check before timeout"));
        assert!(engine.ja_annotator().is_loaded());

        // 4. At 300s idle, `unload_if_idle` automatically releases RAM and resets asset state.
        clock.advance(1_000);
        assert!(engine.unload_if_idle().expect("idle check at timeout"));
        assert!(!engine.ja_annotator().is_loaded());
        let assets = engine.list_assets().expect("list assets");
        let ipadic = assets
            .iter()
            .find(|a| a.id == ASSET_ID_JA_IPADIC)
            .expect("ipadic entry");
        assert!(matches!(ipadic.state, AssetState::Installed { .. }));

        // 5. Replaying the same cached Japanese track hits `cache.db` WITHOUT reloading RAM!
        let cached_res = engine
            .annotate_lyrics(&ja_doc_1)
            .expect("annotate cached ja 1");
        assert_eq!(cached_res.status, AnnotationStatus::Ready);
        assert_eq!(cached_res.lines[0].full_romaji, "unmei");
        assert!(!engine.ja_annotator().is_loaded());

        // 6. A new uncached Japanese track auto-loads IPADIC again.
        let ja_track_2 = TrackIdentity {
            title: "Hikari".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let mut ja_doc_2 = engine
            .import_manual_lyrics(&ja_track_2, "[00:01.00]光")
            .expect("import ja 2");
        ja_doc_2.language_hint = Some("ja".to_string());
        let res_2 = engine.annotate_lyrics(&ja_doc_2).expect("annotate ja 2");
        assert_eq!(res_2.status, AnnotationStatus::Ready);
        assert_eq!(res_2.lines[0].full_romaji, "hikari");
        assert!(engine.ja_annotator().is_loaded());

        // 7. Setting `idle_unload_secs = 0` disables idle auto-unload indefinitely.
        let mut updated_cfg = engine.config().expect("cfg").annotator;
        updated_cfg.idle_unload_secs = 0;
        engine
            .update_annotator_config(updated_cfg)
            .expect("disable idle unload");
        clock.advance(3_600_000);
        assert!(!engine.unload_if_idle().expect("disabled idle unload"));
        assert!(engine.ja_annotator().is_loaded());

        // 8. Switching preferred dictionary unloads the previous one cleanly.
        let mut switch_cfg = engine.config().expect("cfg").annotator;
        switch_cfg.preferred_dictionary_id = Some(ASSET_ID_JA_UNIDIC.to_string());
        engine
            .update_annotator_config(switch_cfg)
            .expect("switch preferred");
        assert!(!engine.ja_annotator().is_loaded());
    }

    #[test]
    fn memory_budget_falls_back_to_lightweight_dictionary_and_degrades_on_low_ram() {
        use std::sync::atomic::{AtomicU64, Ordering};

        use crate::assets::{ASSET_ID_JA_IPADIC, ASSET_ID_JA_UNIDIC};
        use crate::media_sync::MockClock;

        let dir = tempdir().expect("create tempdir");
        let mut cfg = sample_config(dir.path());
        cfg.annotator.preferred_dictionary_id = Some(ASSET_ID_JA_UNIDIC.to_string());

        // Install both IPADIC and UniDic files on disk.
        write_tiny_vibrato_dict_file(&dir.path().join("assets").join("ipadic-mecab-2_7_0.dic.zst"));
        write_tiny_vibrato_dict_file(&dir.path().join("assets").join("unidic-cwj-3_1_1.dic.zst"));

        let avail_ram = Arc::new(AtomicU64::new(500 * 1024 * 1024)); // 500 MB free
        let avail_clone = avail_ram.clone();

        let clock = Arc::new(MockClock::new(2_000_000));
        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::with_clock(cfg, listener, clock, 0).expect("init");
        engine
            .set_available_ram_provider(Arc::new(move || Some(avail_clone.load(Ordering::Relaxed))))
            .expect("set ram provider");

        // 500 MB free is below UniDic's 2.5 GB threshold, so engine safely falls back to IPADIC!
        let track_1 = TrackIdentity {
            title: "Fallback".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let mut doc_1 = engine
            .import_manual_lyrics(&track_1, "[00:01.00]運命")
            .expect("import 1");
        doc_1.language_hint = Some("ja".to_string());

        let res_1 = engine.annotate_lyrics(&doc_1).expect("annotate fallback");
        assert_eq!(res_1.status, AnnotationStatus::Ready);
        assert_eq!(
            engine.ja_annotator().loaded_asset_id().as_deref(),
            Some(ASSET_ID_JA_IPADIC)
        );

        // Now drop available RAM to 50 MB (below IPADIC's 200 MB threshold) and unload.
        engine.on_memory_pressure().expect("unload");
        avail_ram.store(50 * 1024 * 1024, Ordering::Relaxed);

        let track_2 = TrackIdentity {
            title: "LowRam".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: None,
            source_app: "spotify".to_string(),
        };
        let mut doc_2 = engine
            .import_manual_lyrics(&track_2, "[00:01.00]光")
            .expect("import 2");
        doc_2.language_hint = Some("ja".to_string());

        let res_2 = engine.annotate_lyrics(&doc_2).expect("annotate low ram");
        assert_eq!(res_2.status, AnnotationStatus::DictionaryNotReady);
        assert!(!engine.ja_annotator().is_loaded());
    }

    #[test]
    fn user_line_corrections_override_llm_survive_clear_cache_fork_text_and_reset() {
        use lyrics_types::{AnnotationSource, PlaybackStatus};

        let dir = tempdir().expect("create tempdir");
        let ipadic_path = dir.path().join("assets").join("ipadic-mecab-2_7_0.dic.zst");
        write_tiny_vibrato_dict_file(&ipadic_path);

        let listener = Arc::new(RecordingListener::new());
        let engine = LyricsEngine::new(sample_config(dir.path()), listener).expect("init engine");
        engine
            .load_asset(crate::assets::ASSET_ID_JA_IPADIC)
            .expect("load tiny dict");

        let track = TrackIdentity {
            title: "Unmei".to_string(),
            artist: "Test".to_string(),
            album: None,
            duration_ms: Some(120_000),
            source_app: "spotify".to_string(),
        };
        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track.clone()),
                status: PlaybackStatus::Playing,
                position_ms: 1_000,
                playback_rate: 1.0,
                captured_at_ms: 1_000,
            })
            .expect("set active track");

        let mut doc = engine
            .import_manual_lyrics(&track, "[00:01.00]運命\n[00:05.00]光")
            .expect("import lyrics");
        doc.language_hint = Some("ja".to_string());

        // 1. Offline baseline (`うんめい` / `ひかり`).
        let offline = engine.annotate_lyrics(&doc).expect("offline annotate");
        assert_eq!(offline.lines[0].source, AnnotationSource::Offline);
        assert_eq!(offline.lines[0].full_romaji, "unmei");

        // 2. User edits Furigana + Custom Romaji + Translation on line 0.
        let corrected_doc = engine
            .apply_line_correction(
                &doc,
                &LineCorrectionRequest {
                    track: track.clone(),
                    lyric_doc_id: doc.id.clone(),
                    line_index: 0,
                    new_text: None,
                    segments: Some(vec![RubySegment {
                        surface: "運命".to_string(),
                        furigana: Some("さだめ".to_string()),
                        romaji: String::new(),
                        is_kanji: true,
                    }]),
                    custom_romaji: Some("sa-da-me".to_string()),
                    translation: Some("宿命".to_string()),
                },
            )
            .expect("apply user correction");
        assert_eq!(corrected_doc.id, doc.id);
        assert_eq!(
            engine
                .list_user_override_lines(&doc.id)
                .expect("list overrides"),
            vec![0]
        );

        let ann_after_user = engine.annotate_lyrics(&doc).expect("annotate after user");
        assert_eq!(ann_after_user.lines[0].source, AnnotationSource::UserEdited);
        assert_eq!(
            ann_after_user.lines[0].segments[0].furigana.as_deref(),
            Some("さだめ")
        );
        assert_eq!(ann_after_user.lines[0].full_romaji, "sa-da-me");

        // 3. Late LLM override MUST NOT overwrite `UserEdited` line 0!
        let llm_overrides = vec![LineRubyOverride {
            line_index: 0,
            segments: vec![RubySegment {
                surface: "運命".to_string(),
                furigana: Some("うんめい".to_string()),
                romaji: String::new(),
                is_kanji: true,
            }],
        }];
        let after_llm = engine
            .apply_llm_ruby_overrides(&doc, &llm_overrides)
            .expect("late llm override");
        assert_eq!(after_llm.lines[0].source, AnnotationSource::UserEdited);
        assert_eq!(after_llm.lines[0].full_romaji, "sa-da-me");

        // 4. Clearing ALL disposable caches MUST preserve user overrides in `userdata.db`!
        engine
            .clear_cache(CacheScope::All)
            .expect("clear all caches");
        let after_clear = engine
            .annotate_lyrics(&doc)
            .expect("annotate after clear cache");
        assert_eq!(after_clear.lines[0].source, AnnotationSource::UserEdited);
        assert_eq!(after_clear.lines[0].full_romaji, "sa-da-me");
        let tr_after_clear = engine
            .refresh_translation_view(&doc)
            .expect("refresh translation")
            .expect("user translation survives clear_cache");
        assert_eq!(
            tr_after_clear.provider_id,
            USER_EDITED_TRANSLATION_PROVIDER_ID
        );
        assert_eq!(tr_after_clear.lines[0].text, "宿命");

        // 5. Editing line 1's lyric text forks into `manual_lyrics` while preserving line 0 overrides!
        let forked = engine
            .apply_line_correction(
                &doc,
                &LineCorrectionRequest {
                    track: track.clone(),
                    lyric_doc_id: doc.id.clone(),
                    line_index: 1,
                    new_text: Some("運命".to_string()),
                    segments: None,
                    custom_romaji: None,
                    translation: None,
                },
            )
            .expect("fork lyric text");
        assert_ne!(forked.id, doc.id);
        assert_eq!(forked.source_provider, MANUAL_PROVIDER_ID);
        assert_eq!(forked.lines[1].text, "運命");
        assert_eq!(forked.lines[1].start_ms, Some(5_000));

        let ann_forked = engine.annotate_lyrics(&forked).expect("annotate forked");
        assert_eq!(ann_forked.lines[0].source, AnnotationSource::UserEdited);
        assert_eq!(ann_forked.lines[0].full_romaji, "sa-da-me");
        assert_eq!(ann_forked.lines[1].source, AnnotationSource::Offline);
        assert_eq!(ann_forked.lines[1].full_romaji, "unmei");

        // 6. Resetting line 0 restores offline baseline and clears user translation.
        engine
            .reset_line_overrides(&forked, 0)
            .expect("reset line 0");
        let ann_reset = engine.annotate_lyrics(&forked).expect("annotate reset");
        assert_eq!(ann_reset.lines[0].source, AnnotationSource::Offline);
        assert_eq!(ann_reset.lines[0].full_romaji, "unmei");
        assert!(engine
            .refresh_translation_view(&forked)
            .expect("refresh translation after reset")
            .is_none());
        assert!(engine
            .list_user_override_lines(&forked.id)
            .expect("list overrides after reset")
            .is_empty());
    }
}
