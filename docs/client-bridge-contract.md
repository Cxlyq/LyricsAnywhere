# LyricsAnywhere Cross-Platform Client Bridge Contract & Playback Sequence Specification (`v1`)

> Language: **English** | [简体中文](client-bridge-contract.zh-CN.md)
> **Contract Version**: `CONTRACT_SCHEMA_VERSION = 1`
> **Scope**: Universal across **Windows 11**, **Linux**, and **Android 16+** (OS-agnostic)
> **Platform-Specific Implementation Specs**: [Windows 11 (Tauri v2 + Svelte 5)](platforms/windows.md) · [Linux Ubuntu 26.04 LTS](platforms/linux.md) · *Android 16+ (planned)*

This document defines the **platform-agnostic frontend/backend interaction contract, wire data structures, and runtime sequence models** (normal playback, pause/resume/seek/offset, and rapid track switching) between any LyricsAnywhere UI client, its native Platform Shell, and the shared Rust Core (`core/lyrics-core`).

---

## 1. Universal Three-Layer Client Architecture

Every LyricsAnywhere client follows the same three-layer separation regardless of operating system:

```text
[ Host OS Services: Media Session / Secure Credential Store / Windowing / Paths ]
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│ Platform Shell (Desktop: Tauri v2 Rust  |  Android: Kotlin + UniFFI)    │
│  • Injects StoragePaths & in-memory API secrets from OS keychain        │
│  • Ingests host media anchors -> engine.update_media_state()            │
│  • Runs Sync Ticker -> engine.tick_sync()                               │
│  • Listens to CoreEvent -> spawns run_track_pipeline + forwards to UI   │
│  • Caches latest state snapshot for instant UI hydration                │
└─────────────────────────┬────────────────────────────▲──────────────────┘
                          │ Push Events (CoreEvent)    │ Commands / Calls
                          ▼                            │
┌─────────────────────────────────────────────────────────────────────────┐
│ Presentation UI (Desktop: WebView Svelte 5  |  Android: Compose / View) │
│  • Renders overlay, settings, asset manager, and AI line explainer      │
│  • Enforces strict anti-stale ownership guards on incoming events       │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Mandatory Platform Shell Responsibilities

Every Platform Shell **must** fulfill these five behavioral invariants so that `LyricsEngine` operates identically across Windows, Linux, and Android:

1. **Startup Injection**:
   - Inject platform-compliant `StoragePaths` (`cache_dir`, `data_dir`, `assets_dir`) at engine initialization (see [PRD-and-standards.md §2.3](PRD-and-standards.md)).
   - Load API keys from OS secure storage and inject them in memory into `CoreConfig`. Never write plaintext secrets to logs or SQLite.
2. **Track Pipeline Driven by `CoreEvent::TrackChanged`**:
   - After startup's first track, subsequent track changes pass through `MediaSyncEngine`'s **250 ms debounce window** (`DEFAULT_TRACK_DEBOUNCE_MS`) and typically mature inside `engine.tick_sync()` rather than `engine.update_media_state()`.
   - Therefore, the Platform Shell **must** listen for `CoreEvent::TrackChanged` (not only return values of `update_media_state`), immediately fetch `let cancel = engine.current_track_cancel_token()`, and asynchronously spawn `engine.run_track_pipeline(&track, &cancel)`.
3. **Post-`LyricsLoaded` Sync Refresh**:
   - `LyricsEngine::fetch_lyrics`, `select_lyrics_candidate`, and `import_manual_lyrics` bind the document and emit `CoreEvent::LyricsLoaded` without emitting a `SyncTick`.
   - Upon receiving `CoreEvent::LyricsLoaded`, the Platform Shell **must** call `engine.tick_sync()` once so the UI immediately resolves `activeLineIndex` even when playback is currently **Paused**.
4. **Sync Ticker Lifecycle & Deduplication**:
   - Host media APIs (notably Spotify on Windows GSMTC and many MPRIS2/Android players) emit **sparse position anchors** only on play, pause, seek, or track change—not continuous per-second ticks.
   - The Platform Shell runs a periodic ticker (~50 ms / 20 Hz) calling `engine.tick_sync()` whenever playback is `Playing` **or** a track-change debounce is pending.
   - When playback is stably `Paused` or `Stopped` (and no debounce is pending), the shell should pause the ticker or deduplicate identical `SyncSnapshot` frames to avoid idle CPU/IPC overhead.
5. **Hydration Snapshot (`BootstrapState`)**:
   - UI views (secondary desktop windows, recreated Android Activities/Overlays, or reloaded WebViews) may mount mid-song after `TrackChanged` / `LyricsLoaded` have already fired.
   - The Platform Shell must retain the latest `activeTrack`, `lyrics`, `annotation`, `translation`, and `syncSnapshot` in memory and expose a single bootstrap query so any newly attached UI view hydrates immediately.

---

## 3. Core-to-UI Push Events (`CoreEvent`)

All asynchronous events from `LyricsEngine` are serialized with `#[serde(tag = "event", content = "payload", rename_all = "camelCase")]` (defined in `core/lyrics-types/src/event.rs`):

```json
{
  "event": "<eventName>",
  "payload": { ... }
}
```

| `event` | Trigger | `payload` Type | Required UI Action |
| :--- | :--- | :--- | :--- |
| `trackChanged` | First track detected or rapid-skip debounce (250 ms) matured | `{ trackFingerprint: string, track: TrackIdentity }` | Update active track metadata; **immediately clear** previous lyrics, annotations, and translations; enter loading state |
| `lyricsLoaded` | Automatic waterfall fetch, manual candidate selection, or manual `.lrc` import | `LyricDocument` | Verify `trackFingerprint` ownership; store document and set `activeLyricDocId = doc.id` |
| `annotationReady` | Offline Vibrato pass completes, **or** LLM Ateji override merge completes (may fire **twice** per track) | `AnnotationResult` | Verify `lyricDocId` ownership; update Furigana/Romaji per line; handle `dictionaryNotReady` gracefully |
| `translationReady` | Whole-song translation resolves from cache or remote provider | `TranslationResult` | Verify `lyricDocId` ownership; render bilingual translations aligned by `lineIndex` |
| `syncTick` | Periodic interpolation, state transition (play/pause/stop), seek, or offset adjustment | `SyncSnapshot` | Verify `trackFingerprint` ownership; highlight `activeLineIndex`, preview `nextLineIndex`, update `lineProgress` |
| `explainStreamChunk` | Incremental SSE delta during on-demand LLM line explanation | `{ requestId: string, deltaText: string }` | Verify `requestId` matches active request; append streaming text |
| `explainCompleted` | Structured LLM line explanation finished (or served from cache) | `LineExplanation` | Verify `requestId` matches active request; render structured card (translations, vocab, grammar, cultural note) |
| `assetDownloadProgress` | Active dictionary/asset download | `{ assetId: string, downloadedBytes: number, totalBytes?: number, speedBps: number }` | Update progress bar and speed indicator |
| `assetStateChanged` | Asset lifecycle transition (`notInstalled` / `downloading` / `verifying` / `installed` / `loading` / `loaded` / `failed`) | `{ assetId: string, state: AssetState }` | Update Asset Manager controls |
| `errorOccurred` | Non-fatal async error (e.g. `LYRICS_NOT_FOUND`, `PROXY_ERROR`, `RATE_LIMITED`) | `CoreError` | Show localized feedback or fallback CTA (e.g., manual lyrics search) |

### 3.1 Mandatory UI Ownership & Anti-Stale Guards

Because IPC/FFI queues are asynchronous, late events from a cancelled previous track can occasionally arrive after `trackChanged`. Every UI store **must** enforce strict ownership filtering:

1. **On `trackChanged`**:
   - Set `activeTrackFingerprint = payload.trackFingerprint`
   - Reset `activeLyricDocId = null`, `lyrics = null`, `annotation = null`, `translation = null`
   - Optionally close or mark stale any open single-line explanation drawer
2. **On `lyricsLoaded(doc)`**:
   - Drop if `doc.trackFingerprint !== activeTrackFingerprint`
   - Otherwise set `lyrics = doc` and `activeLyricDocId = doc.id`
3. **On `annotationReady(res)` / `translationReady(res)`**:
   - Drop if `res.lyricDocId !== activeLyricDocId`
   - For `annotationReady`: note that `source: "offline"` arrives first (milliseconds), and `source: "llmRefined"` may arrive seconds later for the same `lyricDocId`. Replace cleanly without flickering.
4. **On `syncTick(snap)`**:
   - Drop if `snap.trackFingerprint !== activeTrackFingerprint`
   - Note that `activeLineIndex === undefined/null` during intro, instrumental breaks (`endMs <= pos`), or unsynced lyrics (`!lyrics.isSynced`).
5. **On `explainStreamChunk` / `explainCompleted`**:
   - Drop if `payload.requestId !== activeExplainRequestId`.

---

## 4. Canonical Wire Data Structures (`CONTRACT_SCHEMA_VERSION = 1`)

All fields use **`camelCase`** JSON keys; optional fields are omitted when `None` (`skip_serializing_if = "Option::is_none"`). Source of truth: `core/lyrics-types/src/`.

### 4.1 Media & Sync (`media.rs`)
- `PlaybackStatus`: `"playing" | "paused" | "stopped"`
- `TrackIdentity`: `{ title, artist, album?, durationMs?, sourceApp }`
- `MediaPlaybackInput` *(Shell → Core)*: `{ track?, status, positionMs, playbackRate, capturedAtMs }`
- `SyncSnapshot` *(Core → UI)*: `{ trackFingerprint, status, currentPositionMs, activeLineIndex?, nextLineIndex?, lineProgress, appliedOffsetMs }`

### 4.2 Lyrics (`lyrics.rs`)
- `WordTiming`: `{ startMs, endMs?, text }`
- `LyricLine`: `{ index, startMs?, endMs?, text, embeddedTranslation?, words? }`
- `LyricDocument`: `{ id, trackFingerprint, sourceProvider, isSynced, lines, rawLrc?, languageHint? }`
- `ManualSearchQuery`: `{ keyword, artist? }`
- `LyricsSearchCandidate`: `{ candidateId, sourceProvider, title, artist, album?, durationMs?, isSynced }`

### 4.3 Japanese Annotation (`ja.rs`)
- `RomajiStyle`: `"hepburn" | "kunrei"`
- `AnnotationSource`: `"offline" | "llmRefined" | "userEdited"`
- `AnnotationStatus`: `"ready" | "dictionaryNotReady" | "notApplicable"`
- `RubySegment`: `{ surface, furigana?, romaji, isKanji }`
  - Invariant: concatenating `segments[].surface` always equals the original `LyricLine.text`.
- `AnnotatedLine`: `{ lineIndex, segments, fullRomaji, source }`
- `AnnotationResult`: `{ lyricDocId, status, lines }`

### 4.4 Translation & LLM Line Explanation (`ai.rs`)
- `TranslatorConfig` *(tagged by `"provider"`)*:
  - `{ provider: "llmBatch", llmProfileId, includeRubyRefinement? }`
  - `{ provider: "azure", apiKey, region, endpoint? }`
  - `{ provider: "google", apiKey }`
  - `{ provider: "deepL", apiKey, endpoint? }`
  - `{ provider: "customHttp", providerId, endpoint, apiKey? }`
- `TranslationResult`: `{ lyricDocId, providerId, targetLang, lines: Array<{ lineIndex, text }>, rubyOverrides? }`
- `LlmKind`: `"openAiCompatible" | "geminiNative" | "anthropic"`
- `LlmProfile`: `{ id, displayName, kind, baseUrl, apiKey, model, temperature, maxTokens? }`
- `ExplainLineRequest`: `{ requestId, lyricDocId, track, targetLineIndex, targetLine, prevLines, nextLines, targetLang, llmProfileId?, stream? }`
- `LineExplanation`: `{ requestId, lyricDocId, targetLineIndex, literalTranslation, idiomaticTranslation, vocabulary: VocabItem[], grammarPoints: GrammarPoint[], culturalNote?, rawMarkdown }`

### 4.5 Config, Assets & Errors (`config.rs`, `asset.rs`, `error.rs`)
- `ProxyConfig` *(tagged by `"mode"`)*: `{ mode: "direct" } | { mode: "system" } | { mode: "custom", scheme: "http" | "https" | "socks5", host, port, username?, password? }`
- `NetConfig`: `{ proxy, connectTimeoutMs, requestTimeoutMs, maxRetries, userAgent }`
- `AnnotatorConfig`: `{ romajiStyle, autoLoadOnJapaneseTrack, enableLlmRefinement, preferredDictionaryId?, idleUnloadSecs }`
- `CacheScope`: `"all" | "lyrics" | "annotations" | "translations" | "explanations"`
- `StorageStats`: `{ cacheBytes, userdataBytes, assetsBytes }`
- `AssetState` *(tagged by `"status"`)*: `notInstalled` | `downloading { downloadedBytes, totalBytes? }` | `verifying` | `installed { installedBytes }` | `loading` | `loaded { installedBytes }` | `failed { reason }`
- `AssetDescriptor`: `{ id, kind: "japaneseDictionary", displayName, description, version, expectedBytes, sha256, state }`
- `ErrorCode` (`SCREAMING_SNAKE_CASE`): `INVALID_CONFIG`, `STORAGE_ERROR`, `NETWORK_ERROR`, `PROXY_ERROR`, `PROVIDER_ERROR`, `RATE_LIMITED`, `UNAUTHORIZED`, `LYRICS_NOT_FOUND`, `LYRICS_PARSE_ERROR`, `ASSET_ERROR`, `DICTIONARY_NOT_READY`, `CANCELLED`, `INTERNAL_ERROR`
- `CoreError`: `{ code, message, retryable, detail? }`

---

## 5. Playback, Pause & Track-Switch Sequence Models

### 5.1 Scenario A: Startup & Normal Playback (with 2-Phase Progressive Ruby)

```mermaid
sequenceDiagram
    autonumber
    participant Media as Host Media Session
    participant Shell as Platform Shell
    participant Core as LyricsEngine (Rust Core)
    participant UI as Presentation UI

    Note over UI,Shell: 1. UI mount & hydration
    UI->>Shell: Subscribe CoreEvent + request BootstrapState
    Shell-->>UI: BootstrapState snapshot

    Note over Media,Core: 2. First track detected (commits immediately without debounce)
    Media->>Shell: Playback anchor (Track A, Playing, pos=8000ms)
    Shell->>Core: update_media_state(MediaPlaybackInput)
    Core->>Core: Commit Track A + restore offset_ms from userdata.db
    Core-->>Shell: CoreEvent::TrackChanged(fpA, Track A)
    Core-->>Shell: CoreEvent::SyncTick(pos=8000, activeLine=null)
    Shell-->>UI: Forward trackChanged + syncTick
    UI->>UI: Set activeTrackFingerprint=fpA, show loading state

    Note over Shell,Core: 3. TrackChanged triggers async pipeline
    Shell->>Core: spawn run_track_pipeline(Track A, cancel_A)
    Core->>Core: fetch_lyrics (L0 -> L1 -> L2) + set_active_lyrics
    Core-->>Shell: CoreEvent::LyricsLoaded(docA)
    Shell->>Core: tick_sync() (immediate line sync)
    Shell-->>UI: Forward lyricsLoaded + syncTick(activeLine=0)
    UI->>UI: Render base lyrics & highlight line 0

    Core->>Core: Auto-load Japanese dict if configured + annotate_lyrics(docA)
    Core-->>Shell: CoreEvent::AnnotationReady(docA, source="offline")
    Shell-->>UI: Forward annotationReady (Phase 1: instant offline Ruby/Romaji)

    opt Active translator configured
        Core->>Core: translate_lyrics(docA, cancel_A)
        Core-->>Shell: CoreEvent::TranslationReady(docA)
        Shell-->>UI: Forward translationReady
        opt enableLlmRefinement=true & rubyOverrides returned
            Core->>Core: apply_llm_ruby_overrides (surface conservation check)
            Core-->>Shell: CoreEvent::AnnotationReady(docA, source="llmRefined")
            Shell-->>UI: Forward annotationReady (Phase 2: Ateji refinement)
        end
    end

    Note over Shell,UI: 4. Continuous timeline sync during playback
    loop Every ~50ms (20 Hz) while Playing
        Shell->>Core: tick_sync()
        Core->>Core: pos = base_pos + (now - base_captured_at) * rate + offset
        Core->>Core: Binary search activeLineIndex, nextLineIndex, lineProgress
        Core-->>Shell: CoreEvent::SyncTick(snapshot)
        Shell-->>UI: Forward syncTick
        UI->>UI: Update active line, instrumental gap state, line progress
    end
```

### 5.2 Scenario B: Pause, Offset Adjustment While Paused, Seek/Resume & Stop

```mermaid
sequenceDiagram
    autonumber
    participant Media as Host Media Session
    participant Shell as Platform Shell
    participant Core as LyricsEngine (Rust Core)
    participant UI as Presentation UI

    Note over Media,UI: A. Playback paused
    Media->>Shell: Playback anchor (Paused, pos=19000ms)
    Shell->>Core: update_media_state(Paused, pos=19000ms)
    Core->>Core: Freeze interpolation: effective_pos = base_pos + offset
    Core-->>Shell: CoreEvent::SyncTick(status="paused", pos=19000)
    Shell->>Shell: Pause/deduplicate 20 Hz ticker (no debounce pending)
    Shell-->>UI: Forward syncTick (freeze active line, paused visual state)

    Note over UI,Core: B. User adjusts offset while paused (e.g. +200ms)
    UI->>Shell: Command adjust_offset(+200)
    Shell->>Core: adjust_offset(200)
    Core->>Core: Persist offset in userdata.db + recompute snapshot at frozen pos
    Core-->>Shell: CoreEvent::SyncTick(pos=19200, appliedOffsetMs=+200)
    Shell-->>UI: Forward syncTick (instant preview even while paused)

    Note over Media,UI: C. Seek or resume playback
    Media->>Shell: Playback anchor (Playing, pos=45000ms, capturedAt=t2)
    Shell->>Core: update_media_state(Playing, pos=45000ms, capturedAt=t2)
    Core->>Core: Reject stale anchor if same status & capturedAt < base_captured_at
    Core-->>Shell: CoreEvent::SyncTick(status="playing", pos=45200, activeLine=12)
    Shell->>Shell: Resume 20 Hz ticker
    Shell-->>UI: Forward syncTick (jump immediately to line 12)

    Note over Media,UI: D. Media session closed / stopped
    Media->>Shell: No active session (track=None, Stopped)
    Shell->>Core: update_media_state(track=None, Stopped)
    Core-->>Shell: CoreEvent::SyncTick(status="stopped")
    Shell->>Shell: Stop ticker
    Shell-->>UI: Forward syncTick (idle / auto-hide overlay)
```

### 5.3 Scenario C: Track Switching & Rapid-Skip Debouncing / Cancellation

```mermaid
sequenceDiagram
    autonumber
    participant Media as Host Media Session
    participant Shell as Platform Shell
    participant Core as LyricsEngine (Rust Core)
    participant OldTask as Track A Pipeline
    participant UI as Presentation UI

    Note over Core,OldTask: Track A is active (translation still in flight)

    Media->>Shell: t=0ms Skip to Track B
    Shell->>Core: update_media_state(Track B)
    Core->>Core: Store pending_track(B, first_seen=0ms); keep Track A active
    Core-->>Shell: SyncTick (still Track A)

    Media->>Shell: t=120ms Rapid skip to Track C (< 250ms window)
    Shell->>Core: update_media_state(Track C)
    Core->>Core: Replace pending_track(C, first_seen=120ms); Track B dropped!

    Note over Shell,Core: Host emits no further updates; ticker matures debounce
    Shell->>Core: t=370ms tick_sync() (elapsed 250ms >= 250ms)
    Core->>Core: Commit Track C + clear stale active_lyrics
    Core->>Core: rotate_track_cancel_token()
    Core--xOldTask: cancel_A.cancel() (abort Track A HTTP/LLM calls immediately)
    Core->>Core: Restore persisted offset_ms for Track C from userdata.db
    Core-->>Shell: CoreEvent::TrackChanged(fpC, Track C)
    Core-->>Shell: CoreEvent::SyncTick(fpC, activeLine=null, offset=persisted)

    Shell-->>UI: Forward trackChanged(fpC) + syncTick(fpC)
    UI->>UI: Set activeTrackFingerprint=fpC; clear Track A lyrics/annotations/translation

    Shell->>Core: spawn run_track_pipeline(Track C, cancel_C)
    Note over OldTask,UI: Even if a queued Track A event arrives late over IPC:
    OldTask--)UI: (Late) translationReady(docA)
    UI->>UI: Ownership guard: docA !== activeLyricDocId -> DROP!

    Core-->>Shell: Track C emits lyricsLoaded(docC) -> annotationReady -> translationReady
    Shell-->>UI: Forward & render Track C cleanly
```
