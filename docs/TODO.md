# LyricsAnywhere Development Roadmap & Live TODO

> Language: **English** | [简体中文](TODO.zh-CN.md)
> **Last Updated**: 2026-12-30
> **Active Milestone**: `Phase 2.5: Post-v0.2.0 Desktop & Core Enhancements` *(Phase 1 Rust Core M0–M6 tagged `core-v0.1.0`; Phase 2 Windows 11 & Linux Desktop released as `v0.2.0`)*
> **Active Branch**: `main`
> **Rust Environment**: `conda activate lyrics-anywhere` (`rustc 1.100.1` / `cargo 1.100.1` / `clippy 0.1.100` / `rustfmt 1.11.0`)

---

## Quick Handoff Guide (Required for Multi-Agent / New Sessions)

1. Read [docs/PRD-and-standards.md](PRD-and-standards.md) and [docs/core-contract.md](core-contract.md) first.
2. **Mandatory Language Rules**:
   - All source code comments, doc comments, logs, and error messages **must be in English**.
   - Every Markdown document update must keep **both** English (`*.md`) and Simplified Chinese (`*.zh-CN.md`) files synchronized in the same commit.
3. Branch off `main` for every task (e.g., `feat/core-net-proxy`), push the branch to GitHub (`git push -u origin <branch>`), merge into `main` using `--no-ff` after passing all checks, and **retain the branch on GitHub** for full traceability.
4. Pre-commit verification gate:
   ```bash
   conda activate lyrics-anywhere
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
5. Update checkboxes and the **Handoff Log** in both `docs/TODO.md` and `docs/TODO.zh-CN.md` before committing.

---

## Phase 1: Rust Core Engine (M0 – M6)

### M0: Repository Skeleton, Toolchain Setup & v1 Contract Freeze (Completed)
- [x] Finalize module decoupling, cross-platform I/O standards, dual-DB three-directory storage, and large asset lifecycle design
- [x] Provision Conda Rust environment (`lyrics-anywhere`) and verify `rustc` / `cargo` / `clippy` / `rustfmt`
- [x] Author synchronized bilingual engineering docs (`README`, `docs/PRD-and-standards`, `docs/core-contract`, `docs/TODO`)
- [x] Initialize Cargo Workspace (`core/lyrics-types`, `core/lyrics-core`, `core/lyrics-ffi`, `core/lyrics-cli`)
- [x] Implement `lyrics-types` v1 DTOs, error codes, events, and JSON serialization compatibility tests
- [x] Scaffold `lyrics-core` / `lyrics-ffi` / `lyrics-cli` & CI workflow; pass `fmt`, `clippy -D warnings`, and `test`
- [x] Standardize default branch to `main`, commit M0, and push to GitHub `origin`
- [x] Adopt official GNU GPLv3 (`GPL-3.0-only`) `LICENSE` and enable remote branch retention for traceability

### M1: Unified Network Proxy (`net`) & Dual-DB Storage (`storage`) (Completed)
- [x] Branch `feat/core-net-proxy`: implement `NetClient` (`Direct` / `System` / `HTTP` / `HTTPS` / `SOCKS5` proxy, timeouts, retries, hot reload, connectivity probe)
- [x] Branch `feat/core-storage-dual-db`: implement `CacheStore` (`cache.db`) and `UserDataStore` (`userdata.db`) with versioned SQLite schema migrations
- [x] Implement `StorageStats` calculation and `clear_cache(CacheScope)`
- [x] Resilience test: physically delete `cache.db` (simulating Android "Clear Cache") and verify automatic rebuild with zero impact on `userdata.db`

### M2: Multi-Level Lyrics Search & LRC Parser (`lyrics`) (Completed)
- [x] Branch `feat/core-lyrics-lrclib`: implement metadata normalizer (strip Remastered / feat / fullwidth normalization) and `TrackFingerprint`
- [x] Implement LRC parser (standard LRC, multi-timestamp lines, enhanced word-level LRC, dual-language merging, plain-text fallback)
- [x] Implement `LrclibProvider` (exact match + fuzzy search fallback) and L0→L1→L2 waterfall pipeline
- [x] Support manual `.lrc` import and manual keyword candidate search

### M3: Media Playback Ingestion & Timeline Sync (`media_sync`) (Completed)
- [x] Branch `feat/core-media-sync`: implement track-change debouncing, monotonic clock interpolation, playback rate / pause / seek calibration
- [x] Implement binary search for active lyric line and normalized intra-line progress
- [x] Integrate `UserDataStore` for persistent per-track `offset_ms` adjustments
- [x] Add deterministic Mock Clock unit tests verifying sync accuracy `< 20ms`

### M4: Large Asset Lifecycle (`assets`) & Japanese Annotator (`ja_annotator`) (Completed)
- [x] Branch `feat/core-assets-manager`: implement asset registry, proxy-aware resumable download (progress events + cancellation), SHA-256 verification, atomic install, and local file import
- [x] Implement Windows-safe `unload → delete` uninstall flow
- [x] Branch `feat/core-ja-annotator`: integrate `vibrato` + UniDic compressed dictionary with hot load/unload and graceful degradation when unloaded
- [x] Implement Kanji/okurigana splitting for accurate Ruby alignment and Modified Hepburn Romaji conversion
- [x] Implement LLM Ateji reading override merging and unit tests

### M5: Third-Party Translation (`translator`) & LLM Line Explainer (`llm`) (Completed)
- [x] Branch `feat/core-llm-provider`: implement `OpenAiCompatibleProvider` (ChatGPT / DeepSeek / Ollama / etc.) and `GeminiNativeProvider` with SSE streaming
- [x] Implement `LyricExplainer` (contextual prompt with surrounding lines, streaming chunks, structured output & caching)
- [x] Branch `feat/core-translator`: implement `LlmBatchTranslator` (whole-song contextual JSON translation, line-count validation, optional Ateji overrides)
- [x] Implement traditional MT adapters (Azure / Google / DeepL / Custom HTTP) with WireMock integration tests

### M6: `LyricsEngine` Facade, CLI Verification & UniFFI Export (Completed)
- [x] Branch `feat/core-facade-ffi`: wire all modules in `LyricsEngine` with rapid-skip `CancellationToken` race protection
- [x] Expose `on_memory_pressure()` hook to unload large dictionaries under memory pressure
- [x] Expand `lyrics-cli` for full end-to-end verification (media sync → search → annotate → translate → explain → proxy switch → cache clear)
- [x] Configure UniFFI bindings in `lyrics-ffi` and verify generated Kotlin bindings compile cleanly
- [x] Tag release `core-v0.1.0`

---

## Phase 2: Desktop App — Tauri v2 + Svelte 5 (Completed — Released `v0.2.0`)
- [x] Freeze cross-platform client bridge contract & playback/pause/track-switch sequence models (`docs/client-bridge-contract.md`) and Windows 11 Tauri v2 + Svelte 5 spec (`docs/platforms/windows.md`)
- [x] Initialize `desktop/` Tauri v2 + Svelte 5 + Vite + TypeScript project linking directly to `core/lyrics-core` (with `mockBridge.ts` for parallel UI development) and document Ubuntu 26.04 LTS (`x86_64`) setup (`docs/platforms/linux.md`)
- [x] Windows 11: WinRT GSMTC listener (4-tier multi-player priority & ad filter) + transparent always-on-top click-through overlay + localized tray & global hotkeys + Credential Manager + single-instance guard + NSIS packaging (`tauri.windows.conf.json`, `v0.2.0`)
- [x] Linux (L0/L1): Ubuntu 26.04 LTS baseline verified + D-Bus MPRIS2 listener (`zbus`, multi-player priority, Spotify Snap `mpris:length` & dirty-position guard, `feat/desktop-linux-mpris`)
- [x] Linux (L2): Linux Secret Service credential store (`platform/linux/credential_store.rs` via `keyring` `sync-secret-service` + `crypto-rust`, `feat/desktop-linux-secrets`)
- [x] Linux (L3-A): Overlay click-through fix (GTK3 `GtkWidget` + GDK empty `cairo::Region`, re-applied on show) + XDG Desktop Portal `GlobalShortcuts` (`Registry.Register` + `ListShortcuts`/`BindShortcuts`/`Activated`, `feat/desktop-linux-overlay`)
- [x] Linux (L3-B): Companion minimal GNOME Shell 46–50 extension (`desktop/linux-gnome-extension/`, auto always-on-top + optional all-workspaces toggle in `prefs.js` + GSettings schema + CI validation, `feat/desktop-linux-gnome-extension`)
- [x] Linux (L4): End-to-end Ubuntu verification, `.deb` / `.AppImage` packaging (`tauri.linux.conf.json`), standalone GNOME extension archive (`pack.sh`), and Draft GitHub Release workflow (`.github/workflows/release.yml`, `feat/desktop-linux-packaging`)
- [x] Settings UI (proxy config, OS keychain API key storage, Asset Manager download/load/unload UI, storage breakdown & clear cache)
- [x] Side-drawer card UI for streaming LLM line explanations
- [x] Desktop UI redesign (Option A Fluent 2 × Linear/Apple minimal tokens, fixed-viewport split App Shell, floating toasts & hover overlay capsule, graceful quit & zh-CN/ja/en i18n)
- [x] Cross-platform external custom overlay CSS (`data_dir/custom-overlay.css` loader + 2 s live hot-reload watcher + `@layer la-overlay-defaults` + CSS variables + stable `.la-*` selectors + bilingual guide `docs/overlay-css-customization(.zh-CN).md`, `feat/desktop-custom-overlay-css`)

## Phase 2.5: Post-v0.2.0 Enhancements (Ordered by Implementation Difficulty & Effort)

> **Execution Order Rationale**: Ordered from highest immediate reuse of existing `lyrics-core` foundations to deepest cross-layer / multi-platform scope.

### P1 · User Custom Lyrics Import UI *(Completed — Target Bundle: `desktop v0.3.0` / `core v0.2.0` after P1+P2+P3)*
*Implemented on `feat/desktop-manual-lyrics-import-ui`.*
- [x] **Core / Desktop IPC (`core/lyrics-core` & `desktop/src-tauri/src/commands.rs`)**:
  - [x] Upgraded `userdata.db` to schema v2 (idempotent `title`/`artist` metadata columns on `manual_lyrics`) and exposed `preview_manual_lyrics`, `list_manual_lyrics`, and `delete_manual_lyrics` across `UserDataStore` → `LyricsService` → `LyricsEngine` → Tauri commands & `tauriBridge.ts` / `mockBridge.ts`
  - [x] Deleting manual lyrics clears `preferred_provider = "manual"` and immediately triggers a normal L0b/L1/L2 refetch when targeting the active track; pre-importing an offline track persists cleanly without hijacking the currently playing song
  - [x] Added `preview_lyrics` dry-run validation (line count, synced vs. plain detection, sample timestamps, and `[ti:...]`/`[ar:...]` tag extraction) with unit tests
- [x] **Desktop Frontend (`ManualLyricsImportModal.svelte`, `MainApp.svelte` & `i18n/`)**:
  - [x] Added accessible native `<dialog>` **Import Custom Lyrics** modal (`ManualLyricsImportModal.svelte`, supporting `.lrc`/`.txt` picker, drag-and-drop, and direct paste)
  - [x] Auto-populates **Track Title** & **Artist** from active track or embedded `[ti]`/`[ar]` tags while allowing custom Title/Artist entry for offline pre-import
  - [x] Live debounced parse preview (synced badge, line count, formatted sample timestamps), **Manual** badge & one-click **Revert** button on active imported tracks
  - [x] Added **Imported Custom Lyrics** management list inside `Assets & Storage` with full `en`/`zh-CN`/`ja` i18n and zero-warning checks

### P2 · Custom Third-Party Lyrics Providers, Priority Ordering & Adapter Spec *(Completed — Target Bundle: `desktop v0.3.0` / `core v0.2.0` after P1+P2+P3)*
*Implemented on `feat/core-desktop-custom-lyrics-providers`.*
- [x] **Third-Party Lyrics Provider Standard (`docs/lyrics-provider-spec(.zh-CN).md`)**:
  - [x] Froze the open **LyricsAnywhere Custom Lyrics HTTP Protocol v1** (`/v1/match`, `/v1/search`, `/v1/lyrics/{candidateId}`, auth headers, HTTP status semantics, and strict schema validation rules)
  - [x] Added a runnable zero-dependency Python 3 local adapter reference template so users can normalize non-standard upstream APIs locally
- [x] **Contracts & Secret Storage (`core/lyrics-types` & `desktop/src-tauri/src/config_store.rs`)**:
  - [x] Added forward-compatible `LyricsProviderKind`, `LyricsProviderConfig`, and `LyricsProviderTestResult` to `CoreConfig.lyrics_providers` (`#[serde(default = "default_lyrics_providers")]`)
  - [x] Stripped custom provider `apiKey` values from `core-settings.json` and persisted/hydrated them exclusively through OS secure storage (`lyrics-provider:{id}`) with unit tests
- [x] **Core Implementation (`core/lyrics-core/src/lyrics/`)**:
  - [x] Implemented `CustomHttpLyricProvider` routed through `NetClient` (proxy, retries, cancellation, auth headers, strict JSON schema validation) and made `LrclibProvider` priority configurable
  - [x] Added `LyricsEngine::update_lyrics_providers(...)` (atomic waterfall hot-reload) and `LyricsEngine::test_lyrics_provider(...)` (connectivity + schema probe)
  - [x] Added unit tests verifying priority fallback (`404` fallthrough), disabled-provider skipping, search/candidate fetch, and malformed JSON rejection
- [x] **Desktop UI (`MainApp.svelte` → `Proxy & AI Services`)**:
  - [x] Added **Lyrics Sources & Priority** card supporting add/edit/delete custom HTTP providers, built-in LRCLIB & custom toggles, Up/Down priority reordering, and one-click **Test** probing (`en`/`zh-CN`/`ja`)

### P3 · Right-Click User Correction & Persistent Overrides (`userdata.db`) *(Difficulty: ★★★☆☆ · Est. 3–5 days)*
*Existing foundation: `ja_annotator` already models `AnnotationSource::UserEdited` and implements three-tier conservation merging (`UserEdited > LlmRefined > Offline`); `userdata.db` currently stores `track_preferences` and `manual_lyrics` (schema v1).*
- [ ] **Persistent Storage Migration (`core/lyrics-core/src/storage/userdata_store.rs`)**:
  - [ ] Upgrade `USERDATA_SCHEMA_VERSION` from `2` → `3` (idempotent forward migration) adding:
    - `user_annotation_overrides(lyric_doc_id, line_index, segments_json, full_romaji, updated_at_ms)` (`PRIMARY KEY (lyric_doc_id, line_index)`)
    - `user_translation_overrides(lyric_doc_id, target_lang, line_index, text, updated_at_ms)` (`PRIMARY KEY (lyric_doc_id, target_lang, line_index)`)
  - [ ] Keep all user correction tables strictly inside `userdata.db` so `Clear Cache` (`cache.db` wipe) never erases user edits
- [ ] **Core Merge & Override APIs (`core/lyrics-types` & `core/lyrics-core`)**:
  - [ ] Add `UserLineEdit` / `UserAnnotationOverride` / `UserTranslationOverride` DTOs and expose `LyricsEngine` methods: `edit_lyric_line_text`, `save_user_annotation_override`, `save_user_translation_override`, `reset_line_overrides`, and `reset_track_overrides`
  - [ ] **Lyric text edits**: Fork the active `LyricDocument` into `manual_lyrics` (L0a) while preserving timestamps and remapping unchanged line overrides so fixing a typo in one line never resets other lines
  - [ ] **Furigana / Romaji edits**: Validate surface character conservation against the lyric line, auto-recompute Romaji when Furigana changes (while allowing an explicit custom Romaji override), apply as top-priority `UserEdited` layer inside `annotate_lyrics`, and emit `CoreEvent::AnnotationReady`
  - [ ] **Translation edits**: Overlay `user_translation_overrides` onto cached/fresh `TranslationResult` on every load (and emit a user-override `TranslationResult` even when no automated translator is active!)
  - [ ] Add deterministic Core unit tests verifying `UserEdited > LlmRefined > Offline` precedence, cache-wipe survival, and reset restoration
- [ ] **Desktop Context Menu & Editor UI (`desktop/src/windows/main/MainApp.svelte`)**:
  - [ ] Add a clean right-click context menu (`oncontextmenu`) + keyboard-accessible row action button on each lyric line in `Lyrics & AI Explainer`: **Edit Lyric Text**, **Edit Furigana & Romaji**, **Edit Translation**, and **Reset Line Edits**
  - [ ] Build a compact modal/drawer editor with live `<ruby>` preview, segment-by-segment Furigana inputs + optional Romaji override input, and subtle **Edited** indicators on corrected lines (synced immediately to both Main and Overlay windows)

### P4 · Multi-Language Expansion (Bidirectional CN / JP / EN Learning) *(Long-Term · Difficulty: ★★★★☆ · Est. 4–7 days)*
*Existing foundation: Desktop UI already supports `en` / `zh-CN` / `ja` localization, and `CoreConfig.target_lang` already parameterizes translation and explanation output languages.*
- [ ] **Smart Language Detection & Per-Source Routing (`core/lyrics-core`)**:
  - [ ] Upgrade `detect_language_hint` to reliably distinguish `ja`, `zh` (Simplified/Traditional), `en`, and mixed-language lyrics
  - [ ] Add optional per-source-language translation rules (e.g. `ja → zh-CN`, `en → zh-CN`, `zh → en`) and auto-skip translating when source language already matches `target_lang`
- [ ] **Pluggable Multi-Language Annotator Architecture (`core/lyrics-core`)**:
  - [ ] Abstract Japanese-specific annotation behind a shared `LanguageAnnotator` trait so future optional annotators (e.g. Chinese Pinyin / Jyutping romanization, English phonetic/phrase highlights) plug cleanly into the same `AnnotationResult` pipeline and Asset Manager
- [ ] **Language-Aware AI Line Explainer Prompts (`core/lyrics-core/src/llm/explainer.rs`)**:
  - [ ] Parameterize explainer system prompts by detected `(source_lang, target_lang)` pair across all 6 CN ↔ JP ↔ EN directions (e.g. JLPT grammar tags for Japanese, CEFR/idiom breakdown for English, HSK/idiom/tone notes for Chinese)
  - [ ] Add regression tests covering CN↔JP, JP↔EN, and CN↔EN routing & structured JSON parsing
- [ ] **Desktop UX**:
  - [ ] Add quick target-language & per-source-language rule configuration in `Proxy & AI Services` and allow toggling romanization/annotation display per song language

---

## Phase 3: Android 16+ App — Kotlin Compose *(Long-Term · Difficulty: ★★★★★ · Est. 2–4 weeks)*
*Existing foundation: `core/lyrics-ffi` already exports UniFFI interfaces verified to generate compilable `lyrics_ffi.kt`, and `docs/client-bridge-contract.md` already specifies Android storage & memory hooks.*
- [ ] **Project & Native Build Pipeline**:
  - [ ] Initialize `android/` Gradle + Kotlin + Jetpack Compose project (`minSdk` / `targetSdk` targeting Android 16+)
  - [ ] Set up `cargo-ndk` build scripts & GitHub Actions CI for `arm64-v8a` / `x86_64` `liblyrics_ffi.so` + auto-generated `lyrics_ffi.kt`
- [ ] **System Media Ingestion & Compliance**:
  - [ ] Implement `NotificationListenerService` + `MediaSessionManager` real-time media playback monitor (multi-player priority + ad filtering, matching Desktop invariants)
  - [ ] Implement guided permission onboarding (`Notification Access`, `SYSTEM_ALERT_WINDOW` overlay permission, battery optimization exemption) and Android 16+ compliant Foreground Service with quick-control notification actions
- [ ] **Storage, Lifecycle & Native Overlay**:
  - [ ] Inject `Context.cacheDir` / `Context.filesDir` / `Context.noBackupFilesDir/assets` into `StoragePaths` and wire `ComponentCallbacks2.onTrimMemory` → `LyricsEngine::on_memory_pressure()`
  - [ ] Store API keys securely via Android Keystore / EncryptedSharedPreferences
  - [ ] Build lightweight native `WindowManager` floating lyrics overlay (touch-through lock, status-bar/notification unlock toggle, portrait/landscape & cutout safe areas, custom styling)
- [ ] **Mobile UI & Release Packaging**:
  - [ ] Implement Jetpack Compose screens (Now Playing & Lyrics, AI Line Explainer bottom sheet, Proxy & AI Services, Asset Manager dictionary download/idle-unload, Custom Lyrics Import & Line Corrections)
  - [ ] Configure signed APK / AAB release build job in `.github/workflows/release.yml`

---

## Handoff Log

| Date | Phase | Summary | Next Step |
| :--- | :--- | :--- | :--- |
| 2026-12-28 | M0 | Finalized architecture, provisioned Conda `lyrics-anywhere` (Rust 1.100.1), created Cargo Workspace, `lyrics-types` v1 contracts, CI workflow, and synchronized English/Chinese docs; all checks (`fmt`/`clippy`/`test`) green and pushed to GitHub `main`. | Branch `feat/core-net-proxy` off `main` to start M1 (`net` proxy layer + `storage` dual SQLite DBs). |
| 2026-12-28 | M0 | Adopted official GNU GPLv3 (`GPL-3.0-only`) `LICENSE`, updated `Cargo.toml` and bilingual docs, and switched Git workflow to retain pushed task branches on GitHub via `--no-ff` merges (`chore/repo-license-and-git-policy`). | Branch `feat/core-net-proxy` off `main` to start M1. |
| 2026-12-28 | M1 | Implemented `net::NetClient` (`rustls-tls` + SOCKS5/HTTP/HTTPS/System/Direct proxy, atomic hot reload, exponential backoff retries, `CancellationToken`, connectivity probe) wired into `LyricsEngine` on `feat/core-net-proxy`; 12 tests passing. | Branch `feat/core-storage-dual-db` off `main` to implement dual-DB SQLite storage (`cache.db` + `userdata.db`). |
| 2026-12-28 | M1 | Completed `storage::StorageManager` (`cache.db` with Android Clear Cache self-healing + `userdata.db` + `StorageStats` + granular `clear_cache`) wired into `LyricsEngine` on `feat/core-storage-dual-db`; all 15 tests passing and merged to `main`. | Branch `feat/core-lyrics-lrclib` off `main` to start M2 (metadata normalizer, LRC parser, LRCLIB waterfall). |
| 2026-12-28 | M2 | Completed `lyrics` module (metadata normalizer & SHA-256 fingerprint, full LRC/word-level/dual-language/plain parser, `LrclibProvider` exact+fuzzy scorer, L0→L1→L2 `LyricsService` waterfall, manual `.lrc` import & candidate search) wired into `LyricsEngine` on `feat/core-lyrics-lrclib`; all 24 tests passing and merged to `main`. | Branch `feat/core-media-sync` off `main` to start M3 (track-change debouncing, monotonic clock interpolation, binary-search active line & persistent per-track offsets). |
| 2026-12-28 | M3 | Completed `media_sync` (`Clock`/`SystemClock`/`MockClock`, track-change debouncing, stale-anchor guard, rate/pause/seek interpolation, binary-search active line + instrumental gap detection, and `UserDataStore` persistent per-track `offset_ms`) wired into `LyricsEngine` on `feat/core-media-sync`; all 29 tests passing and merged to `main`. | Branch `feat/core-assets-manager` off `main` to start M4 (`assets` lifecycle + `ja_annotator` Vibrato/UniDic). |
| 2026-12-28 | M4 | Completed `assets::AssetManager` (manifest registry, proxy-aware HTTP 206 resumable downloads, progress/state events, SHA-256 verification, atomic install, local import, and Windows-safe unload-before-delete) wired into `LyricsEngine` on `feat/core-assets-manager`; all 31 tests passing. | Branch `feat/core-ja-annotator` off `main` to implement Vibrato Japanese annotator, Ruby alignment, Hepburn/Kunrei Romaji & LLM Ateji merge. |
| 2026-12-28 | M4 | Completed `ja_annotator` (pure-Rust `vibrato` + `ruzstd`, hot load/unload & `on_memory_pressure`, Kanji/okurigana Ruby alignment, Hepburn/Kunrei Romaji with particle `は/へ/を`, three-tier `UserEdited > LlmRefined > Offline` conservation merge, layered `cache.db`, and single `enable_llm_refinement` switch) on `feat/core-ja-annotator`; all 36 tests passing and merged to `main`. | Branch `feat/core-llm-provider` off `main` to start M5 (LLM protocol adapters, streaming line explainer & batch translators). |
| 2026-12-28 | M5 | Completed pure-protocol `llm::LlmProvider` (OpenAI-compatible / Gemini Native / Anthropic + incremental SSE streaming) and on-demand `LyricExplainer` (surrounding context, streaming chunks, `cache.db`, Markdown fallback) wired into `LyricsEngine` on `feat/core-llm-provider`; all 40 tests passing. | Branch `feat/core-translator` off `main` to implement `LlmBatchTranslator`, standalone Ateji refiner & traditional MT adapters. |
| 2026-12-28 | M5 | Completed `translator` (`LlmBatchTranslator` with automatic M4 Ateji handshake via `enable_llm_refinement`, standalone `refine_ateji_with_llm`, Azure / Google / DeepL / CustomHttp batch adapters, `cache.db` caching) wired into `LyricsEngine` on `feat/core-translator`; all 42 tests passing and merged to `main`. | Branch `feat/core-facade-ffi` off `main` to start M6 (rapid-skip `CancellationToken` orchestration, end-to-end `lyrics-cli`, UniFFI Kotlin bindings & `core-v0.1.0` tag). |
| 2026-12-28 | M6 | Completed Phase 1 Rust Core on `feat/core-facade-ffi`: rapid-skip `CancellationToken` `run_track_pipeline`, `lyrics-cli demo/info/fetch` E2E harness, full `lyrics-ffi` UniFFI export verified with generated Android Kotlin `lyrics_ffi.kt`; all 43 tests green, merged to `main`, and tagged **`core-v0.1.0`**. | Ready for Phase 2 (`desktop/` Tauri v2 for Windows 11 + Linux) or Phase 3 (`android/` Kotlin Compose for Android 16+). |
| 2026-12-28 | M2 | Fixed inline enhanced-LRC parsing in `lrc_parser` so literal/unclosed `<` characters (e.g. `<3`, `<music>`) no longer swallow subsequent `<mm:ss.xx>` word timestamps or fragment same-timestamp `WordTiming` spans (`fix/core-lrc-inline-angle-bracket`); added regression unit test, all 25 tests passing and merged to `main`. | Branch `feat/core-media-sync` off `main` to start M3. |
| 2026-12-28 | M4 | Fixed `AssetManager::import_local_asset` state recovery so SHA-256 or I/O failures transition out of `AssetState::Verifying` into `AssetState::Failed` and clean up `.tmp` staging files (`fix/core-assets-import-fail-state`); added regression unit test, all 37 tests passing and merged to `main`. | Branch `feat/core-llm-provider` off `main` to start M5. |
| 2026-12-28 | Phase 2 (Docs) | Froze cross-platform client bridge contract & playback/pause/track-switch sequence models (`docs/client-bridge-contract(.zh-CN).md`), Windows 11 Tauri v2 + Svelte 5 implementation spec & `desktop/` layout (`docs/platforms/windows(.zh-CN).md`), and locked Svelte 5 Runes as desktop frontend stack (`docs/client-bridge-and-windows`). | Verify Windows 11 local toolchain (Rust/MSVC/pnpm) and scaffold `desktop/` Tauri v2 + Svelte 5 app. |
| 2026-12-29 | Phase 2 (Repo) | Added `.gitattributes` enforcing LF line endings across Windows/Linux/macOS (`chore/repo-gitattributes-lf`) and verified `cargo fmt --all -- --check` + `cargo clippy --workspace --all-targets -- -D warnings` pass natively on Windows 11. | Scaffold `desktop/` Tauri v2 + Svelte 5 + Vite + TypeScript app. |
| 2026-12-29 | Phase 2 (Desktop Init) | Scaffolded OS-agnostic `desktop/` foundation on `feat/desktop-tauri-svelte-init`: Svelte 5 Runes + Vite 6 + Tailwind CSS v4 frontend (`types/core.ts`, `tauriBridge.ts`, interactive `mockBridge.ts`, Runes stores with dual-key anti-stale guards, `overlay.html` + `main.html`), shared Tauri v2 Rust shell (`AppState`, `sync_loop`, 24 shared commands, `platform/` isolation for Windows/Linux), and Ubuntu 26.04 LTS (`x86_64`) dev guide (`docs/platforms/linux(.zh-CN).md`). Verified 0-error/0-warning `svelte-check`, `vite build`, `cargo fmt`, `cargo clippy -D warnings`, and full Windows MSVC binary build. | Branch off `main` for Windows 11 native adapters (`feat/desktop-win11-gsmtc-overlay`) or parallel frontend UI polish (`pnpm --dir desktop dev`). |
| 2026-12-29 | Phase 2 (CI) | Added `.github/workflows/desktop-ci.yml` (`ci/desktop-ci-workflow`) enforcing zero-warning `svelte-check --threshold warning`, `vite build`, and dual-OS (`ubuntu-latest` + `windows-latest`) Tauri Rust `fmt`/`clippy -D warnings`/`test` on all `desktop/` changes. | Start Windows 11 native adapters (`feat/desktop-win11-gsmtc-overlay`) or parallel Svelte 5 UI work. |
| 2026-12-29 | Phase 2 (Win11) | Completed Windows 11 end-to-end native adapters on `feat/desktop-win11-gsmtc-overlay`: WinRT GSMTC real-time listener (`platform/windows/gsmtc.rs`) with track-switch dirty-position filtering & AUMID normalization, Windows Credential Manager vault (`platform/windows/credential_store.rs` + `config_store.rs`), System Tray + `Ctrl+Alt+L` global click-through unlock shortcut (`tray.rs`), and E2E manual search / LLM profile / translator forms in `MainApp.svelte`. Verified 0-warning `svelte-check`, `vite build`, `cargo fmt`, `cargo clippy -D warnings`, 5/5 desktop Rust unit tests, and full Windows binary build. | Test live playback with Spotify/Edge via `pnpm --dir desktop tauri dev` and iterate on overlay visual design & Linux MPRIS2 adapter. |
| 2026-12-29 | Phase 2 (CI Fix) | Renamed `platform/windows/secrets.rs` to `credential_store.rs` (`fix/desktop-win11-credential-store-file`) because root `.gitignore`'s `secrets.*` rule excluded it from Git, breaking `Desktop CI` formatting check. | Confirm `Desktop CI` passes on both `ubuntu-latest` and `windows-latest`. |
| 2026-12-29 | Phase 2 (Proxy Fix) | Enabled `reqwest` `system-proxy` (`windows-registry`), `http2`, and `charset` features in root `Cargo.toml` so Windows System Proxy works out of the box, and updated `MainApp.svelte` proxy UX so `Test Connectivity` applies current inputs first, displays `CoreError.detail`, and clearly labels `HTTP` vs `SOCKS5` vs `HTTPS (TLS proxy)` (`fix/core-desktop-proxy-system-and-ux`). | Continue Windows 11 live playback testing and visual polish. |
| 2026-12-29 | Phase 2 (Vibrato Fix) | Added pure-Rust `.tar.xz` extraction (`lzma-rust2` + `tar`) in `AssetManager` and automatic in-place self-healing in `JapaneseAnnotator::load_from_file` so Vibrato's `.tar.xz` releases unwrap `system.dic.zst` cleanly; moved Tauri `load_asset` to `spawn_blocking`, fixed silent error swallowing & `StorageStats` refresh in `MainApp.svelte`, and verified live IPADIC Furigana/Romaji via `lyrics-cli annotate` (`fix/core-desktop-vibrato-tar-xz-extract`). | Discuss dictionary memory/lifecycle strategy and iterate on overlay visuals. |
| 2026-12-29 | Phase 2 (Auto Dict) | Implemented automatic dictionary lifecycle (`feat/core-desktop-auto-dict-lifecycle`): added `preferred_dictionary_id` & `idle_unload_secs` (default 300 s) to `AnnotatorConfig`, cache-first lazy auto-load with OS available-RAM fallback (`sysinfo` + `AvailableRamProvider`), `LyricsEngine::unload_if_idle` + desktop 10 s watcher, consumer-friendly Assets UI (Default/Set as Default + idle release policy), and deterministic MockClock/RAM/serialization unit tests across `lyrics-types`, `lyrics-core`, and `desktop/src-tauri`. | Polish floating overlay visuals and prepare Linux MPRIS2 adapter. |
| 2026-12-29 | Phase 2 (Desktop Quit) | Added graceful exit command (`quit_app`), main sidebar Quit button, and configurable window close behavior (`hideToTray` vs `quit`) on `feat/desktop-graceful-quit`, cancelling in-flight tasks and unloading resident dictionaries cleanly before exit. | Branch `feat/desktop-i18n-multilang` for zh-CN / ja / en multi-language support. |
| 2026-12-29 | Phase 2 (Desktop i18n) | Implemented dynamic Simplified Chinese (`zh-CN`), Japanese (`ja`), and English (`en`) UI localization on `feat/desktop-i18n-multilang`: zero-dependency typed Svelte 5 Runes i18n store (`desktop/src/i18n/`), `uiLocale` setting defaulting to `"system"` (decoupled from `CoreConfig.targetLang`), synced `document.documentElement.lang`, localized `CoreError.code` & built-in dictionary descriptions, and live system tray menu language rebuild (`tray::update_tray_language`). | Branch `feat/desktop-ui-redesign` to codify desktop UI guidelines (Option A) and redesign Main + Overlay UI. |
| 2026-12-29 | Phase 2 (UI Redesign) | Codified Option A desktop design guidelines (`docs/desktop-ui-guidelines(.zh-CN).md`) and redesigned Main + Overlay UI on `feat/desktop-ui-redesign`: semantic `tokens.css` with Light/Dark/System `themeMode` (`color-scheme` + `light-dark()`), fixed-viewport `100dvh` App Shell with independent scroll panes & auto-following active lyric line, narrow-window icon rail & `@container` query responsive adaptation, floating bottom-right `ToastHost` (`popover="manual"`), and borderless overlay stage with hover frosted control capsule. | Ready for Windows 11 visual verification (`pnpm --dir desktop tauri dev`) and Phase 2 Linux MPRIS2 adapter or Phase 3 Android client. |
| 2026-12-29 | Phase 2 (Synced Fix) | Fixed `LrclibProvider::fetch_best` so plain-text-only `/api/get` exact hits no longer short-circuit before `/api/search` synced-LRC candidate scoring, added regression unit tests, and surfaced explicit Synced/Plain badges & plain-lyrics overlay notice (`fix/core-desktop-prefer-synced-lyrics`). | Continue Windows 11 playback testing and proceed to Linux MPRIS2 adapter or Phase 3 Android client. |
| 2026-12-29 | Phase 2 (Linux L0/L1) | Verified Ubuntu 26.04.1 LTS (GNOME Wayland) dev toolchain & baseline launch (tray & alpha transparency verified; Wayland click-through gap documented for L3) and implemented pure-Rust `zbus` D-Bus MPRIS2 media monitor (`platform/linux/mpris.rs`, `feat/desktop-linux-mpris`) with multi-player priority, `ignored_media_apps` filter, Spotify ad filter, `u64`/`i64` `mpris:length` handling, drift-aware reconciliation, and track-switch `DirtyPositionGuard`; all 13 desktop Rust tests & zero-warning `clippy`/`fmt` pass. | Verify live Spotify Snap playback on Ubuntu, then branch `feat/desktop-linux-secrets` for L2 (Linux Secret Service credential store). |
| 2026-12-29 | Phase 2 (Linux L2) | Implemented Linux Secret Service (`org.freedesktop.secrets`) credential store (`platform/linux/credential_store.rs`, `feat/desktop-linux-secrets`) using `keyring` (`sync-secret-service` + `crypto-rust`) supporting GNOME Keyring & KWallet with actionable locked/missing-daemon errors, plus deterministic CI-safe unit tests for `credential_store` and cross-platform `config_store` secret stripping/hydration (18 tests passing in CI + live GNOME Keyring roundtrip test). | Branch `feat/desktop-linux-overlay` off `main` for L3 (Wayland/GTK3 click-through fix, XDG Desktop Portal `GlobalShortcuts`, Option A GNOME Wayland UX & Option B companion GNOME Shell extension). |
| 2026-12-29 | Phase 2 (Linux L3-A) | Implemented Linux Option A overlay & Wayland global shortcuts (`feat/desktop-linux-overlay`): fixed Wayland/GTK3 click-through in `platform/linux/overlay.rs` by applying an empty `cairo::Region` persistently at the `GtkWidget` & child `WebView` level (re-applied on overlay re-show), added pure-Rust `zbus` XDG Desktop Portal `GlobalShortcuts` (`platform/linux/portal_shortcuts.rs` with `Registry.Register`, `ListShortcuts` reuse, `BindShortcuts`, `Activated`, and XKB trigger conversion), and wired Wayland/X11 routing into `tray.rs` & `platform/mod.rs` with 23 passing CI tests. | Live-test click-through and `Ctrl+Alt+L` global shortcut on Ubuntu 26.04 GNOME Wayland, merge L3-A to `main`, then build L3-B (companion GNOME Shell extension) and L4 packaging. |
| 2026-12-29 | Phase 2 (Linux L3-B) | Added companion minimal GNOME Shell 46–50 extension (`desktop/linux-gnome-extension/lyrics-anywhere-overlay@cxlyq.g.gmail.com/`, `feat/desktop-linux-gnome-extension`) providing automatic `make_above()` always-on-top plus live-toggleable `keep-above` and `keep-on-all-workspaces` (`stick()`) preferences (`prefs.js` + GSettings schema + `install.sh`), reordered `vite.config.ts` plugins (`[svelte(), tailwindcss()]`) to avoid dev cold-start CSS races, and added GNOME extension syntax/schema/metadata CI validation in `.github/workflows/desktop-ci.yml`. | Live-verify GNOME Shell extension on Ubuntu 26.04 (GNOME 50.1), merge L3-B to `main`, then build custom overlay CSS (`feat/desktop-custom-overlay-css`) and L4 packaging. |
| 2026-12-29 | Phase 2 (Custom CSS) | Implemented cross-platform external overlay CSS theming (`feat/desktop-custom-overlay-css`): safe 512 KiB `data_dir/custom-overlay.css` loader (`get_custom_overlay_css` + bootstrap hydration + 2 s live hot-reload `DesktopEvent::CustomOverlayCssChanged`), wrapped built-in overlay/RubyLine defaults in `@layer la-overlay-defaults` with `--la-*` CSS variables and stable `.la-*` / `data-la-*` selectors (zero `!important` required, zero GUI clutter), added Rust unit tests, and authored bilingual `docs/overlay-css-customization(.zh-CN).md` with horizontal staggered & Japanese vertical (`writing-mode: vertical-rl`) recipes. | Proceed to Phase L4 (`feat/desktop-linux-packaging`) for Ubuntu `.deb`/`.AppImage` bundling and final `docs/platforms/linux(.zh-CN).md` wrap-up. |
| 2026-12-29 | Phase 2 (LLM UX Fix) | Fixed intermittent halfway LLM line-explanation failures and upgraded Explainer UX (`fix/core-desktop-llm-explainer-ux`): dropped hardcoded `maxTokens: 2048` cap and redundant `rawMarkdown` schema field, filtered Gemini 2.5+ `thought: true` parts, surfaced explicit `MAX_TOKENS`/`length` truncation errors, rejected truncated/empty JSON instead of caching blank cards, added `LyricsEngine::test_llm_profile` + `test_llm_connectivity` (`Test LLM` button with latency & reply preview in `en`/`zh-CN`/`ja`), and replaced raw streaming JSON with an immediate Gemini/ChatGPT-style animated thinking card + retry button; added Core & Desktop CI unit tests. | Live-test `Test LLM` and AI Line Explainer thinking animation, merge to `main`, then enter Phase L4 (`feat/desktop-linux-packaging`). |
| 2026-12-29 | Phase 2 (Search Popover) | Upgraded manual lyrics search results in `MainApp.svelte` (`fix/desktop-search-candidate-popover`) from an inline drawer into an inset floating popover (`var(--shadow-float)`, `var(--border-strong)`, close button, reduced-motion aware entry) with automatic light-dismiss on outside clicks, `Escape`, and track changes. | Proceed to Phase L4 (`feat/desktop-linux-packaging`) for Ubuntu `.deb`/`.AppImage` bundling and final `docs/platforms/linux(.zh-CN).md` wrap-up. |
| 2026-12-29 | Phase 2 (Linux L4) | Completed Linux packaging & Draft Release automation on `feat/desktop-linux-packaging`: enabled Tauri bundle metadata (`tauri.conf.json`), added `tauri.linux.conf.json` targeting `.deb` + `.AppImage` with custom `.desktop` template & `NoDisplay=true` `org.lyricsanywhere.desktop.desktop` portal entry (zero GNOME extension files in main bundle), added standalone `desktop/linux-gnome-extension/pack.sh` (with compiled GSettings schema), added `.github/workflows/release.yml` (Draft Pre-release on `v0.1.0-linux.1` with pre-wired Windows NSIS job & `SHA256SUMS.txt`), updated bilingual Linux/README docs, and verified local `.deb` build & `dpkg-deb` metadata. | Install & verify the built `.deb` on Ubuntu 26.04 host; once confirmed clean, merge to `main` and push tag `v0.1.0-linux.1` for Draft Release review. |
| 2026-12-29 | Phase 2 (SemVer) | Strictly aligned `desktop/package.json`, `desktop/src-tauri/tauri.conf.json`, and `desktop/src-tauri/Cargo.toml` to full SemVer 2.0.0 pre-release `0.1.0-linux.1`, enforced strict SemVer 2.0.0 validation and exact tag-to-manifest equality in `.github/workflows/release.yml`, and auto-recreated stale Draft releases on tag updates (`chore/desktop-semver-prerelease-alignment`). | Review rebuilt Draft Pre-release `v0.1.0-linux.1` on GitHub Releases and publish; bump to `0.1.0` when ready for formal multi-OS release. |
| 2026-12-29 | Phase 2 (Win11 Tray Locale) | Implemented zero-`unsafe` Windows 11 system UI language auto-detection via WinRT `GlobalizationPreferences::Languages()` (`platform/windows/mod.rs` + `tray.rs`, `fix/desktop-win11-tray-system-locale`) so `"system"` tray labels match Chinese/Japanese Windows hosts instead of falling back to English. | Branch `feat/desktop-win11-gsmtc-priority` for GSMTC 4-tier multi-player priority & ad filtering. |
| 2026-12-29 | Phase 2 (Win11 GSMTC Priority) | Upgraded Windows 11 GSMTC session selection (`platform/windows/gsmtc.rs`, `feat/desktop-win11-gsmtc-priority`) to deterministic 4-tier multi-player priority (Playing music app > Playing other app > Paused/Stopped music app > Other sessions), subscribed to `SessionsChanged`, expanded Windows music app normalization, added Spotify ad filtering, and added unit tests. | Branch `feat/desktop-single-instance` for cross-platform single-instance launch guard. |
| 2026-12-29 | Phase 2 (Single Instance) | Integrated `tauri-plugin-single-instance` first in `desktop/src-tauri/src/lib.rs` (`feat/desktop-single-instance`) so launching LyricsAnywhere while already running or minimized in the system tray focuses the existing Main window instead of spawning a conflicting duplicate process. | Branch `build/desktop-windows-packaging-v0.2.0` to configure Windows NSIS packaging, update release notes/docs, bump to `0.2.0`, and locally build & verify `*-setup.exe`. |
| 2026-12-29 | Phase 2 (Win11 Packaging v0.2.0) | Added `desktop/src-tauri/tauri.windows.conf.json` (NSIS `currentUser` zero-UAC installer with EN/ZH/JA wizard languages, GPL-3.0-only license, WebView2 bootstrapper), aligned desktop manifests strictly to SemVer `0.2.0` (`core/` kept at `0.1.0`), updated `.github/workflows/release.yml` with dual-OS Windows 11 + Linux release notes & PowerShell checksums, updated bilingual README/Windows docs, and locally built & verified `LyricsAnywhere_0.2.0_x64-setup.exe` (`build/desktop-windows-packaging-v0.2.0`). | User installs & smoke-tests `LyricsAnywhere_0.2.0_x64-setup.exe` on Windows 11, then pushes tag `v0.2.0` to trigger the formal dual-OS Draft Release. |
| 2026-12-29 | Phase 2 (NSIS Locale Bridge) | Added NSIS `NSIS_HOOK_POSTINSTALL` hook (`packaging/windows/installer-hooks.nsh`) and one-shot startup consumer in `AppState::new` (`fix/desktop-win11-installer-locale-bridge`) so the language selected in the Windows NSIS installer (`en` / `zh-CN` / `ja`) automatically configures the app UI and system tray on next launch; added unit test and rebuilt `LyricsAnywhere_0.2.0_x64-setup.exe`. | Re-verify NSIS installer language selection on Windows 11, then push tag `v0.2.0` for the dual-OS Draft Release. |
| 2026-12-30 | Phase 2.5 (Roadmap) | Pulled dual-OS `v0.2.0` release (`0bd7889`), refreshed bilingual `README(.zh-CN).md` with livelier emoji formatting and a user-facing Roadmap/TODO section, and expanded `docs/TODO(.zh-CN).md` with difficulty/effort-ordered developer task breakdowns for P1 Custom Lyrics Import UI, P2 Custom 3rd-Party Lyrics Providers & Adapter Spec, P3 Right-Click User Corrections (`userdata.db` v2), P4 Multi-Language CN/JP/EN Expansion, and Phase 3 Android 16+ Client (`docs/roadmap-and-readme-update`). | Start P1 (`feat/desktop-manual-lyrics-import-ui`) to unlock custom `.lrc` import in the desktop UI, or P2 (`feat/core-desktop-custom-lyrics-providers`) for pluggable third-party lyrics APIs. |
| 2026-12-30 | Phase 2.5 (P1) | Implemented P1 User Custom Lyrics Import UI end-to-end on `feat/desktop-manual-lyrics-import-ui`: upgraded `userdata.db` to v2 (`title`/`artist` metadata on `manual_lyrics`), added `ManualLyricsSummary` & `LyricsPreviewResult` (with `[ti]`/`[ar]` extraction), exposed `preview_manual_lyrics` / `list_manual_lyrics` / `delete_manual_lyrics` across Core & Tauri, guarded offline pre-import from hijacking active playback, built native `<dialog>` `ManualLyricsImportModal.svelte` (file picker, drag-and-drop, paste, live preview) + `Manual` badge/Revert button + `Assets & Storage` saved-lyrics list (`en`/`zh-CN`/`ja`), and documented full `rustup` + Conda source-build steps in bilingual `README(.zh-CN).md`. | Verify P1 live in `tauri dev`, merge to `main`, then branch `feat/core-desktop-custom-lyrics-providers` for P2 (target combined release `desktop v0.3.0` + `core v0.2.0` after P1+P2+P3). |
| 2026-12-30 | Phase 2.5 (P2) | Implemented P2 Custom Third-Party Lyrics Providers & Priority Ordering end-to-end on `feat/core-desktop-custom-lyrics-providers`: published bilingual `docs/lyrics-provider-spec(.zh-CN).md` (HTTP Protocol v1 + runnable Python 3 local adapter template), added `LyricsProviderConfig`/`LyricsProviderTestResult` to `CoreConfig`, implemented `CustomHttpLyricProvider` over `NetClient` + configurable `LrclibProvider` priority + `update_lyrics_providers` / `test_lyrics_provider`, wired OS keychain secret stripping/hydration (`lyrics-provider:{id}`) & masked `LyricsProviderView`, and built the **Lyrics Sources & Priority** UI card (`en`/`zh-CN`/`ja`) with Up/Down ordering, enable toggles, add/edit/delete, and live probe tests. | Verify P2 live in `tauri dev` (optionally with the Python local adapter), merge to `main`, then proceed to P3 (Right-Click User Corrections). |
