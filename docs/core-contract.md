# LyricsAnywhere Core Interface Contract & Module Boundaries (v1)

> Language: **English** | [简体中文](core-contract.zh-CN.md)
> **Contract Version**: `CONTRACT_SCHEMA_VERSION = 1`
> **Source of Truth**: `core/lyrics-types/src/`
> This document specifies the responsibilities, trait boundaries, and cross-platform Input/Output contracts of every decoupled module inside `lyrics-core` for Tauri v2 and Android UniFFI consumers.

---

## 1. Cross-Platform FFI & Serialization Compatibility Rules

1. **Flat Data Structures**: Public DTOs may only use plain `struct`/`enum` types composed of fixed-width primitives (`bool`, `u16`, `u32`, `u64`, `i64`, `f32`, `f64`, `String`, `Vec<T>`, `Option<T>`). Never expose `usize`/`isize`, generic parameters, lifetimes, or third-party error types across boundaries.
2. **Consistent JSON Wire Format**: All DTOs derive `Serialize, Deserialize` using `camelCase` field names and explicit tagged enums (`#[serde(tag = "...", content = "...")]` or `#[serde(tag = "...")]`) for unambiguous TypeScript / Kotlin / Rust interop.
3. **Unified Time Representation**:
   - Wall-clock timestamps (`captured_at_ms`, `updated_at_ms`): UTC epoch milliseconds (`i64`).
   - Intra-track positions & durations (`position_ms`, `duration_ms`, `start_ms`, `end_ms`): non-negative milliseconds (`u64`).
   - User timing offsets (`offset_ms`, `delta_ms`): signed milliseconds (`i64`; positive shifts lyrics earlier, negative delays lyrics).
4. **Unified Error Boundary**: All fallible APIs return `CoreResult<T>` (`Result<T, CoreError>`), where `CoreError` carries `{ code: ErrorCode, message: String, retryable: bool, detail: Option<String> }` with English diagnostic text and zero leaked secrets.
5. **Forward-Compatible Schema Evolution**: Never remove or rename fields within a major schema version; all new fields must be `Option<T>` or carry `#[serde(default)]`.

---

## 2. Module Decoupling & I/O Matrix

```text
[ Platform Shell: Tauri v2 / Android Kotlin ]
          │  Commands (EngineApi)          ▲ Events (CoreEventListener)
          ▼                                │
┌──────────────────────────────────────────────────────────┐
│                 facade (LyricsEngine)                    │
│   Lifecycle · CancellationToken race guard · Routing     │
└───┬──────────┬──────────┬──────────┬──────────┬──────────┘
    ▼          ▼          ▼          ▼          ▼
media_sync   lyrics   ja_annotator  assets  ai_service (translator + llm)
    │          │          │          │          │
    └──────────┴────┬─────┴──────────┴────┬─────┘
                    ▼                     ▼
       storage (cache.db + userdata.db)  net (HttpClient + Proxy)
```

---

### Module 1: `lyrics-types` (Shared Contract Layer)
- **Responsibility**: Central definitions for all cross-module and cross-platform DTOs, configs, errors, and events. Zero network/SQLite/NLP dependencies.
- **Files**:
  - `error.rs`: `ErrorCode`, `CoreError`, `CoreResult<T>`
  - `config.rs`: `StoragePaths`, `StorageStats`, `CacheScope`, `ProxyScheme`, `ProxyConfig`, `NetConfig`, `AnnotatorConfig`, `CoreConfig`
  - `media.rs`: `TrackIdentity`, `PlaybackStatus`, `MediaPlaybackInput`, `SyncSnapshot`
  - `lyrics.rs`: `WordTiming`, `LyricLine`, `LyricDocument`, `LyricsQuery`, `ManualSearchQuery`, `LyricsSearchCandidate`
  - `ja.rs`: `RomajiStyle`, `AnnotationSource`, `AnnotationStatus`, `RubySegment`, `AnnotatedLine`, `LineRubyOverride`, `AnnotationResult`
  - `ai.rs`: `TranslatorConfig`, `IndexedText`, `TranslateRequest`, `TranslatedLine`, `TranslationResult`, `LlmKind`, `LlmProfile`, `ExplainLineRequest`, `VocabItem`, `GrammarPoint`, `LineExplanation`
  - `asset.rs`: `AssetKind`, `AssetState`, `AssetDescriptor`
  - `event.rs`: `CoreEvent`

---

### Module 2: `net` (Unified Network & Proxy Layer)
- **Responsibility**: Sole outbound HTTP client factory managing connection pooling, timeouts, backoff retries, `User-Agent`, and live proxy hot-reloading.
- **Core Interface**:
  - `NetClient::new(config: NetConfig) -> CoreResult<Self>`
  - `update_config(&self, config: NetConfig) -> CoreResult<()>` (atomic hot-swap of underlying client)
  - `test_connectivity(&self, target_url: &str) -> CoreResult<u64>` (returns latency in ms)
- **Inputs**: `NetConfig` (`ProxyConfig`: `Direct` / `System` / `Custom { scheme, host, port, username, password }`)
- **Outputs**: Managed HTTP client reused by `lyrics`, `assets`, `translator`, and `llm`.

---

### Module 3: `storage` (Dual-DB Persistence Layer)
- **Responsibility**: Manages two physically isolated SQLite databases under platform-injected `StoragePaths` plus directory size accounting.
- **Physical Layout**:
  1. `CacheStore` → `{cache_dir}/cache.db`
     - Tables: `cached_lyrics`, `cached_annotations`, `cached_translations`, `cached_explanations`
     - **Resilience Requirement**: If `cache.db` is wiped externally (e.g., Android system "Clear Cache"), automatically recreate empty tables and return Cache Miss without failing.
  2. `UserDataStore` → `{data_dir}/userdata.db`
     - Tables: `track_preferences` (`offset_ms`, bound lyrics source ID), `manual_lyrics` (user-imported `.lrc`), `saved_notes` (optional vocabulary bookmarks)
     - **Zero Cross-DB Foreign Keys**: Correlated purely via logical `track_fingerprint`.
- **Inputs/Outputs**: Typed CRUD by `track_fingerprint` / `lyric_doc_id`, `clear_cache(CacheScope)`, and `StorageStats { cache_bytes, userdata_bytes, assets_bytes }`.

---

### Module 4: `assets` (Large Asset Lifecycle Manager)
- **Responsibility**: End-to-end management of downloadable large files (e.g., `vibrato` UniDic dictionaries): download, verify, hot-load, unload from RAM, and uninstall from disk.
- **State Machine**:
  `NotInstalled` ⇄ `Downloading` → `Verifying` → `Installed` ⇄ `Loading` ⇄ `Loaded`
- **Inputs**:
  - `list_assets() -> Vec<AssetDescriptor>`
  - `download_asset(asset_id, cancel_token)` (downloads via `net` proxy to `cache_dir/*.part` → verifies SHA-256 → atomically renames into `assets_dir`)
  - `import_local_asset(asset_id, src_path)`
  - `uninstall_asset(asset_id)` (**strict ordering**: invoke memory unload hook first to release file handles/locks on Windows, then remove disk file)
- **Outputs**: Emits `CoreEvent::AssetDownloadProgress` and `CoreEvent::AssetStateChanged`.

---

### Module 5: `media_sync` (Media Ingestion & Timeline Sync Engine)
- **Responsibility**: Consumes `MediaPlaybackInput` from host OS sessions, debounces rapid track skips, interpolates playback position on a monotonic clock, applies per-track offsets, and binary-searches the active lyric line.
- **Inputs**: `MediaPlaybackInput`, active `LyricDocument`, `offset_ms` / `delta_ms`, current timestamp `now_ms`.
- **Sync Formula**:
  - Playing: `effective_pos_ms = base_pos_ms + ((now_ms - base_captured_at_ms) as f64 * playback_rate) as i64 + offset_ms`
  - Paused/Stopped: `effective_pos_ms = base_pos_ms + offset_ms`
- **Outputs**: `SyncSnapshot` and `TrackChanged` notifications.

---

### Module 6: `lyrics` (Multi-Level Lyrics Search & LRC Parser)
- **Responsibility**: Metadata normalization, track fingerprinting, waterfall provider dispatch, and LRC / enhanced word-level LRC / plain-text parsing.
- **Provider Trait**:
  ```rust
  #[async_trait]
  pub trait LyricProvider: Send + Sync {
      fn id(&self) -> &'static str;
      fn priority(&self) -> u32;
      async fn fetch_best(&self, query: &LyricsQuery, cancel: CancellationToken) -> CoreResult<Option<LyricDocument>>;
      async fn search(&self, query: &ManualSearchQuery, cancel: CancellationToken) -> CoreResult<Vec<LyricsSearchCandidate>>;
  }
  ```
- **Waterfall Priority**:
  - L0: Local `userdata.db` (manual `.lrc`) → `cache.db` (unless `force_refresh = true`)
  - L1: `LrclibProvider` (exact match by normalized metadata + duration → fuzzy search fallback)
  - L2: Pluggable extension slots
- **Inputs/Outputs**: `LyricsQuery` / `ManualSearchQuery` / raw `.lrc` → `LyricDocument` / `Vec<LyricsSearchCandidate>`.

---

### Module 7: `ja_annotator` (Japanese Morphological Analysis & Ruby Alignment)
- **Responsibility**: Offline morphological tokenization (Vibrato + IPADIC/UniDic, `.dic` and `.dic.zst`) producing Kanji-aligned Furigana (`RubySegment`) and Hepburn/Kunrei Romaji; supports hot dictionary load/unload, memory-pressure release, and three-tier Ateji override merging.
- **Priority & Merge Rule (Frozen)**:
  1. Strict priority hierarchy: `UserEdited > LlmRefined > Offline`.
  2. Progressive two-stage flow: `Offline` renders instantaneously (zero latency), while `LlmRefined` overlays only differing Ateji lines asynchronously.
  3. Safety checks: strict surface conservation (`concat(segments[].surface) == original_line.text`, discarding hallucinated patches safely) and uniform Core-side Romaji recomputation.
  4. **Single Frontend Switch**: `CoreConfig.annotator.enable_llm_refinement` is the sole authoritative switch exposed to UI settings (hot-updatable via `update_annotator_config`). Offline baselines and LLM-refined overlays are cached under separate keys in `cache.db`, allowing instant toggling without re-tokenization or extra network calls.
- **Lifecycle Interface**:
  - `load_from_file(asset_id, dict_path: &Path) -> CoreResult<()>`
  - `unload() -> CoreResult<Option<String>>` (drops internal tokenizer to reclaim RAM and file handles)
  - `is_loaded() -> bool`
- **Inputs/Outputs**: `&LyricDocument`, `RomajiStyle`, optional `&[LineRubyOverride]` → `AnnotationResult` (gracefully degrades to `AnnotationStatus::DictionaryNotReady` when unloaded, or `AnnotationStatus::NotApplicable` on non-Japanese tracks).

---

### Module 8: `translator` (Third-Party Translation Adapters)
- **Responsibility**: Whole-song contextual batch translation abstracting both traditional MT APIs and LLM batch translation. `LlmBatchTranslator` owns its own prompts and delegates raw wire transport to `llm::LlmProvider`.
- **Provider Trait**:
  ```rust
  #[async_trait]
  pub trait TranslationProvider: Send + Sync {
      fn id(&self) -> &str;
      async fn translate_batch(&self, req: &TranslateRequest, include_ruby_refinement: bool, cancel: &CancellationToken) -> CoreResult<TranslationResult>;
  }
  ```
- **Implemented Adapters**: `LlmBatchTranslator` (line-indexed JSON + alignment validation + optional Ateji `ruby_overrides` driven by `CoreConfig.annotator.enable_llm_refinement`), `AzureTranslator`, `GoogleTranslator`, `DeepLTranslator`, `CustomHttpTranslator`, plus standalone `refine_ateji_with_llm` (Kanji lines only).
- **Inputs/Outputs**: `TranslateRequest` → `TranslationResult` (cached in `cache.db`; automatically triggers `apply_llm_ruby_overrides` via `LyricsEngine` when `enable_llm_refinement == true`).

---

### Module 9: `llm` (Pure-Protocol LLM Adapters & On-Demand Line Explainer)
- **Strict Layering**:
  - `llm::provider` (`LlmProvider`): **Pure protocol transport** (`OpenAiCompatible`, `GeminiNative`, `Anthropic` with incremental SSE streaming via `NetClient`). Contains zero lyrics or translation prompts.
  - `llm::explainer` (`LyricExplainer`): **Strictly on-demand** single-line grammar & vocabulary breakdown triggered only when the user selects a lyric line (`ExplainLineRequest`), caching results in `cache.db` with graceful Markdown fallback.
- **Provider Trait**:
  ```rust
  #[async_trait]
  pub trait LlmProvider: Send + Sync {
      fn profile_id(&self) -> &str;
      fn model(&self) -> &str;
      async fn complete_text(&self, req: &LlmCompletionRequest, cancel: &CancellationToken) -> CoreResult<String>;
      async fn stream_text(&self, req: &LlmCompletionRequest, on_chunk: StreamChunkCallback, cancel: &CancellationToken) -> CoreResult<String>;
  }
  ```
- **Inputs/Outputs**: `LlmProfile` + `ExplainLineRequest` (with `prev_lines`/`next_lines` context) → `CoreEvent::ExplainStreamChunk` stream + cached `LineExplanation`.

---

### Module 10: `facade` (`LyricsEngine`) & `lyrics-ffi` (Android UniFFI Export)
- **Responsibility**: Single orchestration entry point owning the per-track `CancellationToken` race guard (`run_track_pipeline` + automatic cancel on rapid skip), event fan-out, and `on_memory_pressure()` hook (linked to Android `onTrimMemory`).
- **Lifecycle**:
  1. `LyricsEngine::new(config: CoreConfig, listener: Arc<dyn CoreEventListener>)`
  2. Accepts platform commands (`update_media_state`, `tick_sync`, `adjust_offset`, `set_offset`, `fetch_lyrics`, `search_lyrics_manual`, `select_lyrics_candidate`, `import_manual_lyrics`, `annotate_lyrics`, `apply_llm_ruby_overrides`, `translate_lyrics`, `refine_japanese_annotations`, `explain_line`, `update_network_config`, `test_connectivity`, `update_annotator_config`, `update_llm_profiles`, `update_active_translator`, `download_asset`, `load_asset`, `unload_asset`, `uninstall_asset`, `storage_stats`, `clear_cache`, `on_memory_pressure`, `run_track_pipeline`, etc.)
  3. Pushes asynchronous updates via `CoreEventListener::on_event(CoreEvent)`.
- **Android Kotlin Bindings (`core/lyrics-ffi`)**:
  - Exports `FfiLyricsEngine` (owning an embedded multi-threaded Tokio runtime), `FfiEventListener` (`on_event_json`), `FfiStorageStats`, `FfiError`, and `contract_schema_version()`.
  - Generate Kotlin bindings via:
    ```bash
    cargo build -p lyrics-ffi
    cargo run -p lyrics-ffi --bin uniffi-bindgen -- generate \
      --library target/debug/liblyrics_ffi.so \
      --language kotlin \
      --out-dir android/bindings
    ```
